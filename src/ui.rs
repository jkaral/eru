//! eru's window: a small local web page (setup, study stats, search) served on this computer
//! only. Later the same page becomes the desktop app's window.

use std::net::TcpListener;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::{Result, anyhow};
use chrono::{Duration, Local, Utc};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config::{Area, Config, Emphasis, Plan, Style, full_path};
use crate::db::{self, Db};
use crate::http::{self, Request, Response};
use crate::{
    connect, detect, drive, embed, exams, ingest, lessons, office, practise, reader, review, setup,
    update, watch,
};

const PAGE: &str = include_str!("ui.html");
/// Draws the ground of blocks. The website uses the same file.
const BLOCKS: &str = include_str!("../site/blocks.js");
/// The type, kept inside eru so the page never loads anything from the internet. The two `-ext` files have the letters
/// of languages such as Czech, Polish and Turkish.
const TYPE: [(&str, &[u8]); 4] = [
    (
        "/text.woff2",
        include_bytes!("../site/fonts/schibsted-grotesk.woff2"),
    ),
    (
        "/text-ext.woff2",
        include_bytes!("../assets/schibsted-grotesk-ext.woff2"),
    ),
    (
        "/pixel.woff2",
        include_bytes!("../site/fonts/jersey-25.woff2"),
    ),
    (
        "/pixel-ext.woff2",
        include_bytes!("../assets/jersey-25-ext.woff2"),
    ),
];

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
    /// Note folders without anything to read, and why.
    barren: Vec<(std::path::PathBuf, (&'static str, &'static str))>,
}

static SLOW: Mutex<Option<Slow>> = Mutex::new(None);
/// How old it may get before eru looks again.
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_secs(30);
/// A folder was added, so look again now.
static LOOK_NOW: AtomicBool = AtomicBool::new(false);
/// How often eru has looked.
static LOOKED: AtomicUsize = AtomicUsize::new(0);

