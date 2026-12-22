//! Finding note folders automatically: Goodnotes and Notability backups in cloud-sync
//! folders, and Obsidian vaults.

use std::path::{Path, PathBuf};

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
    // Windows and older setups
    add(home.join("Google Drive"), "Google Drive");
    add(home.join("My Drive"), "Google Drive");
    add(home.join("Dropbox"), "Dropbox");
    add(home.join("iCloudDrive"), "iCloud Drive");
    if let Ok(entries) = std::fs::read_dir(home) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with("OneDrive") {
                add(e.path(), "OneDrive");
            }
        }
    }
    // Google Drive for desktop on Windows mounts as a drive letter with "My Drive" inside.
    if cfg!(windows) {
        for letter in 'D'..='Z' {
            add(
                PathBuf::from(format!("{letter}:\\My Drive")),
                "Google Drive",
            );
        }
    }
    roots
}

/// Look for note folders under the user's home folder.
pub fn find(home: &Path) -> Vec<Found> {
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
    found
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

        let found = find(h);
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
}
