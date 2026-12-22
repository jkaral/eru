//! Turning note files into pages: Markdown and PDFs (typed or handwritten).

use std::path::Path;

use anyhow::Result;
use chrono::Utc;
use tracing::{info, warn};

use crate::config::Config;
use crate::db::{Db, PageInput};
use crate::reader::Reader;
use crate::render;

/// A PDF page with less text than this is treated as handwritten.
const HANDWRITTEN_BELOW_CHARS: usize = 30;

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

/// Pages marked "??", "#review" or "review:" are treated as weak spots.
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

struct Page {
    text: String,
    image_path: Option<String>,
    handwritten: bool,
    fingerprint: String,
}

/// Read one file into the database. Returns how many pages changed.
pub fn ingest_file(cfg: &Config, db: &Db, reader: &Reader, path: &Path) -> Result<usize> {
    let source = path.to_string_lossy().to_string();
    if !path.exists() {
        db.remove_file(&source)?;
        return Ok(0);
    }
    if !is_supported(path) {
        return Ok(0);
    }
    let notebook = notebook_name(cfg, path);
    let pages = if is_pdf(path) {
        read_pdf(cfg, db, reader, path, &notebook)?
    } else {
        let text = std::fs::read_to_string(path)?;
        vec![Page {
            text,
            image_path: None,
            handwritten: false,
            fingerprint: String::new(),
        }]
    };

    let now = Utc::now();
    let mut changed = 0;
    for (i, p) in pages.iter().enumerate() {
        let input = PageInput {
            notebook: &notebook,
            source_path: &source,
            page: i as i64 + 1,
            text: &p.text,
            image_path: p.image_path.as_deref(),
            flagged: is_flagged(&p.text),
            handwritten: p.handwritten,
            fingerprint: &p.fingerprint,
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

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

fn read_pdf(
    cfg: &Config,
    db: &Db,
    reader: &Reader,
    path: &Path,
    notebook: &str,
) -> Result<Vec<Page>> {
    let bytes = std::fs::read(path)?;
    let texts = pdf_extract::extract_text_from_mem_by_pages(&bytes).unwrap_or_else(|e| {
        warn!(file = %path.display(), error = %e, "no text layer");
        vec![]
    });

    // One image folder per file, named by a hash of its path.
    let key = blake3::hash(path.to_string_lossy().as_bytes()).to_hex()[..16].to_string();
    let rendered = match render::render_pdf(bytes, &cfg.images_dir().join(key)) {
        Ok(r) => r,
        Err(e) => {
            warn!(file = %path.display(), error = %e, "could not render pages");
            vec![]
        }
    };

    let count = texts.len().max(rendered.len());
    let mut pages = Vec::with_capacity(count);
    for i in 0..count {
        let layer = texts
            .get(i)
            .map(|t| t.trim().to_string())
            .unwrap_or_default();
        let image = rendered.get(i);
        let image_hash = image
            .map(|r| blake3::hash(&r.png).to_hex().to_string())
            .unwrap_or_default();
        let handwritten =
            layer.chars().filter(|c| !c.is_whitespace()).count() < HANDWRITTEN_BELOW_CHARS;

        let read = match image {
            Some(img) if handwritten && !reader.is_none() => {
                match db.cached_read(&image_hash, &reader.id())? {
                    Some(t) => t,
                    None => {
                        info!(notebook, page = i + 1, "reading handwriting");
                        match reader.read(&img.png) {
                            Ok(t) => {
                                db.store_read(&image_hash, &reader.id(), &t)?;
                                t
                            }
                            Err(e) => {
                                warn!(notebook, page = i + 1, error = %e, "could not read page");
                                String::new()
                            }
                        }
                    }
                }
            }
            _ => String::new(),
        };
        let text = match (layer.is_empty(), read.is_empty()) {
            (_, true) => layer,
            (true, false) => read,
            (false, false) => format!("{layer}\n{read}"),
        };
        pages.push(Page {
            text,
            image_path: image.map(|r| r.path.to_string_lossy().to_string()),
            handwritten,
            fingerprint: image_hash,
        });
    }
    Ok(pages)
}

/// Index every supported file in the configured folders.
pub fn index_all(cfg: &Config, db: &Db, reader: &Reader) -> Result<usize> {
    let mut changed = 0;
    for root in &cfg.folders {
        for entry in walkdir::WalkDir::new(root)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if entry.file_type().is_file() && is_supported(path) && !is_hidden(path, root) {
                match ingest_file(cfg, db, reader, path) {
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

    fn test_cfg(dir: &Path) -> Config {
        Config {
            folders: vec![dir.to_path_buf()],
            data_dir: dir.join("data"),
            session_gap_minutes: 30,
            reader: Default::default(),
            drive: None,
        }
    }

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
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        assert_eq!(index_all(&cfg, &db, &Reader::None)?, 1);
        let hits = db.search("queue", 5)?;
        assert_eq!(hits[0].notebook, "cs/graphs");
        Ok(())
    }
}
