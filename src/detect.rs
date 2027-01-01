//! Finding note folders automatically: Goodnotes and Notability backups in cloud-sync
//! folders, Obsidian vaults, Joplin, and OneNote.

use std::path::{Path, PathBuf};

use tracing::{info, warn};

use crate::config::Config;
use crate::ingest;

mod copy;
pub mod joplin;
pub mod onenote;
pub mod sheet;

/// Did the user add an app that keeps notes in its own files?
pub fn uses_apps(cfg: &Config) -> bool {
    [joplin::APP, onenote::APP]
        .iter()
        .any(|app| copy::is_added(cfg, app))
}

/// Bring the copies up to date of notes that are in an app's own files. Returns how many files
/// changed.
pub fn sync_apps(cfg: &Config) -> usize {
    let mut changed = 0;
    for (app, result) in [
        ("Joplin", joplin::sync(cfg)),
        ("OneNote", onenote::sync(cfg)),
    ] {
        match result {
            Ok(0) => {}
            Ok(n) => {
                info!(app, files = n, "notes updated");
                changed += n;
            }
            Err(e) => warn!(app, error = %e, "could not read the notes, will retry"),
        }
    }
    changed
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    /// What it looks like, e.g. "Goodnotes backup (Google Drive)".
    pub label: String,
}

/// Folder names that note apps use for their PDF backups.
const BACKUP_NAMES: &[(&str, &str)] = &[
    ("goodnotes", "Goodnotes backup"),
    ("notability", "Notability backup"),
];

/// What Google Drive for desktop calls the folder with someone's own files: it is in the language
/// of their computer. These are the names on Google's help page in each language.
const MY_DRIVE: &[&str] = &[
    "My Drive",
    "Meine Ablage",
    "Mon Drive",
    "Mi unidad",
    "Meu Drive",
    "Il mio Drive",
    "Mijn Drive",
    "Min enhet",
    "Mit drev",
    "Drive'ım",
    "Mój dysk",
    "Můj disk",
    "Min disk",
    "Oma Drive",
    "Drive Saya",
    "Drive của tôi",
    "ไดรฟ์ของฉัน",
    "मेरी ड्राइव",
    "ملفاتي",
    "האחסון שלי",
    "Мой диск",
    "マイドライブ",
    "내 드라이브",
    "我的云端硬盘",
    "我的雲端硬碟",
];

/// Places where cloud services keep their synced files on this computer.
pub fn cloud_roots(home: &Path) -> Vec<(PathBuf, String)> {
    let mut roots = vec![];
    let mut add = |p: PathBuf, name: &str| {
        if p.is_dir() {
            roots.push((p, name.to_string()));
        }
    };
    // macOS (newer versions of every sync app live here)
    if let Ok(entries) = std::fs::read_dir(home.join("Library/CloudStorage")) {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let service = if n.starts_with("GoogleDrive") {
                "Google Drive"
            } else if n.starts_with("OneDrive") {
                "OneDrive"
            } else if n.starts_with("Dropbox") {
                "Dropbox"
            } else {
                "cloud storage"
            };
            add(e.path(), service);
        }
    }
    add(
        home.join("Library/Mobile Documents/com~apple~CloudDocs"),
        "iCloud Drive",
    );
    // Vaults made on an iPhone or iPad. On Windows they are inside iCloudDrive.
    add(
        home.join("Library/Mobile Documents/iCloud~md~obsidian"),
        "iCloud Drive",
    );
    // Windows and older setups
    add(home.join("Google Drive"), "Google Drive");
    for name in MY_DRIVE {
        add(home.join(name), "Google Drive");
    }
    add(home.join("iCloudDrive"), "iCloud Drive");
    if let Ok(entries) = std::fs::read_dir(home) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("OneDrive") {
                add(e.path(), "OneDrive");
            }
            // Also "Dropbox (Personal)" and "Dropbox (Name of the school)".
            if name == "Dropbox" || name.starts_with("Dropbox (") {
                add(e.path(), "Dropbox");
            }
        }
    }
    // Google Drive for desktop on Windows mounts as a drive letter with "My Drive" inside.
    if cfg!(windows) {
        for letter in 'D'..='Z' {
            let drive = PathBuf::from(format!("{letter}:\\"));
            if drive.is_dir() {
                for name in MY_DRIVE {
                    add(drive.join(name), "Google Drive");
                }
            }
        }
    }
    roots
}

/// Look for notes on this computer.
pub fn find(home: &Path) -> Vec<Found> {
    let mut found = folders(home);
    if let Ok(cfg) = Config::load_or_new() {
        found.extend(joplin::find(home, &cfg.data_dir));
        found.extend(onenote::find(home, &cfg.data_dir));
    }
    found
}