fn slow() -> Option<Slow> {
    static LOOKING: AtomicBool = AtomicBool::new(false);
    let known = SLOW.lock().ok().and_then(|s| s.clone());
    if (LOOK_NOW.load(Ordering::SeqCst)
        || known.as_ref().is_none_or(|s| s.at.elapsed() > LOOK_AGAIN))
        && !LOOKING.swap(true, Ordering::SeqCst)
    {
        LOOK_NOW.store(false, Ordering::SeqCst);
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
            let (there, missing): (Vec<_>, Vec<_>) = cfg
                .folders
                .iter()
                .cloned()
                .partition(|f| std::fs::read_dir(f).is_ok());
            // eru's own copies, such as the one of Google Drive, can still be on their way.
            let barren = there
                .into_iter()
                .filter(|f| !f.starts_with(&cfg.data_dir))
                .filter_map(|f| detect::nothing_to_read(&f).map(|why| (f, why)))
                .collect();
            LOOKED.fetch_add(1, Ordering::SeqCst);
            if let Ok(mut s) = SLOW.lock() {
                *s = Some(Slow {
                    at: Instant::now(),
                    detected,
                    apps,
                    reader,
                    missing,
                    barren,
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

/// Something that changes when the window may have something new to show. The window asks every few
/// seconds, so this only looks at when files changed.
fn pulse() -> Result<Value> {
    if LOOK_NOW.load(Ordering::SeqCst) {
        slow();
    }
    let db = config()?.db_path();
    let mut log = db.clone().into_os_string();
    log.push("-wal");
    let changed = [Config::path()?, db, log.into()]
        .map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok());
    let index = index_state();
    let now = (
        changed,
        LOOKED.load(Ordering::SeqCst),
        index.running,
        index.waiting,
    );
    Ok(json!({ "now": format!("{now:?}") }))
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
    let gone = db.gone_folders()?;
    for f in cfg.drive.iter().flat_map(|d| &d.folders) {
        // It may have been removed in Settings since.
        if gone.contains(&f.id) {
            list.push((
                // The desktop app gets this as one line, and a name in Drive can have several.
                format!(
                    "eru can't find \"{}\" in Google Drive",
                    f.name.split_whitespace().collect::<Vec<_>>().join(" ")
                ),
                "It was deleted there, or isn't shared with you any more. The notes that eru has stay. \
                 If you don't need them, remove the folder in Settings."
                    .into(),
            ));
        }
    }
    let slow = slow();
    for (f, (title, text)) in slow.iter().flat_map(|s| &s.barren) {
        if cfg.folders.contains(f) {
            list.push((title.to_string(), format!("{text} {}", f.display())));
        }
    }
    for f in slow.map(|s| s.missing).unwrap_or_default() {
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
    std::thread::spawn(|| {
        loop {
            let _ = look_for_update();
            std::thread::sleep(std::time::Duration::from_secs(600));
        }
    });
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
        ("GET", "/blocks.js") => {
            return Ok(Response::new(200, "text/javascript; charset=utf-8", BLOCKS)
                .with("Cache-Control", "no-cache"));
        }
        ("GET", path) if TYPE.iter().any(|(name, _)| *name == path) => {
            let (_, bytes) = TYPE.iter().find(|(name, _)| *name == path).unwrap();
            return Ok(
                Response::new(200, "font/woff2", *bytes).with("Cache-Control", "max-age=86400")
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
        ("GET", "/api/look") => {
            // The file can be on a cloud drive that is slow or away. The window shows the text then.
            let page = param(query, "page").parse().unwrap_or(0);
            let db = Db::open(&config()?.db_path())?;
            return match ingest::look_at(&db, &param(query, "notebook"), page) {
                Ok(png) => Ok(Response::new(200, "image/png", png)),
                Err(e) => {
                    tracing::warn!(error = %e, "could not draw a page");
                    Ok(Response::new(200, "image/png", vec![]))
                }
            };
        }
        ("GET", "/api/state") => state(),
        ("GET", "/api/pulse") => pulse(),
        ("GET", "/api/notebooks") => notebooks(),
        ("GET", "/api/stats") => stats(),
        ("GET", "/api/search") => search(&param(query, "q"), &param(query, "most")),
        ("GET", "/api/beside") => beside(query),
        ("GET", "/api/note") => note(&param(query, "notebook"), &param(query, "page")),
        ("GET", "/api/calls") => calls(),
        ("POST", "/api/folders/add") => edit_folders(body, true),
        ("POST", "/api/folders/remove") => edit_folders(body, false),
        ("POST", "/api/connect") => connect_app(body),
        ("POST", "/api/disconnect") => disconnect_app(body),
        ("POST", "/api/check") => check_app(body),
        ("POST", "/api/calls/clear") => clear_calls(),
        ("POST", "/api/index") => start_index(),
        ("POST", "/api/index/now") => read_now(body),
        ("POST", "/api/always-on") => set_always_on(body),
        ("POST", "/api/update") => update::install().map(|()| json!({ "ok": true })),
        ("POST", "/api/updates") => set_updates(body),
        ("POST", "/api/readings/forget") => forget_readings(),
        ("POST", "/api/opened") => opened(body),
        ("GET", "/api/page") => page(&param(query, "path")),
        ("POST", "/api/page/correct") => correct(body),
        ("POST", "/api/page/undo") => undo_correction(body),
        ("POST", "/api/reviewed") => mark_reviewed(body),
        ("GET", "/api/calendar") => calendar(),
        ("GET", "/api/practise") => practise_round(&param(query, "notebook")),
        ("GET", "/api/test") => practice_test(&param(query, "area")),
        ("POST", "/api/practise") => practised(body),
        ("POST", "/api/questions/delete") => delete_question(body),
        ("POST", "/api/name") => set_name(body),
        ("POST", "/api/plan") => set_plan(body),
        ("POST", "/api/meaning/download") => start_meaning(),
        ("POST", "/api/drive/login") => drive_login(body),
        ("GET", "/api/drive/folders") => drive_folders(&param(query, "in")),
        ("POST", "/api/drive/folder") => edit_drive_folder(body),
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
        // False for the first moment, until the note folders and apps have been looked for.
        "looked": slow.is_some(),
        "folders": cfg.folders,
        "detected": detected,
        "apps": apps,
        "snippet": connect::snippet()?,
        "reader": {
            "ready": !r.is_none(),
            "name": r.describe_in_settings(),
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
            "folders": d.folders,
            "copies": drive::mirror_root(&cfg.data_dir),
        },
        "counts": { "pages": db.page_count()?, "handwritten": handwritten, "unread": unread, "rough": db.rough_count()? },
        "index": index_state(),
        "read_now": db.kept(db::READ_NOW)?.is_some(),
        "ai_readings": db.ai_readings()?,
        "last_note": db.last_note()?,
        "problems": problems(&cfg, &db)?
            .into_iter()
            .map(|(title, text)| json!({ "title": title, "text": text }))
            .collect::<Vec<_>>(),
        "always_on": { "offered": can_stay(), "on": cfg.always_on },
        "update": update::state(&db)?,
    }))
}

fn progress_of(d: &Mutex<Download>) -> Value {
    d.lock()
        .map(|d| json!({ "running": d.0, "done": d.1, "total": d.2, "message": d.3 }))
        .unwrap_or(Value::Null)
}

/// What is due, what is shaky, and what was left alone.
fn stats() -> Result<Value> {
    let cfg = config()?;
    let db = Db::open(&cfg.db_path())?;
    let now = Utc::now();
    let courses = lessons::courses(&db, Local::now().date_naive())?;
    let mut review = review::overview(&db, &cfg.plan, &courses, now, &Local)?;
    review::say_about(&db, &mut review.items)?;
    // Scores count here also when their notebook is outside the areas studied now.
    let all = review::overview(&db, &Plan::default(), &courses, now, &Local)?;
    let topics: Vec<Value> = all
        .topics
        .iter()
        .take(50)
        .map(|t| {
            let mut topic = json!(t);
            topic["about"] = json!(review::subject_of(&db, t)?);
            Ok(topic)
        })
        .collect::<Result<_>>()?;
    let (marked, revised) = review.weak_counts();
    let weak_spots: Vec<Value> = review
        .weak_spots
        .iter()
        .take(30)
        .map(|w| {
            let mut spot = w.shown();
            spot["image"] = json!(image_url(w.spot.image_path.clone()));
            spot["formulas"] = json!(practise::shown::formulas_from(
                &w.spot.snippet,
                db.printed_in(&w.spot.notebook, w.spot.page)?
            ));
            Ok(spot)
        })
        .collect::<Result<_>>()?;
    Ok(json!({
        "pages_added": db.pages_added(now - Duration::days(30))?,
        "due": review.due(),
        "weak": { "marked": marked, "revised": revised },
        "weak_spots": weak_spots,
        "review": { "areas": review.areas, "items": review.items, "exams": review.exams },
        "confidence": all.confidence,
        "topics": topics,
        "apart": lessons::apart(&names(&db)?),
    }))
}

fn names(db: &Db) -> Result<Vec<String>> {
    Ok(db.notebooks()?.into_iter().map(|n| n.notebook).collect())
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

/// The days before the exams, as a file for a calendar app.
fn calendar() -> Result<Value> {
    let cfg = config()?;
    let db = Db::open(&cfg.db_path())?;
    let now = Utc::now();
    let courses = lessons::courses(&db, Local::now().date_naive())?;
    let mut review = review::overview(&db, &cfg.plan, &courses, now, &Local)?;
    review::say_about(&db, &mut review.items)?;
    let names = names(&db)?;
    let apart = lessons::apart(&names);
    let ics = exams::calendar(&review.exams, &review.items, &apart, now);
    Ok(json!({ "ics": ics }))
}

/// Pages to practise now.
fn practise_round(notebook: &str) -> Result<Value> {
    let db = Db::open(&config()?.db_path())?;
    cards(&db, practise::round(&db, notebook)?)
}

/// A test over one area, or over everything that is studied now.
fn practice_test(area: &str) -> Result<Value> {
    let cfg = config()?;
    let db = Db::open(&cfg.db_path())?;
    let courses = lessons::courses(&db, Local::now().date_naive())?;
    let review = review::overview(&db, &cfg.plan, &courses, Utc::now(), &Local)?;
    let area = area.to_lowercase();
    let notebooks: Vec<String> = review
        .items
        .into_iter()
        .filter(|i| area.is_empty() || i.area.to_lowercase() == area)
        .map(|i| i.notebook)
        .collect();
    cards(&db, practise::test(&db, &notebooks)?)
}

fn cards(db: &Db, mut cards: Vec<practise::Card>) -> Result<Value> {
    // The student looks at these, so their handwriting is read next. The last one asked for
    // comes first.
    for c in cards.iter().rev() {
        db.ask_for(&c.notebook, c.page)?;
    }
    for c in &mut cards {
        c.image = image_url(c.image.take());
    }
    let mut value = json!({ "cards": cards });
    // The window shows them the way they read. What is saved keeps the words as they are.
    for (c, card) in cards
        .iter()
        .zip(value["cards"].as_array_mut().into_iter().flatten())
    {
        let text = match c.question {
            None => practise::below_title(&c.text, &c.heading),
            Some(_) => &c.text,
        };
        let text = as_it_reads(&c.notebook, text, c.in_pdf);
        let line = |text: &str| {
            if c.in_pdf && c.question.is_none() {
                practise::shown::printed_line(text)
            } else {
                practise::shown::line(text)
            }
        };
        card["shown"] = json!({
            "heading": line(&c.heading),
            "subject": c.subject.as_deref().map(line),
            "text": text,
            "answer": c.question.as_ref().map(|q| practise::shown::note(&q.answer)),
        });
    }
    Ok(value)
}

fn as_it_reads(notebook: &str, text: &str, in_pdf: bool) -> String {
    if office::is_office(Path::new(notebook)) {
        practise::shown::office(text)
    } else if in_pdf {
        practise::shown::printed(text)
    } else {
        practise::shown::note(text)
    }
}

/// A typed page, the way it reads. "Cells.md" and "Cells.pdf" can both have it.
fn note(notebook: &str, page: &str) -> Result<Value> {
    let page: i64 = page.parse()?;
    let pages = Db::open(&config()?.db_path())?.read_pages(notebook, page, page)?;
    let typed = pages.iter().filter(|p| p.image_path.is_none());
    let shown: Vec<String> = typed
        .map(|p| as_it_reads(notebook, &p.text, p.in_pdf))
        .collect();
    if shown.is_empty() {
        return Err(anyhow!("That page isn't in your notes any more."));
    }
    let in_pdf = pages.iter().any(|p| p.image_path.is_none() && p.in_pdf);
    Ok(json!({ "shown": shown.join("<hr>"), "in_pdf": in_pdf }))
}

#[derive(Deserialize)]
struct Practised {
    notebook: String,
    page: i64,
    topic: String,
    answer: practise::Answer,
    #[serde(default)]
    test: bool,
}

fn practised(body: &str) -> Result<Value> {
    let p: Practised = serde_json::from_str(body)?;
    let db = Db::open(&config()?.db_path())?;
    let save = if p.test {
        practise::score
    } else {
        practise::save
    };
    save(&db, &p.notebook, p.page, &p.topic, p.answer)?;
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct QuestionArg {
    id: i64,
}

fn delete_question(body: &str) -> Result<Value> {
    let q: QuestionArg = serde_json::from_str(body)?;
    Db::open(&config()?.db_path())?.delete_question(q.id)?;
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

fn search(q: &str, most: &str) -> Result<Value> {
    // Nobody looks through more than this.
    const MOST: i64 = 300;
    let most = most.parse().unwrap_or(12).clamp(1, MOST);
    let cfg = config()?;
    let db = Db::open(&cfg.db_path())?;
    let mut hits = embed::search(&cfg.data_dir, &db, q, None, most)?;
    // Copies of a page are left out after counting, so fewer than asked for can still have more behind.
    let count = hits.len() as i64;
    let more = count >= most
        || count >= most / 2
            && embed::search(&cfg.data_dir, &db, q, None, most * 2)?.len() > hits.len();
    for h in &mut hits {
        h.image_path = image_url(h.image_path.take());
    }
    let formulas: Vec<_> = hits
        .iter()
        .map(|h| {
            let printed = db.printed_in(&h.notebook, h.page)?;
            Ok(practise::shown::formulas_from(&h.snippet, printed))
        })
        .collect::<Result<_>>()?;
    Ok(json!({ "hits": hits, "formulas": formulas, "more": more && most < MOST }))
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

/// The pages before and after one, which has a picture or is typed.
fn beside(query: &str) -> Result<Value> {
    let db = Db::open(&config()?.db_path())?;
    let (notebook, page) = match param(query, "path") {
        path if path.is_empty() => (param(query, "notebook"), param(query, "page").parse()?),
        path => match db.page_with(&path)? {
            Some(place) => place,
            None => return Ok(json!({})),
        },
    };
    let [before, after] = db
        .beside(&notebook, page)?
        .map(|found| found.map(|(page, image)| json!({ "page": page, "image": image_url(image) })));
    Ok(json!({ "notebook": notebook, "page": page, "before": before, "after": after }))
}

/// What eru read on a page, to correct it next to its picture.
fn page(path: &str) -> Result<Value> {
    Ok(json!({ "reading": Db::open(&config()?.db_path())?.reading(path)? }))
}

#[derive(Deserialize)]
struct Correction {
    path: String,
    picture: String,
    text: String,
}

fn correct(body: &str) -> Result<Value> {
    let c: Correction = serde_json::from_str(body)?;
    let (text, db) = (c.text.trim(), Db::open(&config()?.db_path())?);
    db.correct(&c.path, &c.picture, text, ingest::is_flagged(text))?;
    Ok(json!({ "reading": db.reading(&c.path)? }))
}

fn undo_correction(body: &str) -> Result<Value> {
    let arg: PathArg = serde_json::from_str(body)?;
    let db = Db::open(&config()?.db_path())?;
    db.undo_correction(&arg.path, &ingest::is_flagged)?;
    Ok(json!({ "reading": db.reading(&arg.path)? }))
}

fn edit_folders(body: &str, add: bool) -> Result<Value> {
    let arg: PathArg = serde_json::from_str(body)?;
    if add {
        let home = home();
        let as_it_is = Path::new(&arg.path);
        let path = if as_it_is.is_absolute() && as_it_is.is_dir() {
            as_it_is.to_path_buf()
        } else {
            // "Documents/School" is meant from the home folder.
            home.join(setup::folder_path(&arg.path, &home))
        };
        if arg.path.trim().is_empty() || !path.is_dir() {
            return Err(anyhow!(setup::what_is_wrong(&arg.path, &path)));
        }
        let path = full_path(&path)?;
        if setup::is_whole_computer(&path, &home) {
            return Err(anyhow!(
                "That's the whole computer. Choose the folder your notes are in."
            ));
        }
        let mut known = false;
        change_config(|cfg| {
            known = cfg.folders.contains(&path);
            if !known {
                cfg.folders.push(path);
            }
        })?;
        if known {
            return Err(anyhow!("That folder is already in the list."));
        }
        LOOK_NOW.store(true, Ordering::SeqCst);
    } else {
        let path = Path::new(&arg.path);
        let cfg = change_config(|cfg| cfg.folders.retain(|f| f != path))?;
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
    Ok(json!({
        "calls": db.agent_calls(100)?,
        "chats": db.chats()?,
    }))
}

fn clear_calls() -> Result<Value> {
    Db::open(&config()?.db_path())?.clear_agent_calls()?;
    Ok(json!({ "ok": true }))
}

/// Courses are named after folders and files, and those can be this long.
const LONGEST_NAME: usize = 255;

#[derive(Deserialize)]
struct PlanArg {
    style: Style,
    areas: Vec<Area>,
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
        let said = |a: &Area| a.exam.is_some() || a.emphasis != Emphasis::default();
        let mut aside: Vec<Area> = vec![];
        for a in cfg.plan.areas.iter().chain(&cfg.plan.aside) {
            let same = |b: &Area| b.name.to_lowercase() == a.name.to_lowercase();
            if said(a) && !areas.iter().chain(&aside).any(same) {
                aside.push(a.clone());
            }
        }
        cfg.plan = Plan {
            onboarded: true,
            settled: arg.settled || cfg.plan.settled,
            style: arg.style,
            areas,
            aside,
        };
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

fn look_for_update() -> Result<()> {
    update::look(&Db::open(&config()?.db_path())?);
    Ok(())
}

/// May eru look for newer versions?
fn set_updates(body: &str) -> Result<Value> {
    let arg: OnArg = serde_json::from_str(body)?;
    update::allow(&Db::open(&config()?.db_path())?, arg.on)?;
    std::thread::spawn(look_for_update);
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
        let mut drive_failed = None;
        let result = (|| -> Result<usize> {
            let cfg = config()?;
            if let Some(d) = &cfg.drive {
                set_index(|s| s.message = "Checking Google Drive…".into());
                // Without the internet, eru can still read the notes on this computer.
                drive_failed =
                    drive::sync(d, &cfg.data_dir, &|| watch::settings_time() == settings).err();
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
                Ok(1) => "Done: 1 page updated.".into(),
                Ok(n) => format!("Done: {n} pages updated."),
                Err(e) => format!("Stopped: {e}"),
            };
            if let Some(e) = drive_failed {
                s.message += &format!(" Google Drive could not be checked: {e}");
                s.message = s.message.trim_start().into();
            }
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
    let names: Vec<String> = d.folders.iter().map(|f| f.name.clone()).collect();
    Db::open(&cfg.db_path())?.keep(db::SIGNED_OUT, None)?;
    // The user may have changed other settings while Google's page was open.
    change_config(|cfg| cfg.drive = Some(d))?;
    use_drive_folder()?;
    Ok(json!({ "ok": true, "folders": names }))
}

/// Read what is downloaded from Google Drive like any other notes folder.
fn use_drive_folder() -> Result<()> {
    let mirror = drive::mirror_root(&config()?.data_dir);
    std::fs::create_dir_all(&mirror)?;
    change_config(|cfg| {
        if !cfg.folders.contains(&mirror) {
            cfg.folders.push(mirror);
        }
    })?;
    Ok(())
}

/// The folders to choose from, inside the one with this id or at the top.
fn drive_folders(inside: &str) -> Result<Value> {
    let cfg = config()?;
    let d = cfg.drive.clone().unwrap_or_default();
    let inside = Some(inside).filter(|id| !id.is_empty());
    match drive::folders_in(&d, &cfg.data_dir, inside) {
        Ok(folders) => Ok(json!({ "folders": folders })),
        Err(e) if drive::is_signed_out(&e) => {
            Db::open(&cfg.db_path())?.keep(db::SIGNED_OUT, Some("yes"))?;
            Err(anyhow!("Google Drive needs you to sign in again."))
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not list Google Drive folders");
            Err(anyhow!(
                "Google Drive didn't answer. Are you connected to the internet?"
            ))
        }
    }
}

#[derive(Deserialize)]
struct DriveFolderArg {
    id: String,
    #[serde(default)]
    name: String,
    add: bool,
}

/// The watcher sees the new settings, and then downloads the folder or removes its copies.
fn edit_drive_folder(body: &str) -> Result<Value> {
    let arg: DriveFolderArg = serde_json::from_str(body)?;
    if arg.add && (!drive::is_id(&arg.id) || arg.name.trim().is_empty()) {
        return Err(anyhow!("That isn't a Google Drive folder."));
    }
    change_config(|cfg| {
        let folders = &mut cfg.drive.get_or_insert_default().folders;
        folders.retain(|f| f.id != arg.id);
        if arg.add {
            folders.push(drive::DriveFolder {
                id: arg.id,
                name: arg.name,
            });
        }
    })?;
    if arg.add {
        use_drive_folder()?;
    }
    Ok(json!({ "ok": true }))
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

    #[test]
    fn says_which_google_drive_folder_is_gone() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("eru.db"))?;
        db.keep_gone_folders(&["b".into(), "removed-since".into()])?;
        let folder = |id: &str, name: &str| drive::DriveFolder {
            id: id.into(),
            name: name.into(),
        };
        let mut cfg: Config = serde_json::from_str(r#"{"folders": [], "data_dir": ""}"#)?;
        cfg.drive = Some(drive::DriveConfig {
            folders: vec![folder("g", "Goodnotes"), folder("b", "Biology\n1")],
            ..Default::default()
        });
        let titles = |list: Vec<(String, String)>| -> Vec<String> {
            list.into_iter().map(|(title, _)| title).collect()
        };
        assert_eq!(
            titles(problems(&cfg, &db)?),
            ["eru can't find \"Biology 1\" in Google Drive"]
        );
        db.keep_gone_folders(&[])?;
        assert!(problems(&cfg, &db)?.is_empty());
        Ok(())
    }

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
