//! eru's window: a small local web page (setup, study stats, search) served on this computer
//! only. Later the same page becomes the desktop app's window.

use std::collections::{BTreeSet, HashMap};
use std::net::TcpListener;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{Result, anyhow};
use chrono::{Datelike, Duration, Local, Timelike, Utc};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config::{Area, Config, Plan, Style, full_path};
use crate::db::{self, Db};
use crate::http::{self, Request, Response};
use crate::lessons::{self, LessonInput};
use crate::{connect, detect, drive, embed, ingest, reader, review, setup, watch};

const PAGE: &str = include_str!("ui.html");
/// Inter, kept inside eru so the page never loads anything from the internet.
/// The turning tiles behind the dashboard, the same ones as on the website.
const TILES: &str = include_str!("../site/tiles.js");
const FONT: &[u8] = include_bytes!("../assets/inter-latin.woff2");

#[derive(Default, Clone, serde::Serialize)]
struct IndexState {
    running: bool,
    done: usize,
    total: usize,
    message: String,
    /// The notes are saved and only their handwriting is still being read.
    usable: bool,
    /// This many handwritten pages wait until the computer isn't being used.
    waiting: usize,
}

static INDEX: Mutex<Option<IndexState>> = Mutex::new(None);
/// Handwriting model download: (running, bytes done, bytes total, message).
static DOWNLOAD: Mutex<Download> = Mutex::new((false, 0, 0, String::new()));
/// The same for the small model behind search by meaning.
static MEANING: Mutex<Download> = Mutex::new((false, 0, 0, String::new()));
type Download = (bool, u64, u64, String);

/// What takes long to find out: note folders (cloud drives answer slowly) and whether Ollama is
/// running (Windows takes 2 seconds to say no). The window must never wait for it, so it is
/// looked up in the background and shown a little later.
#[derive(Clone)]
struct Slow {
    at: Instant,
    detected: Vec<detect::Found>,
    apps: Vec<bool>,
    reader: reader::Reader,
    /// Note folders that can't be opened right now.
    missing: Vec<std::path::PathBuf>,
}

static SLOW: Mutex<Option<Slow>> = Mutex::new(None);
/// How old it may get before eru looks again.
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_secs(30);

fn slow() -> Option<Slow> {
    static LOOKING: AtomicBool = AtomicBool::new(false);
    let known = SLOW.lock().ok().and_then(|s| s.clone());
    if known.as_ref().is_none_or(|s| s.at.elapsed() > LOOK_AGAIN)
        && !LOOKING.swap(true, Ordering::SeqCst)
    {
        std::thread::spawn(|| {
            /// Lets the next look start, also if this one crashes.
            struct Done;
            impl Drop for Done {
                fn drop(&mut self) {
                    LOOKING.store(false, Ordering::SeqCst);
                }
            }
            let _done = Done;
            let Ok(cfg) = config() else { return };
            let found = std::thread::spawn(|| detect::find(&home()));
            let reader = reader::Reader::detect(&cfg.reader, &cfg.data_dir);
            let apps = connect::APPS
                .iter()
                .map(|a| connect::is_installed(a.id))
                .collect();
            let detected = found.join().unwrap_or_default();
            let missing = cfg
                .folders
                .iter()
                .filter(|f| std::fs::read_dir(f).is_err())
                .cloned()
                .collect();
            if let Ok(mut s) = SLOW.lock() {
                *s = Some(Slow {
                    at: Instant::now(),
                    detected,
                    apps,
                    reader,
                    missing,
                });
            }
        });
    }
    known
}

fn index_state() -> IndexState {
    let mut s = INDEX
        .lock()
        .ok()
        .and_then(|s| s.clone())
        .unwrap_or_default();
    // The background watcher may be reading right now, and the button waits for it.
    if let Some(p) = ingest::now()
        && (p.total > 0 || s.running)
    {
        if p.waiting {
            return IndexState {
                usable: true,
                waiting: p.total - p.done,
                message: p.message() + ".",
                ..Default::default()
            };
        }
        s = IndexState {
            running: true,
            done: p.done,
            total: p.total,
            message: p.message(),
            usable: p.handwriting,
            waiting: 0,
        };
    }
    s
}

fn set_index(f: impl FnOnce(&mut IndexState)) {
    if let Ok(mut s) = INDEX.lock() {
        f(s.get_or_insert_with(Default::default));
    }
}

