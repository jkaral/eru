//! eru's window: a small local web page (setup, study stats, search) served on this computer
//! only. Later the same page becomes the desktop app's window.

use std::collections::{BTreeSet, HashMap};
use std::net::TcpListener;
use std::sync::Mutex;

use anyhow::{Result, anyhow};
use chrono::{Datelike, Duration, Local, Timelike, Utc};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config::{Config, full_path};
use crate::db::{self, Db};
use crate::http::{self, Request, Response};
use crate::lessons::{self, LessonInput, WEAK_REVISIONS};
use crate::{connect, detect, drive, ingest, reader, setup, watch};

const PAGE: &str = include_str!("ui.html");
/// Inter, kept inside eru so the page never loads anything from the internet.
const FONT: &[u8] = include_bytes!("../assets/inter-latin.woff2");

#[derive(Default, Clone, serde::Serialize)]
struct IndexState {
    running: bool,
    done: usize,
    total: usize,
    message: String,
}

static INDEX: Mutex<Option<IndexState>> = Mutex::new(None);
/// Handwriting model download: (running, bytes done, bytes total, message).
static DOWNLOAD: Mutex<(bool, u64, u64, String)> = Mutex::new((false, 0, 0, String::new()));

fn index_state() -> IndexState {
    let mut s = INDEX
        .lock()
        .ok()
        .and_then(|s| s.clone())
        .unwrap_or_default();
    // The background watcher may be reading right now, and the button waits for it.
    if let Some((done, total)) = ingest::now()
        && (total > 0 || s.running)
    {
        s = IndexState {
            running: true,
            done,
            total,
            message: format!("Reading notebooks… {done} of {total}"),
        };
    }
    s
}

fn set_index(f: impl FnOnce(&mut IndexState)) {
    if let Ok(mut s) = INDEX.lock() {
        f(s.get_or_insert_with(Default::default));
    }
}

pub fn run(port: Option<u16>, open: bool) -> Result<()> {
    // Only this computer can reach it.
    let listener = TcpListener::bind(("127.0.0.1", port.unwrap_or(0)))
        .map_err(|e| anyhow!("could not start: {e}"))?;
    let port = listener.local_addr()?.port();
    let url = format!("http://127.0.0.1:{port}");
    println!(
        "eru is running at {url}\nKeep this window open while you use it. Press Ctrl+C to stop."
    );
    if open {
        let _ = webbrowser::open(&url);
    }
    std::thread::spawn(watch::keep_up_to_date);
    http::serve(listener, |req| {
        handle(&req, port).unwrap_or_else(|e| {
            let error = json!({ "error": format!("{e:#}") });
            Response::new(400, "application/json", error.to_string())
        })
    });
    Ok(())
}

/// Did this request come from eru's own page? Any website the user has open can send requests
/// to this computer, and could otherwise change settings or read notes.
fn is_own(host: Option<&str>, origin: Option<&str>, site: Option<&str>, port: u16) -> bool {
    let own = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let host_ok = host.is_some_and(|h| own.iter().any(|o| h.eq_ignore_ascii_case(o)));
    let origin_ok = origin.is_none_or(|v| {
        v.strip_prefix("http://")
            .is_some_and(|h| own.iter().any(|o| h.eq_ignore_ascii_case(o)))
    });
    host_ok && origin_ok && site.is_none_or(|s| s == "same-origin" || s == "none")
}

