//! eru's desktop window. It starts the `eru` program that is installed next to it, which serves
//! the page on this computer only, and shows that page in a window of its own.
//! AI apps are connected to `eru` itself, so they keep working when this window is closed.

// No console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{AppHandle, Manager, RunEvent, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;

/// The running `eru` program. It stops when its standard input closes, so it never outlives
/// this window, even if the window crashes.
struct Server(Mutex<Option<Child>>);

fn main() {
    #[cfg(windows)]
    if tauri::webview_version().is_err() {
        return explain_webview2();
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            // Opening eru again brings the open window forward.
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .manage(Server(Mutex::new(None)))
        .setup(|app| {
            let window = open_window(app.handle())?;
            let app = app.handle().clone();
            std::thread::spawn(move || {
                if let Err(problem) = start(&app, &window) {
                    show_problem(&window, &problem);
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("could not open eru's window")
        .run(|app, event| {
            if let RunEvent::Exit = event
                && let Some(mut child) = app.state::<Server>().0.lock().unwrap().take()
            {
                let _ = child.kill();
                let _ = child.wait();
            }
        });
}

/// The normal installer adds WebView2 where it's missing. The Microsoft Store version can't, and
/// a few Windows 10 computers don't have it.
#[cfg(windows)]
fn explain_webview2() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(window: isize, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let text = wide(
        "eru needs Microsoft Edge WebView2, a free part of Windows that is missing on this \
         computer.\n\nClick OK to download it from Microsoft. Install it, then open eru again.",
    );
    const OK_CANCEL: u32 = 1;
    const OK: i32 = 1;
    // SAFETY: both texts end in a zero and live until the box is closed.
    if unsafe { MessageBoxW(0, text.as_ptr(), wide("eru").as_ptr(), OK_CANCEL) } == OK {
        let _ = tauri_plugin_opener::open_url(
            "https://go.microsoft.com/fwlink/p/?LinkId=2124703",
            None::<&str>,
        );
    }
}

/// eru's own pages: the opening screen, and the page `eru` serves on this computer.
fn is_ours(url: &Url) -> bool {
    match url.scheme() {
        "tauri" | "about" | "blob" | "data" => true,
        "http" | "https" => matches!(url.host_str(), Some("127.0.0.1" | "tauri.localhost")),
        _ => false,
    }
}

/// The window's size on a screen of this size.
fn fit(width: f64, height: f64) -> (f64, f64) {
    (
        (width - 40.0).clamp(420.0, 1280.0),
        (height - 140.0).clamp(480.0, 860.0),
    )
}

fn open_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let (links, new_windows, downloads) = (app.clone(), app.clone(), app.clone());
    // Leave room for the taskbar or Dock on small screens.
    let (width, height) = app
        .primary_monitor()?
        .map(|m| m.size().to_logical::<f64>(m.scale_factor()))
        .map_or((1280.0, 860.0), |s| fit(s.width, s.height));
    WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("eru")
        .inner_size(width, height)
        .min_inner_size(420.0, 480.0)
        .center()
        // Links to websites open in the browser, not in eru's window.
        .on_navigation(move |url| {
            let ours = is_ours(url);
            if !ours {
                let _ = links.opener().open_url(url.as_str(), None::<&str>);
            }
            ours
        })
        .on_new_window(move |url, _| {
            let _ = new_windows.opener().open_url(url.as_str(), None::<&str>);
            NewWindowResponse::Deny
        })
        // Saved files (such as the study report) go to Downloads, and the folder opens to show them.
        .on_download(move |_, event| {
            match event {
                DownloadEvent::Requested { destination, .. } => {
                    if let (Ok(dir), Some(name)) =
                        (downloads.path().download_dir(), destination.file_name())
                    {
                        *destination = free_name(&dir, Path::new(name));
                    }
                }
                DownloadEvent::Finished {
                    path: Some(path),
                    success: true,
                    ..
                } => {
                    let _ = downloads.opener().reveal_item_in_dir(path);
                }
                _ => {}
            }
            true
        })
        .build()
}

/// `name` in `dir`, or `name (1)`, `name (2)`... if there already is one.
fn free_name(dir: &Path, name: &Path) -> PathBuf {
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let ext = name
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut path = dir.join(name);
    let mut n = 0;
    while path.exists() {
        n += 1;
        path = dir.join(format!("{stem} ({n}){ext}"));
    }
    path
}

fn start(app: &AppHandle, window: &WebviewWindow) -> Result<(), String> {
    let here = std::env::current_exe().map_err(|e| e.to_string())?;
    if in_temporary_place(&here) {
        return Err(
            "Drag eru into your Applications folder first, then open it from there.\n\
             Your AI apps need eru to stay in one place."
                .into(),
        );
    }
    let eru = here.with_file_name(if cfg!(windows) { "eru.exe" } else { "eru" });
    let mut command = Command::new(&eru);
    command
        .args(["ui", "--app"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("{} could not start: {e}", eru.display()))?;
    let stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    *app.state::<Server>().0.lock().unwrap() = Some(child);

    // Keep reading both, or `eru` would stall once a pipe is full.
    let errors = std::thread::spawn(move || {
        let (mut last, mut buf) = (vec![], [0; 4096]);
        while let Ok(n @ 1..) = stderr.read(&mut buf) {
            last.extend_from_slice(&buf[..n]);
            let extra = last.len().saturating_sub(4096);
            last.drain(..extra);
        }
        String::from_utf8_lossy(&last).trim().to_string()
    });
    let mut lines = BufReader::new(stdout).lines().map_while(Result::ok);
    let url = lines
        .by_ref()
        .find_map(|line| line.split_whitespace().find_map(|w| w.parse::<Url>().ok()));
    let Some(url) = url else {
        return Err(errors.join().unwrap_or_default());
    };
    window.navigate(url).map_err(|e| e.to_string())?;
    lines.for_each(drop);
    Ok(())
}

/// macOS runs an app from a hidden, changing place when it is opened from the disk image or from
/// Downloads. AI apps would be given a path that stops working.
fn in_temporary_place(exe: &Path) -> bool {
    cfg!(target_os = "macos")
        && (exe.starts_with("/Volumes") || exe.to_string_lossy().contains("/AppTranslocation/"))
}

fn show_problem(window: &WebviewWindow, problem: &str) {
    let text = if problem.is_empty() {
        "Please restart your computer and try again."
    } else {
        problem
    };
    let js = format!(
        "document.getElementById('title').textContent = 'eru couldn\\'t open';\
         document.getElementById('text').textContent = {};",
        js_string(text)
    );
    // The opening screen may still be loading.
    for _ in 0..10 {
        let _ = window.eval(&js);
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

fn js_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' | '<' | '\u{2028}' | '\u{2029}' => out += &format!("\\u{:04x}", c as u32),
            c if c.is_control() => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_eru_opens_inside_the_window() {
        let ours = |s: &str| is_ours(&s.parse().unwrap());
        assert!(ours("http://127.0.0.1:4000/"));
        assert!(ours("tauri://localhost"));
        assert!(!ours("https://claude.ai/download"));
        assert!(!ours("http://127.0.0.1.example.com/"));
        assert!(!ours("file:///etc/passwd"));
    }

    #[test]
    fn fits_small_screens() {
        assert_eq!(fit(1920.0, 1080.0), (1280.0, 860.0));
        assert_eq!(fit(1366.0, 768.0), (1280.0, 628.0));
        assert_eq!(fit(1024.0, 768.0), (984.0, 628.0));
    }

    #[test]
    fn escapes_text_for_the_page() {
        assert_eq!(js_string("a\"\n"), "\"a\\u0022\\u000a\"");
    }
}
