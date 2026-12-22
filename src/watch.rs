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
use crate::ingest;

/// How long to wait after the last change before indexing (sync apps write files in bursts).
const SETTLE: Duration = Duration::from_secs(3);

pub fn run(cfg: &Config) -> Result<()> {
    let db = Db::open(&cfg.db_path())?;
    let changed = ingest::index_all(cfg, &db)?;
    info!(changed, pages = db.page_count()?, "initial index done");

    let (tx, rx) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(tx)?;
    for folder in &cfg.folders {
        watcher.watch(folder, RecursiveMode::Recursive)?;
        info!(folder = %folder.display(), "watching");
    }

    let mut pending: HashSet<PathBuf> = HashSet::new();
    loop {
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
                        && let Err(e) = ingest::ingest_file(cfg, &db, &path)
                    {
                        warn!(file = %path.display(), error = %e, "skipped");
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}