fn handle(req: &Request, port: u16) -> Result<Response> {
    // Opening eru from a link is fine; everything else has to come from its own page.
    let site = req.header("Sec-Fetch-Site").filter(|_| req.path != "/");
    if !is_own(req.header("Host"), req.header("Origin"), site, port) {
        return Ok(Response::new(403, "text/plain", "not allowed"));
    }
    let not_found = || Ok(Response::new(404, "text/plain", "not found"));
    let (query, body) = (req.query.as_str(), req.body.as_str());
    let value = match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => {
            return Ok(Response::new(200, "text/html; charset=utf-8", PAGE)
                // Nothing from the internet, and no other site may show eru inside itself.
                .with(
                    "Content-Security-Policy",
                    "default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
                     img-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
                )
                .with("Cache-Control", "no-cache"));
        }
        ("GET", "/inter.woff2") => {
            return Ok(
                Response::new(200, "font/woff2", FONT).with("Cache-Control", "max-age=31536000")
            );
        }
        ("GET", "/api/image") => {
            // Only serve page images eru made itself.
            let path = param(query, "path");
            let ok = Db::open(&config()?.db_path())?.is_page_image(&path)?;
            return match std::fs::read(&path) {
                Ok(png) if ok => Ok(Response::new(200, "image/png", png)),
                _ => not_found(),
            };
        }
        ("GET", "/api/state") => state(),
        ("GET", "/api/notebooks") => notebooks(),
        ("GET", "/api/stats") => stats(param(query, "days").parse().unwrap_or(7)),
        ("GET", "/api/search") => search(&param(query, "q")),
        ("GET", "/api/calls") => calls(),
        ("GET", "/api/progress") => progress(),
        ("POST", "/api/folders/add") => edit_folders(body, true),
        ("POST", "/api/folders/remove") => edit_folders(body, false),
        ("POST", "/api/connect") => connect_app(body),
        ("POST", "/api/disconnect") => disconnect_app(body),
        ("POST", "/api/check") => check_app(body),
        ("POST", "/api/calls/clear") => clear_calls(),
        ("POST", "/api/lessons/save") => save_lesson(body),
        ("POST", "/api/lessons/put") => put_lesson(body),
        ("POST", "/api/lessons/delete") => delete_lesson(body),
        ("POST", "/api/goal") => set_goal(body),
        ("POST", "/api/index") => start_index(),
        ("POST", "/api/reviewed") => mark_reviewed(body),
        ("POST", "/api/name") => set_name(body),
        ("POST", "/api/drive/login") => drive_login(body),
        ("POST", "/api/reader/download") => start_download(),
        _ => return not_found(),
    }?;
    Ok(Response::new(200, "application/json", value.to_string()))
}

fn param(query: &str, key: &str) -> String {
    query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default()
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(x) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(x);
            i += 3;
            continue;
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn config() -> Result<Config> {
    Config::load_or_new()
}

fn home() -> std::path::PathBuf {
    directories::BaseDirs::new()
        .map(|b| b.home_dir().to_path_buf())
        .unwrap_or_default()
}

fn state() -> Result<Value> {
    let cfg = config()?;
    let db = Db::open(&cfg.db_path())?;
    let (handwritten, unread) = db.handwriting_counts()?;
    let detected: Vec<Value> = detect::find(&home())
        .into_iter()
        .map(
            |f| json!({ "path": f.path, "label": f.label, "added": cfg.folders.contains(&f.path) }),
        )
        .collect();
    let apps: Vec<Value> = connect::APPS
        .iter()
        .map(|a| {
            json!({ "id": a.id, "name": a.name, "installed": connect::is_installed(a.id),
                    "status": connect::status(a.id) })
        })
        .collect();
    let r = reader::Reader::detect(&cfg.reader, &cfg.data_dir);
    let d = cfg.drive.clone().unwrap_or_default();
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "name": cfg.name,
        "folders": cfg.folders,
        "detected": detected,
        "apps": apps,
        "snippet": connect::snippet()?,
        "reader": {
            "ready": !r.is_none(),
            "name": r.describe(),
            "can_download": cfg!(feature = "builtin-reader") && !reader::builtin_installed(&cfg.data_dir),
            "download": DOWNLOAD.lock().map(|d| json!({ "running": d.0, "done": d.1, "total": d.2, "message": d.3 })).unwrap_or(Value::Null),
        },
        "drive": {
            "has_key": !d.client_id.is_empty() || setup::builtin_google_client().is_some(),
            "signed_in": drive::is_signed_in(&cfg.data_dir),
            "folders": d.folders.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
        },
        "counts": { "pages": db.page_count()?, "handwritten": handwritten, "unread": unread },
        "index": index_state(),
    }))
}

/// About how many bars the study graph has. Many thin bars show the rhythm of a whole year.
const BARS: i64 = 120;

