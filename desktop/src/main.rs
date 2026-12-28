//! eru's desktop window. It starts the `eru` program that is installed next to it, which serves
//! the page on this computer only, and shows that page in a window of its own.
//! AI apps are connected to `eru` itself, so they keep working when this window is closed.
//! When the user wants eru to keep running, closing the window leaves `eru` and an icon next to
//! the clock (`stay.rs`), and eru starts with the computer (`login.rs`).

// No console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod login;
mod stay;
mod update;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{AppHandle, Manager, RunEvent, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;

/// Started with the computer: no window until the user asks for one.
const HIDDEN: &str = "--hidden";

#[derive(Default)]
struct Eru {
    /// The running `eru` program. It stops when its standard input closes, so it never outlives
    /// this app, even if the app crashes.
    server: Mutex<Option<Child>>,
    /// The address of its page.
    page: Mutex<Option<Url>>,
    /// Why it isn't running.
    problem: Mutex<Option<String>>,
    /// Keep running without a window?
    stay: AtomicBool,
}

fn main() {
    #[cfg(windows)]
    if tauri::webview_version().is_err() {
        return explain_webview2();
    }
    let hidden = stay::POSSIBLE && std::env::args().any(|a| a == HIDDEN);
    tauri::Builder::default()
        // Opening eru again brings its window forward.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|a| a == HIDDEN) {
                show(app);
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .manage(Eru::default())
        .setup(move |app| {
            update::prepare(app.handle())?;
            if hidden {
                // Until `eru` says otherwise.
                stay::set(app.handle(), true);
                stay::window_closed(app.handle());
            } else {
                open_window(app.handle(), None)?;
            }
            let app = app.handle().clone();
            std::thread::spawn(move || keep_running(&app));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("could not open eru's window")
        .run(|app, event| match event {
            // Without a code, it is because the last window closed.
            RunEvent::ExitRequested {
                code: None, api, ..
            } if app.state::<Eru>().stay.load(Ordering::Relaxed) => {
                api.prevent_exit();
                stay::window_closed(app);
            }
            RunEvent::Exit => stop(app),
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => show(app),
            _ => {}
        });
}

/// Bring the window forward, or open it again. In its own thread, because on Windows a window
/// can't be made while another event is being handled.
fn show(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        stay::window_opens(&app);
        let page = || app.state::<Eru>().page.lock().unwrap().clone();
        let known = page();
        let Ok(window) = open_window(&app, known.clone()) else {
            return;
        };
        let _ = window.set_focus();
        // `eru` may have started while the window was being made.
        if let Some(url) = page().filter(|u| known.as_ref() != Some(u)) {
            let _ = window.navigate(url);
        }
        let problem = app.state::<Eru>().problem.lock().unwrap().clone();
        if let Some(problem) = problem {
            show_problem(&window, &problem);
        }
    });
}

/// Say something to the running `eru`, one line at a time.
fn tell(app: &AppHandle, line: &str) {
    if let Some(eru) = app.state::<Eru>().server.lock().unwrap().as_mut()
        && let Some(to) = eru.stdin.as_mut()
    {
        let _ = writeln!(to, "{line}").and_then(|()| to.flush());
    }
}

fn stop(app: &AppHandle) {
    let child = app.state::<Eru>().server.lock().unwrap().take();
    if let Some(mut child) = child {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// How long to wait before starting `eru` again when it stopped by itself. Each time it doesn't
/// last, the wait gets twice as long, so that a broken eru never keeps the computer busy.
const AGAIN: Duration = Duration::from_secs(30);
const AT_MOST: Duration = Duration::from_secs(3600);

fn next_wait(before: Duration, lasted: Duration) -> Duration {
    if lasted > Duration::from_secs(600) {
        AGAIN
    } else {
        (before * 2).clamp(AGAIN, AT_MOST)
    }
}

fn keep_running(app: &AppHandle) {
    let eru = app.state::<Eru>();
    let mut wait = Duration::ZERO;
    loop {
        let started = Instant::now();
        let result = run(app);
        stop(app);
        *eru.page.lock().unwrap() = None;
        let stay = eru.stay.load(Ordering::Relaxed);
        if let Err(problem) = result {
            *eru.problem.lock().unwrap() = Some(problem.clone());
            stay::status(app, "eru couldn't start");
            if let Some(window) = app.get_webview_window("main") {
                show_problem(&window, &problem);
            }
        }
        if !stay {
            return;
        }
        wait = next_wait(wait, started.elapsed());
        std::thread::sleep(wait);
    }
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

/// `page` is the address `eru` serves, or nothing while it is still starting.
fn open_window(app: &AppHandle, page: Option<Url>) -> tauri::Result<WebviewWindow> {
    let (links, new_windows, downloads) = (app.clone(), app.clone(), app.clone());
    // Leave room for the taskbar or Dock on small screens.
    let (width, height) = app
        .primary_monitor()?
        .map(|m| m.size().to_logical::<f64>(m.scale_factor()))
        .map_or((1280.0, 860.0), |s| fit(s.width, s.height));
    let page = page.map_or_else(WebviewUrl::default, WebviewUrl::External);
    WebviewWindowBuilder::new(app, "main", page)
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

/// Start `eru`, show its page, and follow what it says until it stops.
fn run(app: &AppHandle) -> Result<(), String> {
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
    let eru = app.state::<Eru>();
    *eru.server.lock().unwrap() = Some(child);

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
    *eru.problem.lock().unwrap() = None;
    *eru.page.lock().unwrap() = Some(url.clone());
    update::introduce(app);
    if let Some(window) = app.get_webview_window("main") {
        window.navigate(url).map_err(|e| e.to_string())?;
    }
    for line in lines {
        match line.split_once(' ') {
            Some(("always-on", on)) => stay::set(app, on == "true"),
            Some(("status", text)) => stay::status(app, text),
            Some(("update", _)) => update::install(app),
            _ => {}
        }
    }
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
        std::thread::sleep(Duration::from_millis(300));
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
    fn waits_longer_each_time_eru_does_not_last() {
        let (short, long) = (Duration::from_secs(1), Duration::from_secs(9000));
        assert_eq!(next_wait(Duration::ZERO, short), AGAIN);
        assert_eq!(next_wait(AGAIN, short), AGAIN * 2);
        assert_eq!(next_wait(AT_MOST, short), AT_MOST);
        assert_eq!(next_wait(AT_MOST, long), AGAIN);
    }

    #[test]
    fn escapes_text_for_the_page() {
        assert_eq!(js_string("a\"\n"), "\"a\\u0022\\u000a\"");
    }
}
