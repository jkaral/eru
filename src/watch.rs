//! Background watcher: re-index files shortly after they change.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::Result;
use notify::{RecursiveMode, Watcher};
use tracing::{info, warn};

use crate::config::Config;
use crate::db::Db;
use crate::reader::Reader;
use crate::{embed, ingest};

/// How long to wait after the last change before indexing (sync apps write files in bursts).
const SETTLE: Duration = Duration::from_secs(3);
/// How often to check Google Drive for changed notes.
const DRIVE_EVERY: Duration = Duration::from_secs(120);

/// How often to look through the folders anyway: some drives never report changes.
const RESCAN_EVERY: Duration = Duration::from_secs(300);
/// How often to check whether the process that keeps the notes up to date has stopped.
const TAKE_OVER_EVERY: Duration = Duration::from_secs(30);

/// Keep the notes up to date for as long as this process runs. Only one eru process does this
/// at a time; the others wait and take over when it stops.
pub fn keep_up_to_date() {
    loop {
        let result = Config::load_or_new().and_then(|cfg| run_if_first(&cfg));
        match result {
            // The settings changed: start again with the new ones.
            Ok(true) => continue,
            Ok(false) => {}
            Err(e) => warn!(error = %e, "background indexing stopped, will retry"),
        }
        std::thread::sleep(TAKE_OVER_EVERY);
    }
}

fn settings_time() -> Option<std::time::SystemTime> {
    std::fs::metadata(Config::path().ok()?)
        .ok()?
        .modified()
        .ok()
}

/// Run the watcher unless another eru process already is (e.g. several AI apps each started
/// `eru serve`). Returns false if another process holds the lock.
pub fn run_if_first(cfg: &Config) -> Result<bool> {
    std::fs::create_dir_all(&cfg.data_dir)?;
    let lock = std::fs::File::create(cfg.data_dir.join("watch.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(false);
    }
    run(cfg)?;
    drop(lock);
    Ok(true)
}

/// Index, then watch for changes. Returns when the settings file changes.
pub fn run(cfg: &Config) -> Result<()> {
    let settings = settings_time();
    let db = Db::open(&cfg.db_path())?;
    let reader = Reader::detect(&cfg.reader, &cfg.data_dir);
    info!(reader = %reader.describe(), "handwriting");
    let changed = ingest::index_all(cfg, &db, &reader)?;
    info!(changed, pages = db.page_count()?, "initial index done");

    let (tx, rx) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(tx)?;
    for folder in &cfg.folders {
        match watcher.watch(folder, RecursiveMode::Recursive) {
            Ok(()) => info!(folder = %folder.display(), "watching"),
            Err(e) => warn!(folder = %folder.display(), error = %e, "can't watch this folder"),
        }
    }

    if let Some(drive) = cfg.drive.clone().filter(|d| !d.folders.is_empty()) {
        let data_dir = cfg.data_dir.clone();
        std::thread::spawn(move || {
            while settings_time() == settings {
                match crate::drive::sync(&drive, &data_dir) {
                    Ok(0) => {}
                    Ok(n) => info!(files = n, "Google Drive updated"),
                    Err(e) => warn!(error = %e, "Google Drive sync failed, will retry"),
                }
                std::thread::sleep(DRIVE_EVERY);
            }
        });
    }

    let mut pending: HashSet<PathBuf> = HashSet::new();
    let mut scanned = std::time::Instant::now();
    loop {
        if settings_time() != settings {
            return Ok(());
        }
        if scanned.elapsed() > RESCAN_EVERY {
            ingest::index_all(cfg, &db, &Reader::detect(&cfg.reader, &cfg.data_dir))?;
            scanned = std::time::Instant::now();
        }
        match rx.recv_timeout(SETTLE) {
            Ok(Ok(event)) => pending.extend(event.paths),
            Ok(Err(e)) => warn!(error = %e, "watch error"),
            Err(mpsc::RecvTimeoutError::Timeout) if !pending.is_empty() => {
                for path in pending.drain() {
                    let hidden = cfg
                        .root_for(&path)
                        .is_some_and(|r| ingest::is_hidden(&path, r));
                    if !hidden
                        && ingest::is_supported(&path)
                        && let Err(e) = ingest::ingest_file(cfg, &db, &reader, &path)
                    {
                        warn!(file = %path.display(), error = %e, "skipped");
                    }
                }
                if let Err(e) = embed::catch_up(cfg, &db) {
                    warn!(error = %e, "could not prepare search by meaning");
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}