/// Is this the desktop app's window, on a system where the app can stay in the background? The
/// Store version can't start with Windows yet, and Linux desktops often have no tray.
static IN_APP: AtomicBool = AtomicBool::new(false);

fn can_stay() -> bool {
    IN_APP.load(Ordering::Relaxed)
        && cfg!(any(windows, target_os = "macos"))
        && crate::store::command().is_none()
}

/// The desktop app reads these lines: whether to stay when its window closes, and what to
/// show in the tray.
fn tell_app() {
    static SAID: Mutex<String> = Mutex::new(String::new());
    let Ok(cfg) = config() else { return };
    let stay = can_stay() && cfg.always_on == Some(true);
    let status = Db::open(&cfg.db_path())
        .and_then(|db| status(&cfg, &db))
        .unwrap_or_default();
    let now = format!("always-on {stay}\nstatus {status}");
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if *said != now {
        use std::io::Write;
        // Not `println!`, which panics when the app has just closed.
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{now}").and_then(|()| out.flush());
        *said = now;
    }
}

/// How eru is doing, in one short line.
fn status(cfg: &Config, db: &Db) -> Result<String> {
    if let Some(problem) = problems(cfg, db)?.first() {
        return Ok(problem.0.clone());
    }
    Ok(match db.last_note()? {
        Some(at) => format!("Last change to your notes: {}", ago(Utc::now() - at)),
        None => "No notes yet".into(),
    })
}

fn ago(time: Duration) -> String {
    let count = |n: i64, unit: &str| format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match time.num_minutes() {
        ..2 => "just now".into(),
        m @ 2..60 => count(m, "minute"),
        m @ 60..1440 => count(m / 60, "hour"),
        m => count(m / 1440, "day"),
    }
}

/// Without a change for this many days, the backup may have stopped.
const QUIET_DAYS: i64 = 7;

/// What keeps new notes from arriving: a short title, and what to do about it.
fn problems(cfg: &Config, db: &Db) -> Result<Vec<(String, String)>> {
    let mut list = vec![];
    if db.kept(db::SIGNED_OUT)?.is_some() && cfg.drive.is_some() {
        list.push((
            "Google Drive needs you to sign in again".into(),
            "New notes don't arrive until you do. It's in Settings.".into(),
        ));
    }
    for f in slow().map(|s| s.missing).unwrap_or_default() {
        if cfg.folders.contains(&f) {
            list.push((
                "eru can't open a notes folder".into(),
                format!(
                    "Is the drive connected, and its app running? {}",
                    f.display()
                ),
            ));
        }
    }
    if let Some(at) = db.last_note()?
        && (Utc::now() - at).num_days() >= QUIET_DAYS
    {
        list.push((
            format!(
                "No changes to your notes for {} days",
                (Utc::now() - at).num_days()
            ),
            "If you have been writing, check that Auto-Backup is still on in your note app.".into(),
        ));
    }
    Ok(list)
}

