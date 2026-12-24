//! eru's window: a small local web page (setup, study stats, search) served on this computer
//! only. Later the same page becomes the desktop app's window.

use std::collections::BTreeMap;
use std::io::Read;
use std::sync::Mutex;

use anyhow::{Result, anyhow};
use chrono::{Duration, Local, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::config::Config;
use crate::db::Db;
use crate::{connect, detect, drive, ingest, reader, setup};

const PAGE: &str = include_str!("ui.html");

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
    INDEX
        .lock()
        .ok()
        .and_then(|s| s.clone())
        .unwrap_or_default()
}

fn set_index(f: impl FnOnce(&mut IndexState)) {
    if let Ok(mut s) = INDEX.lock() {
        f(s.get_or_insert_with(Default::default));
    }
}

pub fn run(port: Option<u16>, open: bool) -> Result<()> {
    // Only this computer can reach it.
    let server = Server::http(("127.0.0.1", port.unwrap_or(0)))
        .map_err(|e| anyhow!("could not start: {e}"))?;
    let url = format!("http://{}", server.server_addr());
    println!(
        "eru is running at {url}\nKeep this window open while you use it. Press Ctrl+C to stop."
    );
    if open {
        let _ = webbrowser::open(&url);
    }
    for req in server.incoming_requests() {
        if let Err(e) = handle(req) {
            tracing::warn!(error = %e, "request failed");
        }
    }
    Ok(())
}

fn handle(mut req: Request) -> Result<()> {
    let url = req.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    let mut body = String::new();
    if *req.method() == Method::Post {
        req.as_reader().take(1 << 20).read_to_string(&mut body)?;
    }
    let result: Result<Value> = match (req.method(), path) {
        (Method::Get, "/") => {
            let html = Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap();
            return Ok(req.respond(Response::from_string(PAGE).with_header(html))?);
        }
        (Method::Get, "/api/state") => state(),
        (Method::Get, "/api/stats") => stats(param(query, "days").parse().unwrap_or(7)),
        (Method::Get, "/api/image") => {
            // Only serve page images eru made itself.
            let path = param(query, "path");
            let cfg = config()?;
            let ok = Db::open(&cfg.db_path())?.is_page_image(&path)?;
            return match (ok, std::fs::read(&path)) {
                (true, Ok(bytes)) => {
                    let png = Header::from_bytes("Content-Type", "image/png").unwrap();
                    Ok(req.respond(Response::from_data(bytes).with_header(png))?)
                }
                _ => Ok(req.respond(Response::from_string("not found").with_status_code(404))?),
            };
        }
        (Method::Get, "/api/search") => search(&param(query, "q")),
        (Method::Post, "/api/folders/add") => edit_folders(&body, true),
        (Method::Post, "/api/folders/remove") => edit_folders(&body, false),
        (Method::Post, "/api/connect") => connect_app(&body),
        (Method::Post, "/api/index") => start_index(),
        (Method::Post, "/api/drive/login") => drive_login(&body),
        (Method::Post, "/api/reader/download") => start_download(),
        _ => {
            return Ok(req.respond(Response::from_string("not found").with_status_code(404))?);
        }
    };
    let (code, value) = match result {
        Ok(v) => (200, v),
        Err(e) => (400, json!({ "error": e.to_string() })),
    };
    let header = Header::from_bytes("Content-Type", "application/json").unwrap();
    Ok(req.respond(
        Response::from_string(value.to_string())
            .with_status_code(code)
            .with_header(header),
    )?)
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
    Config::load().or_else(|_| Config::new(vec![]))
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
    let apps: Vec<Value> = [("claude-desktop", "Claude Desktop"), ("cursor", "Cursor"), ("claude-code", "Claude Code")]
        .iter()
        .map(|(id, name)| {
            json!({ "id": id, "name": name, "installed": connect::is_installed(id), "connected": connect::is_connected(id) })
        })
        .collect();
    let r = reader::Reader::detect(&cfg.reader, &cfg.data_dir);
    let d = cfg.drive.clone().unwrap_or_default();
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "folders": cfg.folders,
        "detected": detected,
        "apps": apps,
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

fn stats(days: i64) -> Result<Value> {
    let days = days.clamp(1, 3650);
    let cfg = config()?;
    let db = Db::open(&cfg.db_path())?;
    let now = Utc::now();
    let sessions = db.sessions(now - Duration::days(days), cfg.session_gap_minutes)?;

    // Bars: one per day for short ranges, one per week for longer ones.
    let step = if days <= 14 { 1 } else { 7 };
    let buckets = ((days + step - 1) / step) as usize;
    let today = Local::now().date_naive();
    let mut bars = vec![0i64; buckets];
    let mut by_notebook: BTreeMap<String, i64> = BTreeMap::new();
    // Study heat: weekday (Mon = 0) by hour of day.
    let mut heat = vec![vec![0i64; 24]; 7];
    for s in &sessions {
        *by_notebook.entry(s.notebook.clone()).or_default() += s.minutes;
        let local = s.started.with_timezone(&Local);
        let ago = (today - local.date_naive()).num_days();
        if (0..days).contains(&ago) {
            bars[buckets - 1 - (ago / step) as usize] += s.minutes;
        }
        use chrono::{Datelike, Timelike};
        heat[local.weekday().num_days_from_monday() as usize][local.hour() as usize] += s.minutes;
    }
    let bars: Vec<Value> = (0..buckets)
        .map(|i| {
            let end = today - Duration::days(((buckets - 1 - i) as i64) * step);
            let label = if step == 1 {
                end.format("%a").to_string()
            } else {
                end.format("%b %-d").to_string()
            };
            json!({ "label": label, "minutes": bars[i] })
        })
        .collect();
    let mut top: Vec<(String, i64)> = by_notebook.into_iter().collect();
    top.sort_by_key(|(_, m)| -m);
    let card = match top.first() {
        Some((nb, minutes)) => {
            let (pages, revisions, image) = db.notebook_card(nb)?;
            json!({ "notebook": nb, "minutes": minutes, "pages": pages, "revisions": revisions,
                    "image": image.map(|p| format!("/api/image?path={}", encode(&p))) })
        }
        None => Value::Null,
    };
    Ok(json!({
        "days": days,
        "minutes": sessions.iter().map(|s| s.minutes).sum::<i64>(),
        "sessions": sessions.len(),
        "notebooks": top.len(),
        "top_card": card,
        "top_notebooks": top.iter().take(6).map(|(n, m)| json!({ "notebook": n, "minutes": m })).collect::<Vec<_>>(),
        "bars": bars,
        "heat": heat,
        "weak_spots": db.weak_spots(3, 6)?,
        "neglected": db.neglected(14, now)?.into_iter().take(6).collect::<Vec<_>>(),
    }))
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
    Ok(json!({ "hits": db.search(q, 12)? }))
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
        let path = path
            .canonicalize()
            .map_err(|_| anyhow!("That folder doesn't exist on this computer."))?;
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
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct AppArg {
    app: String,
}

fn connect_app(body: &str) -> Result<Value> {
    let arg: AppArg = serde_json::from_str(body)?;
    connect::run(&arg.app)?;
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
                    s.message = if total == 0 {
                        "Everything is up to date.".into()
                    } else {
                        format!("Reading notebooks… {done} of {total}")
                    };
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
                Ok(()) => "Downloaded. Click “Read my notes now” to read your handwriting.".into(),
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
