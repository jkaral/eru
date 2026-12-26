//! Starting eru when the user signs in to their computer, only for this user.
//! Not `tauri-plugin-autostart`: on Windows it leaves out the quotes around a path with spaces,
//! and it writes for every user when it has the rights to.
#![cfg(any(windows, target_os = "macos"))]

use std::path::Path;

use crate::HIDDEN;

/// Called each time eru starts, so the path stays right when the app was moved. Someone who
/// turned eru off in their computer's own list of startup apps isn't overruled.
pub fn set(on: bool) {
    // A build someone is trying out shouldn't start with their computer.
    if cfg!(debug_assertions) {
        return;
    }
    let done = std::env::current_exe().and_then(|exe| system::set(&exe, on));
    if let Err(e) = done {
        eprintln!("could not change whether eru starts with the computer: {e}");
    }
}

#[cfg(windows)]
mod system {
    use super::*;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegSetKeyValueW(
            key: isize,
            path: *const u16,
            name: *const u16,
            kind: u32,
            data: *const u16,
            bytes: u32,
        ) -> u32;
        fn RegDeleteKeyValueW(key: isize, path: *const u16, name: *const u16) -> u32;
    }

    pub fn set(exe: &Path, on: bool) -> std::io::Result<()> {
        // HKEY_CURRENT_USER is a 32-bit number that is widened with its sign.
        const CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
        const TEXT: u32 = 1;
        const NOT_FOUND: u32 = 2;
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let path = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        // `windows/hooks.nsh` removes it by this name.
        let name = wide("eru");
        let command = wide(&format!("\"{}\" {HIDDEN}", exe.display()));
        // SAFETY: every text ends in a zero and outlives the call; the size is in bytes.
        let code = unsafe {
            if on {
                RegSetKeyValueW(
                    CURRENT_USER,
                    path.as_ptr(),
                    name.as_ptr(),
                    TEXT,
                    command.as_ptr(),
                    (command.len() * 2) as u32,
                )
            } else {
                RegDeleteKeyValueW(CURRENT_USER, path.as_ptr(), name.as_ptr())
            }
        };
        match code {
            0 => Ok(()),
            NOT_FOUND if !on => Ok(()),
            code => Err(std::io::Error::from_raw_os_error(code as i32)),
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;

    pub fn set(exe: &Path, on: bool) -> std::io::Result<()> {
        let Some(home) = std::env::home_dir() else {
            return Ok(());
        };
        let dir = home.join("Library/LaunchAgents");
        let file = dir.join("io.github.jkaral.eru.plist");
        if on {
            std::fs::create_dir_all(dir)?;
            return std::fs::write(file, agent(exe));
        }
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn agent(exe: &Path) -> String {
        let exe = exe
            .to_string_lossy()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>io.github.jkaral.eru</string>
  <key>ProgramArguments</key><array><string>{exe}</string><string>{HIDDEN}</string></array>
  <key>RunAtLoad</key><true/>
</dict>
</plist>
"#
        )
    }
}