pub fn run(port: Option<u16>, open: bool, app: bool) -> Result<()> {
    IN_APP.store(app, Ordering::Relaxed);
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
    slow();
    if app {
        std::thread::spawn(|| {
            loop {
                tell_app();
                // Not more often: this also looks at the notes folders, with the window closed.
                std::thread::sleep(std::time::Duration::from_secs(300));
            }
        });
    }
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
                    "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'unsafe-inline'; \
                     img-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
                )
                .with("Cache-Control", "no-cache"));
        }
        ("GET", "/inter.woff2") => {
            return Ok(
                Response::new(200, "font/woff2", FONT).with("Cache-Control", "max-age=31536000")
            );
        }
        ("GET", "/tiles.js") => {
            return Ok(Response::new(200, "text/javascript; charset=utf-8", TILES)
                .with("Cache-Control", "no-cache"));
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
        ("POST", "/api/index/now") => read_now(body),
        ("POST", "/api/always-on") => set_always_on(body),
        ("POST", "/api/readings/forget") => forget_readings(),
        ("POST", "/api/opened") => opened(body),
        ("POST", "/api/reviewed") => mark_reviewed(body),
        ("POST", "/api/name") => set_name(body),
        ("POST", "/api/plan") => set_plan(body),
        ("POST", "/api/meaning/download") => start_meaning(),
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

/// Change the settings one request at a time, always starting from what is saved now.
fn change_config(change: impl FnOnce(&mut Config)) -> Result<Config> {
    static CHANGING: Mutex<()> = Mutex::new(());
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    let mut cfg = config()?;
    change(&mut cfg);
    cfg.save()?;
    Ok(cfg)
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
    let slow = slow();
    let detected: Vec<Value> = slow
        .iter()
        .flat_map(|s| &s.detected)
        .map(
            |f| json!({ "path": f.path, "label": f.label, "added": cfg.folders.contains(&f.path) }),
        )
        .collect();
    let apps: Vec<Value> = connect::APPS
        .iter()
        .enumerate()
        .map(|(i, a)| {
            json!({ "id": a.id, "name": a.name, "status": connect::status(a.id),
                    "installed": slow.as_ref().is_some_and(|s| s.apps[i]) })
        })
        .collect();
    let downloaded = reader::builtin_installed(&cfg.data_dir);
    // Without a question to Ollama this is instant.
    let asks_ollama = match cfg.reader.backend.as_str() {
        "builtin" | "apple" | "windows" | "none" => false,
        "ollama" => true,
        _ => !downloaded,
    };
    let r = if !asks_ollama {
        reader::Reader::detect(&cfg.reader, &cfg.data_dir)
    } else {
        slow.as_ref()
            .map_or(reader::Reader::None, |s| s.reader.clone())
    };
    let (known, to_know) = db.meaning_counts(embed::MODEL)?;
    let d = cfg.drive.clone().unwrap_or_default();
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "name": cfg.name,
        "plan": cfg.plan,
        "goal": cfg.weekly_goal_minutes,
        // False for the first moment, until the note folders and apps have been looked for.
        "looked": slow.is_some(),
        "folders": cfg.folders,
        "detected": detected,
        "apps": apps,
        "snippet": connect::snippet()?,
        "reader": {
            "ready": !r.is_none(),
            "name": r.describe(),
            "can_download": reader::can_download(&cfg.data_dir),
            "better": downloaded,
            "download": progress_of(&DOWNLOAD),
        },
        "meaning": {
            "available": cfg!(feature = "builtin-reader"),
            "ready": embed::is_installed(&cfg.data_dir),
            "pages": known,
            "of": to_know,
            "download": progress_of(&MEANING),
        },
        "drive": {
            "has_key": !d.client_id.is_empty() || setup::builtin_google_client().is_some(),
            "signed_in": drive::is_signed_in(&cfg.data_dir) && db.kept(db::SIGNED_OUT)?.is_none(),
            "folders": d.folders.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
        },
        "counts": { "pages": db.page_count()?, "handwritten": handwritten, "unread": unread },
        "index": index_state(),
        "read_now": db.kept(db::READ_NOW)?.is_some(),
        "ai_readings": db.ai_readings()?,
        "last_note": db.last_note()?,
        "problems": problems(&cfg, &db)?
            .into_iter()
            .map(|(title, text)| json!({ "title": title, "text": text }))
            .collect::<Vec<_>>(),
        "always_on": { "offered": can_stay(), "on": cfg.always_on },
    }))
}

fn progress_of(d: &Mutex<Download>) -> Value {
    d.lock()
        .map(|d| json!({ "running": d.0, "done": d.1, "total": d.2, "message": d.3 }))
        .unwrap_or(Value::Null)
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
    let review = review::overview(
        &db,
        &cfg.plan,
        &lessons::courses(&db, &[], today)?,
        now,
        &Local,
    )?;
    let (marked, revised) = review.weak_counts();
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
        "due": review.due(),
        "weak": { "marked": marked, "revised": revised },
        "weak_spots": review.weak_spots.iter().take(30).collect::<Vec<_>>(),
        "review": { "areas": review.areas, "items": review.items },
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
    change_config(|cfg| cfg.name = arg.name.trim().chars().take(40).collect())?;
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
    let mut hits = embed::search(&cfg.data_dir, &db, q, None, 12)?;
    for h in &mut hits {
        h.image_path = image_url(h.image_path.take());
    }
    Ok(json!({ "hits": hits }))
}

#[derive(Deserialize)]
struct PathArg {
    path: String,
}

