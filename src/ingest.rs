//! Turning note files into pages: Markdown and PDFs today, more adapters later.

use std::path::Path;

use anyhow::Result;
use chrono::Utc;
use tracing::{info, warn};

use crate::config::Config;
use crate::db::{Db, PageInput};
use crate::reader;

/// File types eru knows how to read.
pub fn is_supported(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("md" | "markdown" | "txt" | "pdf")
    )
}

/// Pages marked "?" or "review" are treated as weak spots.
pub fn is_flagged(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("#review")
        || lower.contains("review:")
        || lower
            .lines()
            .any(|l| l.trim_end().ends_with("??") || l.trim() == "?")
}

/// The notebook name: the file's path inside its notes folder, without extension.
fn notebook_name(cfg: &Config, path: &Path) -> String {
    let rel = cfg
        .root_for(path)
        .and_then(|root| path.strip_prefix(root).ok())
        .unwrap_or(path);
    rel.with_extension("").to_string_lossy().replace('\\', "/")
}

/// Read one file into the database. Returns how many pages changed.
pub fn ingest_file(cfg: &Config, db: &Db, path: &Path) -> Result<usize> {
    let source = path.to_string_lossy().to_string();
    if !path.exists() {
        db.remove_file(&source)?;
        return Ok(0);
    }
    if !is_supported(path) {
        return Ok(0);
    }
    let notebook = notebook_name(cfg, path);
    let pages = read_pages(path)?;
    let now = Utc::now();
    let mut changed = 0;
    for (i, text) in pages.iter().enumerate() {
        let input = PageInput {
            notebook: &notebook,
            source_path: &source,
            page: i as i64 + 1,
            text,
            image_path: None,
            flagged: is_flagged(text),
        };
        if db.upsert_page(&input, now)? {
            changed += 1;
        }
    }
    db.trim_pages(&source, pages.len() as i64)?;
    if changed > 0 {
        info!(notebook, changed, "indexed");
    }
    Ok(changed)
}

fn read_pages(path: &Path) -> Result<Vec<String>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "pdf" {
        let pages = match pdf_extract::extract_text_by_pages(path) {
            Ok(p) => p,
            Err(e) => {
                warn!(file = %path.display(), error = %e, "could not read PDF text");
                vec![]
            }
        };
        // Pages with no text layer are handwriting: hand them to the reader.
        Ok(pages
            .into_iter()
            .enumerate()
            .map(|(i, text)| {
                if text.trim().is_empty() {
                    reader::read_handwritten_page(path, i as u32 + 1).unwrap_or_default()
                } else {
                    text
                }
            })
            .collect())
    } else {
        Ok(vec![std::fs::read_to_string(path)?])
    }
}

/// Index every supported file in the configured folders.
pub fn index_all(cfg: &Config, db: &Db) -> Result<usize> {
    let mut changed = 0;
    for root in &cfg.folders {
        for entry in walkdir::WalkDir::new(root)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if entry.file_type().is_file() && is_supported(path) && !is_hidden(path, root) {
                match ingest_file(cfg, db, path) {
                    Ok(n) => changed += n,
                    Err(e) => warn!(file = %path.display(), error = %e, "skipped"),
                }
            }
        }
    }
    Ok(changed)
}

/// Skip dot-folders such as `.obsidian` and `.trash`.
pub fn is_hidden(path: &Path, root: &Path) -> bool {
    path.strip_prefix(root)
        .map(|rel| {
            rel.components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_review_marks() {
        assert!(is_flagged("Heaps\n#review this"));
        assert!(is_flagged("why does this work??"));
        assert!(!is_flagged("What is a heap? A tree."));
    }

    #[test]
    fn indexes_a_markdown_folder() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::create_dir_all(dir.path().join("cs/.obsidian"))?;
        std::fs::write(dir.path().join("cs/graphs.md"), "BFS uses a queue")?;
        std::fs::write(dir.path().join("cs/.obsidian/x.md"), "ignored")?;
        let cfg = Config {
            folders: vec![dir.path().to_path_buf()],
            data_dir: dir.path().join("data"),
            session_gap_minutes: 30,
        };
        let db = Db::open_in_memory()?;
        assert_eq!(index_all(&cfg, &db)?, 1);
        let hits = db.search("queue", 5)?;
        assert_eq!(hits[0].notebook, "cs/graphs");
        Ok(())
    }
}
