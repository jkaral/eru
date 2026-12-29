//! Copies of notes that an app keeps in its own way, as files eru can read. They are in a folder
//! inside eru's own data, and always say what the app says now.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use tracing::warn;

use super::Found;
use crate::config::{Config, full_path};
use crate::drive::{free_name, safe_name};

/// Titles can be whole sentences, but Windows stops at 260 letters for the full path.
const LONGEST_NAME: usize = 80;

pub struct Note {
    pub folder: PathBuf,
    pub title: String,
    pub extension: &'static str,
    pub content: Vec<u8>,
    /// When the user last changed it.
    pub changed: SystemTime,
}

/// A file that belongs to a note, such as the slides of a lecture.
pub struct Attachment {
    pub folder: PathBuf,
    pub title: String,
    pub extension: &'static str,
    pub source: PathBuf,
    pub changed: SystemTime,
}

/// For a file in a note that eru can read: its name, its extension and how its content starts.
pub fn attached(name: &str) -> Option<(&str, &'static str, &'static [u8])> {
    let (stem, end) = name.rsplit_once('.')?;
    let (extension, start): (_, &[u8]) = match end.to_ascii_lowercase().as_str() {
        "pdf" => ("pdf", b"%PDF"),
        "docx" => ("docx", b"PK"),
        "pptx" => ("pptx", b"PK"),
        _ => return None,
    };
    Some((stem, extension, start))
}

/// Where the copies of an app's notes are.
pub fn root(data_dir: &Path, app: &str) -> PathBuf {
    data_dir.join(app)
}

/// Offer an app's notes in the list of folders.
pub fn offer(data_dir: &Path, app: &str, label: &str) -> Option<Found> {
    // Only a folder that exists can be added.
    let root = root(data_dir, app);
    std::fs::create_dir_all(&root).ok()?;
    Some(Found {
        path: full_path(&root).ok()?,
        label: label.into(),
    })
}

/// Did the user add this app's notes?
pub fn is_added(cfg: &Config, app: &str) -> bool {
    full_path(&root(&cfg.data_dir, app)).is_ok_and(|root| cfg.folders.contains(&root))
}

pub struct Copy {
    root: PathBuf,
    taken: HashSet<String>,
    keep: HashSet<String>,
    folders: Vec<PathBuf>,
    changed: usize,
}

impl Copy {
    pub fn new(root: &Path) -> Self {
        Copy {
            root: root.to_path_buf(),
            taken: HashSet::new(),
            keep: HashSet::new(),
            folders: vec![],
            changed: 0,
        }
    }

    /// Write a note, unless its file already says the same.
    pub fn put(&mut self, n: &Note) {
        let path = self.place(&n.folder, &n.title, n.extension);
        if !std::fs::read(&path).is_ok_and(|old| old == n.content) {
            self.write(&path, n.changed, |new| std::fs::write(new, &n.content));
        }
    }

    /// Copy a file that belongs to a note, unless that was done already. Slides can be large, so
    /// its size and date say whether it changed.
    pub fn put_file(&mut self, f: &Attachment) {
        let path = self.place(&f.folder, &f.title, f.extension);
        let same = std::fs::metadata(&path).is_ok_and(|copy| {
            let date = copy.modified().is_ok_and(|date| {
                // Some drives round dates to 2 seconds.
                let apart = date.duration_since(f.changed);
                apart.unwrap_or_else(|e| e.duration()).as_secs() <= 2
            });
            date && std::fs::metadata(&f.source).is_ok_and(|m| m.len() == copy.len())
        });
        if !same {
            self.write(&path, f.changed, |new| {
                // Not `fs::copy`, which also takes over that a file is read-only.
                std::io::copy(
                    &mut std::fs::File::open(&f.source)?,
                    &mut std::fs::File::create(new)?,
                )?;
                Ok(())
            });
        }
    }

    /// The file for a note. No other note gets the same one.
    fn place(&mut self, folder: &Path, title: &str, ext: &str) -> PathBuf {
        let name = file_name(title).to_string_lossy().to_string();
        let rel = free_name(&mut self.taken, |i| match i {
            1 => folder.join(format!("{name}.{ext}")),
            i => folder.join(format!("{name} ({i}).{ext}")),
        });
        // Windows and Mac don't tell capitals apart.
        self.keep.insert(rel.to_string_lossy().to_lowercase());
        self.root.join(&rel)
    }

    fn write(
        &mut self,
        path: &Path,
        changed: SystemTime,
        fill: impl Fn(&Path) -> std::io::Result<()>,
    ) {
        match write(path, changed, fill) {
            Ok(()) => self.changed += 1,
            Err(e) => warn!(note = %path.display(), error = %e, "could not copy a note"),
        }
    }

    /// What is in this folder could not be read this time. Leave its files as they are.
    pub fn leave(&mut self, folder: PathBuf) {
        self.folders.push(folder);
    }

    /// Remove what isn't there any more. Returns how many files changed.
    pub fn finish(mut self) -> usize {
        // The deepest first, so that folders are empty when it's their turn.
        for entry in walkdir::WalkDir::new(&self.root)
            .min_depth(1)
            .contents_first(true)
        {
            let Ok(entry) = entry else { continue };
            let rel = entry
                .path()
                .strip_prefix(&self.root)
                .unwrap_or(entry.path());
            if entry.file_type().is_dir() {
                // Only works for empty ones.
                let _ = std::fs::remove_dir(entry.path());
            } else if !self.keep.contains(&rel.to_string_lossy().to_lowercase())
                && !self.folders.iter().any(|f| rel.starts_with(f))
                && std::fs::remove_file(entry.path()).is_ok()
            {
                self.changed += 1;
            }
        }
        self.changed
    }
}

pub fn file_name(title: &str) -> PathBuf {
    let short: String = title.trim().chars().take(LONGEST_NAME).collect();
    let name = safe_name(&short);
    // Files that start with a dot are hidden, and eru leaves those alone.
    match name.strip_prefix('.') {
        Some(rest) => format!("_{rest}").into(),
        None => name.into(),
    }
}

/// The file gets the date of the note, because that is when the user studied.
fn write(
    path: &Path,
    changed: SystemTime,
    fill: impl Fn(&Path) -> std::io::Result<()>,
) -> Result<()> {
    std::fs::create_dir_all(path.parent().context("no folder")?)?;
    // Under another name first, so that eru never reads half a note.
    let new = path.with_extension("new");
    fill(&new)?;
    std::fs::File::options()
        .write(true)
        .open(&new)?
        .set_modified(changed)?;
    Ok(std::fs::rename(&new, path)?)
}