/// The user looks at a page, so its handwriting is read next.
fn opened(body: &str) -> Result<Value> {
    let arg: PathArg = serde_json::from_str(body)?;
    Db::open(&config()?.db_path())?.ask_for_picture(&arg.path)?;
    Ok(json!({ "ok": true }))
}

fn edit_folders(body: &str, add: bool) -> Result<Value> {
    let arg: PathArg = serde_json::from_str(body)?;
    let path = std::path::PathBuf::from(arg.path.trim().trim_matches('"'));
    if add {
        let path =
            full_path(&path).map_err(|_| anyhow!("That folder doesn't exist on this computer."))?;
        if !path.is_dir() {
            return Err(anyhow!("That's a file, not a folder."));
        }
        change_config(|cfg| {
            if !cfg.folders.contains(&path) {
                cfg.folders.push(path);
            }
        })?;
    } else {
        let cfg = change_config(|cfg| cfg.folders.retain(|f| f != &path))?;
        ingest::forget_outside(&cfg, &Db::open(&cfg.db_path())?)?;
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
    let courses = lessons::courses(&db, &[], Local::now().date_naive())?;
    // Everything an AI app went over counts here, also outside the areas studied now.
    let o = review::overview(&db, &Plan::default(), &courses, Utc::now(), &Local)?;
    Ok(json!({
        "calls": db.agent_calls(100)?,
        "chats": db.chats()?,
        "confidence": o.confidence,
        "topics": o.topics.iter().take(50).collect::<Vec<_>>(),
    }))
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
    // A week has 168 hours.
    change_config(|cfg| cfg.weekly_goal_minutes = arg.minutes.clamp(0, 168 * 60))?;
    Ok(json!({ "ok": true }))
}

/// Courses are named after folders and files, and those can be this long.
const LONGEST_NAME: usize = 255;

#[derive(Deserialize)]
struct PlanArg {
    style: Style,
    areas: Vec<Area>,
    #[serde(default)]
    minutes: Option<i64>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    settled: bool,
}

/// Save what the user studies and how. This also ends the first-run questions.
fn set_plan(body: &str) -> Result<Value> {
    let arg: PlanArg = serde_json::from_str(body)?;
    let mut areas: Vec<Area> = vec![];
    for mut a in arg.areas {
        a.name = a.name.trim().chars().take(LONGEST_NAME).collect();
        if !a.name.is_empty()
            && !areas
                .iter()
                .any(|b| b.name.to_lowercase() == a.name.to_lowercase())
        {
            areas.push(a);
        }
    }
    change_config(|cfg| {
        cfg.plan = Plan {
            onboarded: true,
            settled: arg.settled || cfg.plan.settled,
            style: arg.style,
            areas,
        };
        if let Some(m) = arg.minutes {
            cfg.weekly_goal_minutes = m.clamp(0, 168 * 60);
        }
        if let Some(n) = arg.name {
            cfg.name = n.trim().chars().take(40).collect();
        }
    })?;
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct OnArg {
    on: bool,
}

/// Read the handwriting while the user works, or wait for a break again.
fn read_now(body: &str) -> Result<Value> {
    let arg: OnArg = serde_json::from_str(body)?;
    Db::open(&config()?.db_path())?.keep(db::READ_NOW, arg.on.then_some("yes"))?;
    Ok(json!({ "ok": true }))
}

fn set_always_on(body: &str) -> Result<Value> {
    let arg: OnArg = serde_json::from_str(body)?;
    change_config(|cfg| cfg.always_on = Some(arg.on))?;
    // Answer first: without a window, turning it off ends the app and this program with it.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(300));
        tell_app();
    });
    Ok(json!({ "ok": true }))
}

fn forget_readings() -> Result<Value> {
    Db::open(&config()?.db_path())?.forget_ai_readings()?;
    ingest::folder_changed();
    start_index()
}