fn stats(days: i64) -> Result<Value> {
    let days = days.clamp(1, 3650);
    let cfg = config()?;
    let db = Db::open(&cfg.db_path())?;
    let now = Utc::now();
    let today = Local::now().date_naive();
    // The range covers whole days, ending today. The same length before it is for comparison.
    let first_day = today - Duration::days(days - 1);
    let (mut sessions, mut before) = (vec![], 0);
    for s in db.sessions(now - Duration::days(days * 2 + 1), cfg.session_gap_minutes)? {
        let day = s.started.with_timezone(&Local).date_naive();
        if day >= first_day {
            sessions.push(s);
        } else if day >= first_day - Duration::days(days) {
            before += s.minutes;
        }
    }

    // A week gets a bar for every 2 hours, longer ranges one for every day or few days.
    let hours = if days <= 7 {
        2
    } else {
        24 * (days as u64).div_ceil(BARS as u64) as i64
    };
    let count = (days * 24 + hours - 1) / hours;
    let mut bars = vec![0i64; count as usize];
    // Study heat: weekday (Mon = 0) by hour of day.
    let mut heat = vec![vec![0i64; 24]; 7];
    let mut by_notebook: HashMap<&str, i64> = HashMap::new();
    for s in &sessions {
        *by_notebook.entry(&s.notebook).or_default() += s.minutes;
        let local = s.started.with_timezone(&Local);
        let hour = (local.date_naive() - first_day).num_days() * 24 + local.hour() as i64;
        bars[((hour / hours).max(0) as usize).min(count as usize - 1)] += s.minutes;
        heat[local.weekday().num_days_from_monday() as usize][local.hour() as usize] += s.minutes;
    }
    let bars: Vec<Value> = bars
        .into_iter()
        .enumerate()
        .map(|(i, minutes)| {
            let from = first_day.and_time(Default::default()) + Duration::hours(i as i64 * hours);
            json!({ "from": from.format("%Y-%m-%dT%H:%M").to_string(), "minutes": minutes })
        })
        .collect();

    let mut top: Vec<_> = by_notebook.into_iter().collect();
    top.sort_by_key(|&(name, minutes)| (-minutes, name));
    let top: Vec<Value> = top
        .iter()
        .take(10)
        .map(|(name, minutes)| json!({ "notebook": name, "minutes": minutes }))
        .collect();

    let times = db.study_times()?;
    let studied: BTreeSet<_> = times
        .iter()
        .map(|(_, at)| at.with_timezone(&Local).date_naive())
        .collect();
    let (streak, best) = db::streak(&studied, today);
    let (marked, revised) = db.weak_counts(WEAK_REVISIONS)?;
    let minutes = sessions.iter().map(|s| s.minutes).sum::<i64>();
    Ok(json!({
        "days": days,
        "minutes": minutes,
        // Percent change against the period before; null when there is nothing to compare with.
        "change": (before > 0).then(|| (minutes - before) as f64 * 100.0 / before as f64),
        "bar_hours": hours,
        "bars": bars,
        "heat": heat,
        "top_notebooks": top,
        "session_count": sessions.len(),
        "sessions": sessions.iter().take(100).collect::<Vec<_>>(),
        "pages_added": db.pages_added(now - Duration::days(30))?,
        "streak": { "days": streak, "best": best },
        "due": db::reviews_due(&times, now, &Local),
        "weak": { "marked": marked, "revised": revised },
        "weak_spots": db.weak_spots(WEAK_REVISIONS, 30)?,
        "neglected": db.neglected(14, now)?.into_iter().take(6).collect::<Vec<_>>(),
    }))
}

fn image_url(path: Option<String>) -> Option<String> {
    path.map(|p| format!("/api/image?path={}", encode(&p)))
}

fn notebooks() -> Result<Value> {
    let mut list = Db::open(&config()?.db_path())?.notebooks()?;
    for n in &mut list {
        n.image = image_url(n.image.take());
    }
    Ok(json!({ "notebooks": list }))
}

#[derive(Deserialize)]
struct NotebookArg {
    notebook: String,
}