/// Look for note folders under the user's home folder.
fn folders(home: &Path) -> Vec<Found> {
    let mut found: Vec<Found> = vec![];
    let mut push = |f: Found| {
        if !found
            .iter()
            .any(|g| g.path == f.path || f.path.starts_with(&g.path))
        {
            found.push(f);
        }
    };

    for (root, service) in cloud_roots(home) {
        for dir in dirs_under(&root, 3) {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if let Some((_, label)) = BACKUP_NAMES.iter().find(|(key, _)| name.contains(key)) {
                push(Found {
                    path: dir.clone(),
                    label: format!("{label} ({service})"),
                });
            }
            if dir.join(".obsidian").is_dir() {
                push(Found {
                    path: dir,
                    label: format!("Obsidian vault ({service})"),
                });
            }
        }
    }
    for base in [home.join("Documents"), home.to_path_buf()] {
        for dir in dirs_under(&base, 2) {
            if dir.join(".obsidian").is_dir() {
                push(Found {
                    path: dir,
                    label: "Obsidian vault".into(),
                });
            }
        }
    }
    for path in known_vaults(home) {
        push(Found {
            path,
            label: "Obsidian vault".into(),
        });
    }
    found
}

/// The vaults in Obsidian's own list, wherever they are.
fn known_vaults(home: &Path) -> Vec<PathBuf> {
    let settings = [
        "AppData/Roaming/obsidian",
        "Library/Application Support/obsidian",
        ".config/obsidian",
        // Linux app stores
        ".var/app/md.obsidian.Obsidian/config/obsidian",
        "snap/obsidian/current/.config/obsidian",
    ]
    .map(|s| home.join(s));
    let mut vaults: Vec<PathBuf> = vec![];
    for dir in &settings {
        let list: serde_json::Value = std::fs::read_to_string(dir.join("obsidian.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let paths = list["vaults"].as_object().into_iter().flatten();
        vaults.extend(paths.filter_map(|(_, v)| Some(v["path"].as_str()?.into())));
    }
    // Its example notes are next to its settings, and deleted vaults can still be in the list.
    vaults.retain(|v| !settings.iter().any(|s| v.starts_with(s)) && v.join(".obsidian").is_dir());
    vaults.sort();
    vaults
}

/// How many files eru looks at before it stops asking why a folder has no notes.
const FAR_ENOUGH: usize = 5000;

/// Why no notes come out of a folder that is there: a title and what to do about it. `None` if it
/// has notes, or is too big to tell quickly.
pub fn nothing_to_read(folder: &Path) -> Option<(&'static str, &'static str)> {
    let mut kind = None;
    let files = walkdir::WalkDir::new(folder)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !ingest::is_hidden(e.path(), folder));
    for (n, e) in files.enumerate() {
        if n == FAR_ENOUGH {
            return None;
        }
        // A part that can't be opened may have the notes.
        let e = e.ok()?;
        if ingest::is_supported(e.path()) && !e.file_type().is_dir() {
            return None;
        }
        let ending = e.path().extension().unwrap_or_default();
        if ending.eq_ignore_ascii_case("goodnotes") {
            kind = Some("Goodnotes");
        } else if ["note", "ntb"]
            .iter()
            .any(|n| ending.eq_ignore_ascii_case(n))
        {
            kind = kind.or(Some("Notability"));
        }
    }
    Some(match kind {
        Some("Goodnotes") => (
            "This backup isn't in PDF",
            "These are Goodnotes' own files, and eru can't open those. Choose PDF in Goodnotes' automatic backup settings.",
        ),
        Some(_) => (
            "This backup isn't in PDF",
            "These are Notability's own files, and eru can't open those. Choose PDF in Notability's Auto-Backup settings.",
        ),
        None => (
            "No notes in this folder yet",
            "eru found nothing in it that it can read, such as PDF, Word, PowerPoint or Markdown files.",
        ),
    })
}

/// Folders up to `depth` levels below `root` (root included), skipping hidden and system folders.
fn dirs_under(root: &Path, depth: usize) -> Vec<PathBuf> {
    walkdir::WalkDir::new(root)
        .max_depth(depth)
        .into_iter()
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            e.depth() == 0
                || !(n.starts_with('.') || n == "Library" || n == "AppData" || n == "node_modules")
        })
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_dir())
        .map(|e| e.into_path())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why_a_folder_has_no_notes() {
        let dir = tempfile::tempdir().unwrap();
        let title = || nothing_to_read(dir.path());
        let add = |name: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        };
        add("photo.jpg");
        add(".obsidian/readme.md");
        assert_eq!(title().unwrap().0, "No notes in this folder yet");
        add("Bio/Cells.note");
        assert!(title().unwrap().1.contains("Notability"));
        add("Bio/Cells.goodnotes");
        assert!(title().unwrap().1.contains("Goodnotes"));
        add("Bio/Week 1/Cells.pdf");
        assert_eq!(title(), None);
    }

    #[test]
    fn finds_backups_and_vaults() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        std::fs::create_dir_all(
            h.join("Library/CloudStorage/GoogleDrive-me@gmail.com/My Drive/GoodNotes/School"),
        )
        .unwrap();
        std::fs::create_dir_all(h.join("Dropbox/Apps/Notability")).unwrap();
        std::fs::create_dir_all(h.join("Documents/Brain/.obsidian")).unwrap();
        std::fs::create_dir_all(h.join("Documents/Other")).unwrap();

        let found = folders(h);
        let labels: Vec<_> = found.iter().map(|f| f.label.as_str()).collect();
        assert!(
            labels.contains(&"Goodnotes backup (Google Drive)"),
            "{labels:?}"
        );
        assert!(
            labels.contains(&"Notability backup (Dropbox)"),
            "{labels:?}"
        );
        assert!(labels.contains(&"Obsidian vault"), "{labels:?}");
        // The School subfolder is inside the Goodnotes folder, so it isn't listed separately.
        assert_eq!(found.len(), 3, "{found:?}");
    }

    #[test]
    fn finds_backups_in_every_language_and_in_a_school_dropbox() {
        for (backup, label) in [
            ("My Drive/GoodNotes", "Goodnotes backup (Google Drive)"),
            ("Meine Ablage/GoodNotes", "Goodnotes backup (Google Drive)"),
            ("Mój dysk/GoodNotes", "Goodnotes backup (Google Drive)"),
            ("Mon Drive/Notability", "Notability backup (Google Drive)"),
            ("マイドライブ/GoodNotes", "Goodnotes backup (Google Drive)"),
            ("Dropbox/Apps/Goodnotes 6", "Goodnotes backup (Dropbox)"),
            (
                "Dropbox (Personal)/Apps/Goodnotes 6",
                "Goodnotes backup (Dropbox)",
            ),
            (
                "Dropbox (My School)/Notability",
                "Notability backup (Dropbox)",
            ),
            (
                "OneDrive - My School/Notability",
                "Notability backup (OneDrive)",
            ),
        ] {
            let home = tempfile::tempdir().unwrap();
            let backup = home.path().join(backup);
            std::fs::create_dir_all(&backup).unwrap();
            let found = folders(home.path());
            assert_eq!(found.len(), 1, "{backup:?}: {found:?}");
            assert_eq!(found[0].path, backup);
            assert_eq!(found[0].label, label);
        }
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("Dropbox-old/Notability")).unwrap();
        assert_eq!(folders(home.path()), []);
    }

    /// Where the iPhone and iPad app puts them, as a Mac sees it.
    #[test]
    fn finds_vaults_in_icloud() {
        let home = tempfile::tempdir().unwrap();
        let vault = home
            .path()
            .join("Library/Mobile Documents/iCloud~md~obsidian/Documents/School");
        std::fs::create_dir_all(vault.join(".obsidian")).unwrap();
        let found = folders(home.path());
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, vault);
        assert_eq!(found[0].label, "Obsidian vault (iCloud Drive)");
    }

    #[test]
    fn finds_the_vaults_obsidian_knows() {
        let home = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let vault = elsewhere.path().join("Uni");
        std::fs::create_dir_all(vault.join(".obsidian")).unwrap();
        let near = home.path().join("Documents/Brain");
        std::fs::create_dir_all(near.join(".obsidian")).unwrap();
        for settings in [
            "AppData/Roaming/obsidian",
            "Library/Application Support/obsidian",
            ".config/obsidian",
        ] {
            let settings = home.path().join(settings);
            // Obsidian's own example notes.
            let sandbox = settings.join("Obsidian Sandbox");
            std::fs::create_dir_all(sandbox.join(".obsidian")).unwrap();
            let list = serde_json::json!({ "vaults": {
                "a1": { "path": vault, "ts": 1, "open": true },
                "b2": { "path": near, "ts": 2 },
                "c3": { "path": elsewhere.path().join("Deleted"), "ts": 3 },
                "d4": { "path": sandbox, "ts": 4 },
            } });
            std::fs::write(settings.join("obsidian.json"), list.to_string()).unwrap();
            let paths: Vec<_> = folders(home.path()).into_iter().map(|f| f.path).collect();
            assert_eq!(paths, [near.clone(), vault.clone()]);
            std::fs::write(settings.join("obsidian.json"), "{ broken").unwrap();
            assert_eq!(folders(home.path()).len(), 1);
        }
    }
}
