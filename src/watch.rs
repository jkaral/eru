//! Background watcher: re-index files shortly after they change.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use anyhow::Result;
use notify::event::ModifyKind;
use notify::{EventKind, RecursiveMode, Watcher};
use tracing::{info, warn};

use crate::config::Config;
use crate::db::{self, Db};
use crate::reader::Reader;
use crate::{detect, ingest};

/// How long to wait after the last change before indexing (sync apps write files in bursts).
const SETTLE: Duration = Duration::from_secs(3);
/// How often to check Google Drive for changed notes.
const DRIVE_EVERY: Duration = Duration::from_secs(120);

/// How often to look for changed notes in Joplin and OneNote.
const APPS_EVERY: Duration = Duration::from_secs(30);

/// How often to look through the folders anyway: some drives never report changes.
const RESCAN_EVERY: Duration = Duration::from_secs(300);
/// How often to check whether the process that keeps the notes up to date has stopped.
const TAKE_OVER_EVERY: Duration = Duration::from_secs(30);

/// Keep the notes up to date for as long as this process runs. Only one eru process does this
/// at a time; the others wait and take over when it stops.
pub fn keep_up_to_date() {
    loop {
        // From before loading, so that no change is missed.
        let settings = settings_time();
        let result = Config::load_or_new().and_then(|cfg| run_if_first(&cfg, settings));
        match result {
            // The settings changed: start again with the new ones.
            Ok(true) => continue,
            Ok(false) => {}
            Err(e) => warn!(error = %e, "background indexing stopped, will retry"),
        }
        std::thread::sleep(TAKE_OVER_EVERY);
    }
}

/// When the settings file last changed.
pub fn settings_time() -> Option<SystemTime> {
    std::fs::metadata(Config::path().ok()?)
        .ok()?
        .modified()
        .ok()
}

/// Run the watcher unless another eru process already is (e.g. several AI apps each started
/// `eru serve`). Returns false if another process holds the lock.
pub fn run_if_first(cfg: &Config, settings: Option<SystemTime>) -> Result<bool> {
    std::fs::create_dir_all(&cfg.data_dir)?;
    let lock = std::fs::File::create(cfg.data_dir.join("watch.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(false);
    }
    run(cfg, settings)?;
    drop(lock);
    Ok(true)
}

/// Index, then watch for changes. Returns when the settings file changes.
fn run(cfg: &Config, settings: Option<SystemTime>) -> Result<()> {
    detect::sync_apps(cfg);
    let db = Db::open(&cfg.db_path())?;
    let mut reader = Reader::detect(&cfg.reader, &cfg.data_dir);
    info!(reader = %reader.describe(), "handwriting");
    let (tx, rx) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        // Reading a file isn't a change, and eru reads them all.
        if event.as_ref().is_ok_and(|e| e.kind.is_access()) {
            return;
        }
        ingest::folder_changed();
        let _ = tx.send(event);
    })?;
    for folder in &cfg.folders {
        match watcher.watch(folder, RecursiveMode::Recursive) {
            Ok(()) => info!(folder = %folder.display(), "watching"),
            Err(e) => warn!(folder = %folder.display(), error = %e, "can't watch this folder"),
        }
    }

    if let Some(drive) = cfg.drive.clone() {
        let (data_dir, db_path) = (cfg.data_dir.clone(), cfg.db_path());
        std::thread::spawn(move || {
            while settings_time() == settings {
                let result = crate::drive::sync(&drive, &data_dir, &|| settings_time() == settings);
                // Being offline passes by itself; a sign-in that ended needs the user.
                let signed_out = match &result {
                    // Without folders, Google wasn't asked.
                    Ok(_) => (!drive.folders.is_empty()).then_some(false),
                    Err(e) => crate::drive::is_signed_out(e).then_some(true),
                };
                if let Some(out) = signed_out
                    && let Err(e) = Db::open(&db_path)
                        .and_then(|db| db.keep(db::SIGNED_OUT, out.then_some("yes")))
                {
                    warn!(error = %e, "could not note the Google sign-in");
                }
                if let Ok(synced) = &result
                    && let Err(e) =
                        Db::open(&db_path).and_then(|db| db.keep_gone_folders(&synced.gone))
                {
                    warn!(error = %e, "could not note the Google Drive folders that are gone");
                }
                match result.map(|s| s.changed) {
                    Ok(0) => {}
                    Ok(n) => info!(files = n, "Google Drive updated"),
                    Err(e) => warn!(error = %e, "Google Drive sync failed, will retry"),
                }
                std::thread::sleep(DRIVE_EVERY);
            }
        });
    }

    if detect::uses_apps(cfg) {
        // Its files are in a folder that is watched, so changes are read like any others.
        let cfg = cfg.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(APPS_EVERY);
                // The user may have removed the app in the meantime.
                if settings_time() != settings {
                    return;
                }
                detect::sync_apps(&cfg);
            }
        });
    }

    // This can take hours. What the folders report meanwhile waits in the channel.
    let changed = ingest::index_all(cfg, &db, &reader, settings, &|_| {})?;
    info!(changed, pages = db.page_count()?, "initial index done");

    let mut pending: HashSet<PathBuf> = HashSet::new();
    let mut scanned = std::time::Instant::now();
    loop {
        if settings_time() != settings {
            return Ok(());
        }
        if scanned.elapsed() > RESCAN_EVERY {
            reader = Reader::detect(&cfg.reader, &cfg.data_dir);
            ingest::index_all(cfg, &db, &reader, settings, &|_| {})?;
            scanned = std::time::Instant::now();
        }
        match rx.recv_timeout(SETTLE) {
            Ok(Ok(event)) => {
                // Windows also reports a folder when something in it changes. The file itself is
                // reported too, so a folder only counts when it is new or has another name.
                let moved = event.kind.is_create()
                    || event.kind.is_remove()
                    || matches!(event.kind, EventKind::Modify(ModifyKind::Name(_)));
                let paths = event.paths.into_iter();
                pending.extend(paths.filter(|p| moved || !p.is_dir()));
            }
            Ok(Err(e)) => warn!(error = %e, "watch error"),
            Err(mpsc::RecvTimeoutError::Timeout) if !pending.is_empty() => {
                ingest::index_files(cfg, &db, &reader, settings, pending.drain())?;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                ingest::read_opened(cfg, &db, &reader, settings)?;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}