fn mark_reviewed(body: &str) -> Result<Value> {
    let arg: NotebookArg = serde_json::from_str(body)?;
    Db::open(&config()?.db_path())?.mark_reviewed(&arg.notebook, Utc::now())?;
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct NameArg {
    name: String,
}

fn set_name(body: &str) -> Result<Value> {
    let arg: NameArg = serde_json::from_str(body)?;
    let mut cfg = config()?;
    cfg.name = arg.name.trim().chars().take(40).collect();
    cfg.save()?;
    Ok(json!({ "ok": true }))
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn search(q: &str) -> Result<Value> {
    let cfg = config()?;
    let db = Db::open(&cfg.db_path())?;
    let mut hits = db.search(q, None, 12)?;
    for h in &mut hits {
        h.image_path = image_url(h.image_path.take());
    }
    Ok(json!({ "hits": hits }))
}

#[derive(Deserialize)]
struct PathArg {
    path: String,
}

fn edit_folders(body: &str, add: bool) -> Result<Value> {
    let arg: PathArg = serde_json::from_str(body)?;
    let mut cfg = config()?;
    let path = std::path::PathBuf::from(arg.path.trim().trim_matches('"'));
    if add {
        let path =
            full_path(&path).map_err(|_| anyhow!("That folder doesn't exist on this computer."))?;
        if !path.is_dir() {
            return Err(anyhow!("That's a file, not a folder."));
        }
        if !cfg.folders.contains(&path) {
            cfg.folders.push(path);
        }
    } else {
        cfg.folders.retain(|f| f != &path);
    }
    cfg.save()?;
    if !add {
        ingest::prune(&cfg, &Db::open(&cfg.db_path())?)?;
    }
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct AppArg {
    app: String,
}

fn connect_app(body: &str) -> Result<Value> {
    let arg: AppArg = serde_json::from_str(body)?;
    Ok(json!({ "next": connect::run(&arg.app)? }))
}

fn disconnect_app(body: &str) -> Result<Value> {
    let arg: AppArg = serde_json::from_str(body)?;
    connect::disconnect(&arg.app)?;
    Ok(json!({ "ok": true }))
}

fn check_app(body: &str) -> Result<Value> {
    let arg: AppArg = serde_json::from_str(body)?;
    Ok(json!({ "tools": connect::check(&arg.app)? }))
}

fn calls() -> Result<Value> {
    let db = Db::open(&config()?.db_path())?;
    Ok(json!({ "calls": db.agent_calls(100)? }))
}

fn clear_calls() -> Result<Value> {
    Db::open(&config()?.db_path())?.clear_agent_calls()?;
    Ok(json!({ "ok": true }))
}

/// Courses, lessons and weekly study time.
fn progress() -> Result<Value> {
    let cfg = config()?;
    let db = Db::open(&cfg.db_path())?;
    let (now, today) = (Utc::now(), Local::now().date_naive());
    let sessions = db.sessions(lessons::weeks_since(now), cfg.session_gap_minutes)?;
    let month = db.sessions(now - Duration::days(30), cfg.session_gap_minutes)?;
    Ok(json!({
        "goal": cfg.weekly_goal_minutes,
        "weeks": lessons::weeks(&sessions, today, &Local),
        "courses": lessons::courses(&db, &month, today)?,
    }))
}

fn save_lesson(body: &str) -> Result<Value> {
    let arg: LessonInput = serde_json::from_str(body)?;
    lessons::save(&Db::open(&config()?.db_path())?, &arg)?;
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct PutArg {
    id: Option<i64>,
    #[serde(flatten)]
    lesson: LessonInput,
}

fn put_lesson(body: &str) -> Result<Value> {
    let arg: PutArg = serde_json::from_str(body)?;
    lessons::put(&Db::open(&config()?.db_path())?, arg.id, &arg.lesson)?;
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct IdArg {
    id: i64,
}

fn delete_lesson(body: &str) -> Result<Value> {
    let arg: IdArg = serde_json::from_str(body)?;
    Db::open(&config()?.db_path())?.delete_lesson(arg.id)?;
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct GoalArg {
    minutes: i64,
}

fn set_goal(body: &str) -> Result<Value> {
    let arg: GoalArg = serde_json::from_str(body)?;
    let mut cfg = config()?;
    // A week has 168 hours.
    cfg.weekly_goal_minutes = arg.minutes.clamp(0, 168 * 60);
    cfg.save()?;
    Ok(json!({ "ok": true }))
}

fn start_index() -> Result<Value> {
    if index_state().running {
        return Ok(json!({ "ok": true }));
    }
    set_index(|s| {
        *s = IndexState {
            running: true,
            message: "Looking for notes…".into(),
            ..Default::default()
        }
    });
    std::thread::spawn(|| {
        let result = (|| -> Result<usize> {
            let cfg = config()?;
            if let Some(d) = &cfg.drive {
                set_index(|s| s.message = "Checking Google Drive…".into());
                drive::sync(d, &cfg.data_dir)?;
            }
            let db = Db::open(&cfg.db_path())?;
            let r = reader::Reader::detect(&cfg.reader, &cfg.data_dir);
            ingest::index_all_with(&cfg, &db, &r, &|done, total| {
                set_index(|s| {
                    s.done = done;
                    s.total = total;
                })
            })
        })();
        set_index(|s| {
            s.running = false;
            s.message = match result {
                Ok(0) => "Everything is up to date.".into(),
                Ok(n) => format!("Done: {n} pages updated."),
                Err(e) => format!("Stopped: {e}"),
            };
        });
    });
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize, Default)]
struct DriveArg {
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    client_secret: String,
}

fn drive_login(body: &str) -> Result<Value> {
    let arg: DriveArg = serde_json::from_str(body).unwrap_or_default();
    let mut cfg = config()?;
    let mut d = cfg.drive.clone().unwrap_or_default();
    if !arg.client_id.is_empty() {
        d.client_id = arg.client_id;
        d.client_secret = arg.client_secret;
    } else if d.client_id.is_empty() {
        let (id, secret) =
            setup::builtin_google_client().ok_or_else(|| anyhow!("needs a Google key"))?;
        d.client_id = id;
        d.client_secret = secret;
    }
    // Blocks until the user approves in the browser tab that opens.
    drive::login(&d, &cfg.data_dir)?;
    if d.folders.is_empty() {
        for hint in ["goodnotes", "notability"] {
            for f in drive::find_folders(&d, &cfg.data_dir, hint)? {
                if !d.folders.contains(&f) {
                    d.folders.push(f);
                }
            }
        }
    }
    let mirror = drive::mirror_root(&cfg.data_dir);
    std::fs::create_dir_all(&mirror)?;
    if !cfg.folders.contains(&mirror) {
        cfg.folders.push(mirror);
    }
    let names: Vec<String> = d.folders.iter().map(|f| f.name.clone()).collect();
    cfg.drive = Some(d);
    cfg.save()?;
    Ok(json!({ "ok": true, "folders": names }))
}

fn start_download() -> Result<Value> {
    {
        let mut d = DOWNLOAD.lock().map_err(|_| anyhow!("busy"))?;
        if d.0 {
            return Ok(json!({ "ok": true }));
        }
        *d = (true, 0, 0, "Starting download…".into());
    }
    std::thread::spawn(|| {
        let result = download_model();
        if let Ok(mut d) = DOWNLOAD.lock() {
            d.0 = false;
            d.3 = match result {
                Ok(()) => {
                    let _ = start_index();
                    "Downloaded. eru is reading your handwriting now.".into()
                }
                Err(e) => format!("Download stopped: {e}"),
            };
        }
    });
    Ok(json!({ "ok": true }))
}

#[cfg(feature = "builtin-reader")]
fn download_model() -> Result<()> {
    let cfg = config()?;
    crate::vlm::download(&cfg.data_dir, &|done, total| {
        if let Ok(mut d) = DOWNLOAD.lock() {
            d.1 = done;
            d.2 = total;
            d.3 = format!("Downloading… {} of {} MB", done >> 20, total >> 20);
        }
    })
}

#[cfg(not(feature = "builtin-reader"))]
fn download_model() -> Result<()> {
    Err(anyhow!(
        "this copy of eru was built without the handwriting reader"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_answers_its_own_page() {
        let host = Some("127.0.0.1:4000");
        assert!(is_own(host, None, None, 4000));
        assert!(is_own(
            Some("localhost:4000"),
            Some("http://localhost:4000"),
            Some("same-origin"),
            4000
        ));
        // Another website sending requests here.
        assert!(!is_own(host, Some("https://evil.com"), None, 4000));
        assert!(!is_own(host, Some("null"), None, 4000));
        assert!(!is_own(host, None, Some("cross-site"), 4000));
        // Another website whose name was pointed at this computer.
        assert!(!is_own(Some("evil.com:4000"), None, None, 4000));
        assert!(!is_own(None, None, None, 4000));
    }
}
