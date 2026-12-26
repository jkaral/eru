//! The icon next to the clock, for people who want eru to keep running when its window is closed.
//! Windows and macOS only: many Linux desktops don't show such icons, and an app that can't be
//! seen can't be stopped either.

#[cfg(any(windows, target_os = "macos"))]
pub use icon::*;

#[cfg(any(windows, target_os = "macos"))]
mod icon {
    use std::sync::atomic::Ordering;

    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use tauri::{AppHandle, Manager, Wry};

    use crate::{Eru, login, show};

    pub const POSSIBLE: bool = true;
    const ID: &str = "eru";

    /// The first line of the icon's menu: how eru is doing.
    struct Status(MenuItem<Wry>);

    /// Start with the computer and stay, or don't.
    pub fn set(app: &AppHandle, on: bool) {
        app.state::<Eru>().stay.store(on, Ordering::Relaxed);
        login::set(on);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if !on {
                handle.remove_tray_by_id(ID);
                // Started with the computer, but no longer wanted.
                if handle.get_webview_window("main").is_none() {
                    handle.exit(0);
                }
            } else if handle.tray_by_id(ID).is_none()
                && let Err(e) = add(&handle)
            {
                eprintln!("no icon next to the clock: {e}");
            }
        });
    }

    fn add(app: &AppHandle) -> tauri::Result<()> {
        if app.try_state::<Status>().is_none() {
            let item = MenuItem::with_id(app, "status", "Starting…", false, None::<&str>)?;
            app.manage(Status(item));
        }
        let menu = Menu::with_items(
            app,
            &[
                &app.state::<Status>().0,
                &PredefinedMenuItem::separator(app)?,
                &MenuItem::with_id(app, "open", "Open eru", true, None::<&str>)?,
                &MenuItem::with_id(app, "quit", "Quit eru", true, None::<&str>)?,
            ],
        )?;
        let mut tray = TrayIconBuilder::with_id(ID)
            .tooltip("eru")
            .menu(&menu)
            // On Windows a click opens the app and a right click its menu; on a Mac both open
            // the menu.
            .show_menu_on_left_click(cfg!(target_os = "macos"))
            .on_menu_event(|app, event| match event.id().as_ref() {
                "open" => show(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                    && cfg!(windows)
                {
                    show(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            tray = tray.icon(icon.clone());
        }
        tray.build(app)?;
        Ok(())
    }

    pub fn status(app: &AppHandle, text: &str) {
        let (handle, text) = (app.clone(), text.to_string());
        let _ = app.run_on_main_thread(move || {
            if let Some(status) = handle.try_state::<Status>() {
                let _ = status.0.set_text(&text);
            }
            if let Some(tray) = handle.tray_by_id(ID) {
                let _ = tray.set_tooltip(Some(format!("eru: {text}")));
            }
        });
    }

    /// Without a window, eru has no place in the Dock either.
    pub fn window_closed(_app: &AppHandle) {
        #[cfg(target_os = "macos")]
        let _ = _app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }

    pub fn window_opens(_app: &AppHandle) {
        #[cfg(target_os = "macos")]
        let _ = _app.set_activation_policy(tauri::ActivationPolicy::Regular);
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub use nothing::*;

#[cfg(not(any(windows, target_os = "macos")))]
mod nothing {
    use tauri::AppHandle;

    pub const POSSIBLE: bool = false;

    pub fn set(_: &AppHandle, _: bool) {}
    pub fn status(_: &AppHandle, _: &str) {}
    pub fn window_closed(_: &AppHandle) {}
    pub fn window_opens(_: &AppHandle) {}
}
