//! The Microsoft Store version of eru. Windows treats an app from the Store differently: its
//! programs sit in a folder whose name changes with every update, and new files it makes in
//! AppData go to a private copy. So this version uses the fixed places Windows offers instead.

use std::path::{Path, PathBuf};

/// This app's folder under `%LOCALAPPDATA%\Packages`, when eru came from the Microsoft Store.
#[cfg(windows)]
fn package() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentPackageFamilyName(length: *mut u32, name: *mut u16) -> i32;
    }
    let mut name = [0u16; 256];
    let mut length = name.len() as u32;
    // SAFETY: Windows writes at most `length` characters, and `name` has room for them.
    let error = unsafe { GetCurrentPackageFamilyName(&mut length, name.as_mut_ptr()) };
    let end = (length as usize).checked_sub(1)?;
    (error == 0).then(|| String::from_utf16_lossy(&name[..end]))
}

#[cfg(not(windows))]
fn package() -> Option<String> {
    None
}

fn local() -> Option<PathBuf> {
    Some(directories::BaseDirs::new()?.data_local_dir().into())
}

/// Keeps eru's settings and data in this folder instead of the usual places. For tests, so that
/// they never touch the notes of whoever runs them.
pub const HOME_ENV: &str = "ERU_HOME";

/// Where the Store version keeps its settings and data. Windows deletes it with the app.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(HOME_ENV).filter(|d| !d.is_empty()) {
        return Some(dir.into());
    }
    let package = package()?;
    Some(local()?.join("Packages").join(package).join("LocalState"))
}

/// The address AI apps start the Store version by. It stays the same when eru is updated.
pub fn command() -> Option<PathBuf> {
    package()?;
    Some(local()?.join(r"Microsoft\WindowsApps\eru.exe"))
}

/// Is there a program here? The Store's addresses are a special kind of link that can't be
/// opened like a file, so only its own entry in the folder is looked at.
pub fn is_program(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| !m.is_dir()) && (path.is_file() || cfg!(windows))
}
