//! Installs the newest eru when the user asks for it on the page. `eru` finds out by itself that
//! there is one. The download has to be signed with the key that this app was built with, see
//! desktop/README.md. Without a key, and on Linux, the page links to the download instead.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

use crate::tell;

/// `release.yml` adds these settings when it has the key.
fn possible(app: &AppHandle) -> bool {
    app.config().plugins.0.contains_key("updater")
}

pub fn prepare(app: &AppHandle) -> tauri::Result<()> {
    if possible(app) {
        app.plugin(tauri_plugin_updater::Builder::new().build())?;
    }
    Ok(())
}

/// Let `eru` know whether the page can offer a button.
pub fn introduce(app: &AppHandle) {
    if possible(app) {
        tell(app, "updates yes");
    }
}

pub fn install(app: &AppHandle) {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if !possible(app) || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // On success, this app ends before `replace` returns.
        let problem = match replace(&app).await {
            Ok(()) => "there is nothing to install yet. Try again later.".to_string(),
            Err(e) => e.to_string(),
        };
        RUNNING.store(false, Ordering::SeqCst);
        tell(
            &app,
            &format!("update-failed {}", problem.replace(['\r', '\n'], " ")),
        );
    });
}

async fn replace(app: &AppHandle) -> tauri_plugin_updater::Result<()> {
    let Some(update) = app.updater()?.check().await? else {
        return Ok(());
    };
    let (mut done, mut said) = (0, 0);
    update
        .download_and_install(
            |bytes, total| {
                done += bytes as u64;
                let now = percent(done, total);
                if now > said {
                    said = now;
                    tell(app, &format!("update {now}"));
                }
            },
            || tell(app, "update 100"),
        )
        .await?;
    // On Windows the installer has ended this app by now, and opens the new one.
    app.restart()
}

/// Never 100: that means the installing has begun.
fn percent(done: u64, total: Option<u64>) -> u64 {
    total
        .filter(|t| *t > 0)
        .map_or(0, |t| (done * 100 / t).min(99))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_how_far_the_download_is() {
        assert_eq!(percent(50, Some(200)), 25);
        assert_eq!(percent(200, Some(200)), 99);
        assert_eq!(percent(50, None), 0);
        assert_eq!(percent(50, Some(0)), 0);
    }
}
