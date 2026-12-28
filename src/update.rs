//! Is there a newer eru? Once a day the window asks GitHub which release is the latest, and says
//! so when it is newer than this one. Nothing about the user goes along. The desktop app installs
//! it when the user clicks: this program can't replace itself while it runs.

use std::io::{BufRead, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::db::Db;

/// Always leads to the newest release that has all its files.
const LATEST: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
/// Another address to ask, for tests.
const ELSEWHERE: &str = "ERU_LATEST";

/// Kept when the user doesn't want eru to look.
const NOT_WANTED: &str = "no-updates";

const EVERY: Duration = Duration::from_secs(24 * 3600);
/// Without an answer, for example without internet.
const AGAIN: Duration = Duration::from_secs(3600);

#[derive(Default)]
struct State {
    /// The newer version, if there is one.
    newer: Option<String>,
    ask_at: Option<Instant>,
    /// How much the app has downloaded, in percent, while it installs.
    progress: Option<u8>,
    problem: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State {
    newer: None,
    ask_at: None,
    progress: None,
    problem: None,
});
/// Did the desktop app say that it can install updates?
static INSTALLS: AtomicBool = AtomicBool::new(false);

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The Microsoft Store updates its own version.
fn offered() -> bool {
    crate::store::command().is_none()
}

fn wanted(db: &Db) -> Result<bool> {
    Ok(offered() && db.kept(NOT_WANTED)?.is_none())
}

/// May eru look for newer versions?
pub fn allow(db: &Db, on: bool) -> Result<()> {
    db.keep(NOT_WANTED, (!on).then_some("yes"))
}

/// What the page shows.
pub fn state(db: &Db) -> Result<Value> {
    let on = wanted(db)?;
    Ok(with(|s| {
        json!({
            "offered": offered(),
            "on": on,
            "newer": s.newer.as_ref().filter(|_| on),
            "installs": INSTALLS.load(Ordering::Relaxed),
            "progress": s.progress,
            "problem": s.problem,
            "download": LATEST,
        })
    }))
}

/// Ask again if it's time. Meant for the background.
pub fn look(db: &Db) {
    if !wanted(db).unwrap_or(false) || with(|s| s.ask_at.is_some_and(|at| at > Instant::now())) {
        return;
    }
    let latest = latest(&std::env::var(ELSEWHERE).unwrap_or(LATEST.into()));
    if let Err(e) = &latest {
        tracing::info!(error = %e, "could not look for a newer eru");
    }
    with(|s| {
        s.ask_at = Some(Instant::now() + if latest.is_ok() { EVERY } else { AGAIN });
        if let Ok(version) = latest {
            s.newer = is_newer(&version, env!("CARGO_PKG_VERSION")).then_some(version);
        }
    });
}

/// GitHub answers with the address of the newest release, which ends in its version.
fn latest(address: &str) -> Result<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent("eru")
        .build()
        .into();
    let answer = agent.head(address).call()?;
    let to = answer
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .context("no release")?;
    let version = to.rsplit("/tag/v").next().unwrap_or_default();
    if numbers(version).is_none() {
        bail!("{to} is no release");
    }
    Ok(version.into())
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let n: Vec<u32> = version
        .split('.')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    n.try_into().ok()
}

fn is_newer(version: &str, than: &str) -> bool {
    numbers(version) > numbers(than)
}

/// Ask the desktop app to install the newest version. It answers in `listen`.
pub fn install() -> Result<()> {
    if !INSTALLS.load(Ordering::Relaxed) {
        bail!("This eru can't update itself. Download the new version instead.");
    }
    let running = with(|s| {
        s.problem = None;
        s.progress.replace(s.progress.unwrap_or(0)).is_some()
    });
    if !running {
        let mut out = std::io::stdout();
        writeln!(out, "update now").and_then(|()| out.flush())?;
    }
    Ok(())
}

/// The desktop app holds the other end of standard input and says here how the update goes. When
/// it goes away for any reason, even a crash, so does this process.
pub fn listen() {
    std::thread::spawn(|| {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            heard(&line);
        }
        std::process::exit(0);
    });
}

fn heard(line: &str) {
    match line.split_once(' ') {
        Some(("updates", can)) => INSTALLS.store(can == "yes", Ordering::Relaxed),
        Some(("update", percent)) => with(|s| s.progress = percent.parse().ok()),
        Some(("update-failed", why)) => with(|s| {
            s.progress = None;
            s.problem = Some(why.into());
        }),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_which_version_is_newer() {
        assert!(is_newer("0.9.0", "0.8.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.8.0", "0.8.0"));
        assert!(!is_newer("0.7.9", "0.8.0"));
        assert!(!is_newer("0.9.0-test", "0.8.0"));
        assert!(!is_newer("", "0.8.0"));
    }
}