/// How long the button waits for an eru that is busy with the notes already.
const PATIENCE: usize = 20;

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
        let settings = watch::settings_time();
        let result = (|| -> Result<usize> {
            let cfg = config()?;
            if let Some(d) = &cfg.drive {
                set_index(|s| s.message = "Checking Google Drive…".into());
                drive::sync(d, &cfg.data_dir)?;
            }
            let db = Db::open(&cfg.db_path())?;
            // Whoever has the notes right now, such as the eru of an AI app, may be waiting for
            // the user to take a break. It looks for new notes in the meantime.
            let lock = ingest::index_lock(&cfg)?;
            for _ in 0..PATIENCE {
                if lock.try_lock().is_ok() {
                    break;
                }
                ingest::folder_changed();
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            if lock.try_lock().is_err() {
                return Ok(0);
            }
            drop(lock);
            let r = reader::Reader::detect(&cfg.reader, &cfg.data_dir);
            // How far it is comes from `ingest::now`.
            ingest::index_all(&cfg, &db, &r, settings, &|_| {})
        })();
        set_index(|s| {
            s.running = false;
            s.message = match result {
                // It stopped early, and the watcher continues with the new settings.
                Ok(_) if watch::settings_time() != settings => String::new(),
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
    let cfg = config()?;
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
    let names: Vec<String> = d.folders.iter().map(|f| f.name.clone()).collect();
    Db::open(&cfg.db_path())?.keep(db::SIGNED_OUT, None)?;
    // The user may have changed other settings while Google's page was open.
    change_config(|cfg| {
        if !cfg.folders.contains(&mirror) {
            cfg.folders.push(mirror);
        }
        cfg.drive = Some(d);
    })?;
    Ok(json!({ "ok": true, "folders": names }))
}

/// Downloads to the data folder, and says how far it is: bytes so far and in all.
type Fetch = fn(&std::path::Path, &dyn Fn(u64, u64)) -> Result<()>;

/// Download in the background, then read the notes again to use what was downloaded.
fn start(state: &'static Mutex<Download>, done: &'static str, download: Fetch) -> Result<Value> {
    {
        let mut d = state.lock().map_err(|_| anyhow!("busy"))?;
        if d.0 {
            return Ok(json!({ "ok": true }));
        }
        *d = (true, 0, 0, "Starting download…".into());
    }
    std::thread::spawn(move || {
        let result = config().and_then(|cfg| {
            download(&cfg.data_dir, &|done, total| {
                if let Ok(mut d) = state.lock() {
                    d.1 = done;
                    d.2 = total;
                    d.3 = format!("Downloading… {} of {} MB", done >> 20, total >> 20);
                }
            })
        });
        if let Ok(mut d) = state.lock() {
            d.0 = false;
            d.3 = match result {
                Ok(()) => {
                    // Saving the settings again has whichever eru keeps the notes up to date
                    // start over with what was downloaded.
                    let _ = change_config(|_| ());
                    let _ = start_index();
                    done.into()
                }
                Err(e) => format!("Download stopped: {e}"),
            };
        }
    });
    Ok(json!({ "ok": true }))
}

fn start_download() -> Result<Value> {
    start(
        &DOWNLOAD,
        "Downloaded. eru is reading your handwriting now.",
        download_reader,
    )
}

fn start_meaning() -> Result<Value> {
    start(&MEANING, "", embed::download)
}

#[cfg(feature = "builtin-reader")]
use crate::vlm::download as download_reader;

#[cfg(not(feature = "builtin-reader"))]
fn download_reader(_: &std::path::Path, _: &dyn Fn(u64, u64)) -> Result<()> {
    Err(anyhow!(
        "this copy of eru was built without the handwriting reader"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Merging two changes once dropped the line that makes a button work.
    #[test]
    fn every_button_with_an_id_is_used_by_the_script() {
        let page = PAGE;
        let ids: Vec<_> = page
            .split("<button")
            .skip(1)
            .filter_map(|b| {
                b.split('>')
                    .next()?
                    .split(" id=\"")
                    .nth(1)?
                    .split('"')
                    .next()
            })
            .filter(|id| !id.contains('$'))
            .collect();
        assert!(ids.len() > 20, "found only {}", ids.len());
        for id in ids {
            assert!(
                page.contains(&format!("#{id}'")) || page.contains(&format!("'{id}'")),
                "nothing happens when #{id} is pressed"
            );
        }
    }

    #[test]
    fn says_how_long_ago_in_words() {
        assert_eq!(ago(Duration::seconds(-5)), "just now");
        assert_eq!(ago(Duration::minutes(4)), "4 minutes ago");
        assert_eq!(ago(Duration::minutes(61)), "1 hour ago");
        assert_eq!(ago(Duration::days(9)), "9 days ago");
    }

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
