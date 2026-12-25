//! Turning note files into pages: Markdown and PDFs (typed or handwritten).

use std::path::Path;
use std::sync::Mutex;

use anyhow::Result;
use chrono::Utc;
use tracing::{info, warn};

use crate::config::Config;
use crate::db::{Db, PageInput};
use crate::reader::Reader;
use crate::{embed, pdfscan, render};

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

/// One page as read from the file, before handwriting reading.
struct RawPage {
    /// All text in the file for this page (typed text plus any hidden recognition text).
    text: String,
    needs_reading: bool,
    image: Option<render::RenderedPage>,
}

/// A file read from disk, ready to be stored. Built in parallel across files.
struct Extracted {
    path: std::path::PathBuf,
    raw: Vec<RawPage>,
}

/// Size and modification time, used to skip files that haven't changed.
fn stamp(path: &Path) -> Option<(i64, i64)> {
    let m = std::fs::metadata(path).ok()?;
    let modified = m
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis() as i64;
    Some((m.len() as i64, modified))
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
    if let Some((size, modified)) = stamp(path)
        && db.file_unchanged(&source, size, modified)?
    {
        return Ok(0);
    }
    let ex = extract(cfg, path)?;
    store(cfg, db, reader, ex)
}

/// The slow, file-only part: parse text, find handwritten pages, render those pages.
fn extract(cfg: &Config, path: &Path) -> Result<Extracted> {
    if !is_pdf(path) {
        let text = std::fs::read_to_string(path)?;
        return Ok(Extracted {
            path: path.to_path_buf(),
            raw: vec![RawPage {
                text,
                needs_reading: false,
                image: None,
            }],
        });
    }
    let bytes = std::fs::read(path)?;
    let texts = pdf_extract::extract_text_from_mem_by_pages(&bytes).unwrap_or_else(|e| {
        warn!(file = %path.display(), error = %e, "no text layer");
        vec![]
    });
    let amounts = pdfscan::scan(&bytes);
    let count = texts.len().max(amounts.len());
    let to_render: Vec<usize> = (0..count)
        .filter(|&i| amounts.get(i).is_none_or(|a| a.needs_reading()))
        .collect();

    // One image folder per file, named by a hash of its path.
    let key = blake3::hash(path.to_string_lossy().as_bytes()).to_hex()[..16].to_string();
    let mut images =
        match render::render_pages(bytes, &cfg.images_dir().join(key), Some(&to_render)) {
            Ok(r) => r,
            Err(e) => {
                warn!(file = %path.display(), error = %e, "could not render pages");
                vec![]
            }
        };
    let count = count.max(images.len());
    images.resize_with(count, || None);
    let raw = images
        .into_iter()
        .enumerate()
        .map(|(i, image)| RawPage {
            text: texts
                .get(i)
                .map(|t| t.trim().to_string())
                .unwrap_or_default(),
            needs_reading: to_render.contains(&i),
            image,
        })
        .collect();
    Ok(Extracted {
        path: path.to_path_buf(),
        raw,
    })
}

/// The database part: read handwriting (cached) and store each page.
fn store(cfg: &Config, db: &Db, reader: &Reader, ex: Extracted) -> Result<usize> {
    let path = ex.path.as_path();
    let source = path.to_string_lossy().to_string();
    let notebook = notebook_name(cfg, path);
    let mut pages = Vec::with_capacity(ex.raw.len());
    let mut all_read = !reader.is_none();
    for (i, raw) in ex.raw.into_iter().enumerate() {
        let image_hash = raw
            .image
            .as_ref()
            .map(|r| blake3::hash(&r.png).to_hex().to_string())
            .unwrap_or_default();
        let read = match &raw.image {
            Some(img) if raw.needs_reading && !reader.is_none() => {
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
                                all_read = false;
                                String::new()
                            }
                        }
                    }
                }
            }
            _ => String::new(),
        };
        // A better reader may have read this same picture before, and be off right now.
        let better = match reader {
            Reader::None | Reader::Apple | Reader::Windows if raw.needs_reading => {
                db.cached_better(&image_hash)?
            }
            _ => None,
        };
        let rough = reader.is_rough() && better.is_none();
        let read = better.unwrap_or(read);
        // Prefer eru's reading; keep the file's own text when there is nothing better.
        let own = raw.text.chars().filter(|c| !c.is_whitespace()).count();
        let text = if read.trim().is_empty() || (rough && own > 20) {
            raw.text
        } else if own > 200 {
            format!("{}\n{read}", raw.text)
        } else {
            read
        };
        pages.push(Page {
            text,
            image_path: raw.image.map(|r| r.path.to_string_lossy().to_string()),
            handwritten: raw.needs_reading,
            fingerprint: image_hash,
        });
    }

    // Count the study time when the file was last changed, not when eru happened to read it.
    let now = stamp(path)
        .and_then(|(_, ms)| chrono::DateTime::from_timestamp_millis(ms))
        .unwrap_or_else(Utc::now);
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
    if let Some((size, modified)) = stamp(path) {
        let read_by = if all_read { reader.id() } else { String::new() };
        db.mark_file(&source, size, modified, &read_by)?;
    }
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

/// What this process is indexing right now: (files done, files to do).
static NOW: Mutex<Option<(usize, usize)>> = Mutex::new(None);

pub fn now() -> Option<(usize, usize)> {
    NOW.lock().ok().and_then(|n| *n)
}

fn set_now(value: Option<(usize, usize)>) {
    if let Ok(mut n) = NOW.lock() {
        *n = value;
    }
}

/// Clears `NOW` however indexing ends.
struct Working;

impl Drop for Working {
    fn drop(&mut self) {
        set_now(None);
    }
}

/// Index every supported file in the configured folders. Unchanged files are skipped,
/// and files are read in parallel.
pub fn index_all(cfg: &Config, db: &Db, reader: &Reader) -> Result<usize> {
    index_all_with(cfg, db, reader, &|_, _| {})
}

/// Like `index_all`, reporting (files done, files to do) as it goes.
pub fn index_all_with(
    cfg: &Config,
    db: &Db,
    reader: &Reader,
    progress: &dyn Fn(usize, usize),
) -> Result<usize> {
    use rayon::prelude::*;

    // One eru process at a time: several AI apps may each have started one, and reading
    // handwriting twice at once would need twice the memory. Whoever waits finds the work done.
    std::fs::create_dir_all(&cfg.data_dir)?;
    let lock = std::fs::File::create(cfg.data_dir.join("index.lock"))?;
    lock.lock()?;
    let _working = Working;

    prune(cfg, db)?;
    if !reader.is_none() {
        db.forget_unread(&reader.id())?;
    }
    let mut todo = vec![];
    for root in &cfg.folders {
        for entry in walkdir::WalkDir::new(root)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if entry.file_type().is_file() && is_supported(path) && !is_hidden(path, root) {
                let source = path.to_string_lossy();
                let unchanged = match stamp(path) {
                    Some((size, modified)) => db.file_unchanged(&source, size, modified)?,
                    None => false,
                };
                if !unchanged {
                    todo.push(path.to_path_buf());
                }
            }
        }
    }
    if !todo.is_empty() {
        info!(files = todo.len(), "files to index");
    }
    let total = todo.len();
    let mut done = 0;
    progress(0, total);
    set_now(Some((0, total)));
    let mut changed = 0;
    // Small batches keep memory low while still using every CPU core.
    for batch in todo.chunks(rayon::current_num_threads().max(2) * 2) {
        let extracted: Vec<_> = batch.par_iter().map(|p| (p, extract(cfg, p))).collect();
        for (path, ex) in extracted {
            match ex.and_then(|ex| store(cfg, db, reader, ex)) {
                Ok(n) => changed += n,
                Err(e) => warn!(file = %path.display(), error = %e, "skipped"),
            }
            done += 1;
            progress(done, total);
            set_now(Some((done, total)));
        }
    }
    if let Err(e) = embed::catch_up(cfg, db) {
        warn!(error = %e, "could not prepare search by meaning");
    }
    Ok(changed)
}

/// Forget files the user deleted, and files outside the folders they chose.
pub fn prune(cfg: &Config, db: &Db) -> Result<()> {
    // A folder on a drive that isn't connected right now looks empty or missing. Its notes stay.
    let present: Vec<&Path> = cfg
        .folders
        .iter()
        .map(|f| f.as_path())
        .filter(|f| std::fs::read_dir(f).is_ok_and(|mut entries| entries.next().is_some()))
        .collect();
    for source in db.sources()? {
        let path = Path::new(&source);
        let gone = match cfg.root_for(path) {
            None => true,
            Some(root) => present.contains(&root) && matches!(path.try_exists(), Ok(false)),
        };
        if gone {
            db.remove_file(&source)?;
        }
    }
    Ok(())
}

/// Forget files outside the folders the user chose, without looking at any (slow) drive.
pub fn forget_outside(cfg: &Config, db: &Db) -> Result<()> {
    for source in db.sources()? {
        if cfg.root_for(Path::new(&source)).is_none() {
            db.remove_file(&source)?;
        }
    }
    Ok(())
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
            name: String::new(),
            folders: vec![dir.to_path_buf()],
            data_dir: dir.join("data"),
            session_gap_minutes: 30,
            weekly_goal_minutes: 0,
            plan: Default::default(),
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
        let hits = db.search("queue", None, 5)?;
        assert_eq!(hits[0].notebook, "cs/graphs");
        Ok(())
    }

    #[test]
    fn a_rough_reader_does_not_replace_a_better_reading() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let png = b"a picture".to_vec();
        let hash = blake3::hash(&png).to_hex().to_string();
        db.store_read(&hash, "windows", "Dijkstna")?;
        db.store_read(&hash, "ollama:qwen3-vl:8b", "Dijkstra")?;
        for reader in [Reader::Windows, Reader::None] {
            let raw = vec![RawPage {
                text: "hidden text the note app wrote".into(),
                needs_reading: true,
                image: Some(render::RenderedPage {
                    png: png.clone(),
                    path: dir.path().join("1.png"),
                }),
            }];
            let path = dir.path().join("a.pdf");
            store(&cfg, &db, &reader, Extracted { path, raw })?;
            assert_eq!(db.read_pages("a", 1, 1)?[0].text, "Dijkstra");
        }
        Ok(())
    }

    #[test]
    fn forgets_deleted_notes_but_keeps_an_unplugged_drive() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (notes, usb) = (dir.path().join("notes"), dir.path().join("usb"));
        for d in [&notes, &usb] {
            std::fs::create_dir_all(d)?;
            std::fs::write(d.join("a.md"), "heaps")?;
            std::fs::write(d.join("b.md"), "queues")?;
        }
        let mut cfg = test_cfg(dir.path());
        cfg.folders = vec![notes.clone(), usb.clone()];
        let db = Db::open_in_memory()?;
        index_all(&cfg, &db, &Reader::None)?;
        assert_eq!(db.page_count()?, 4);

        std::fs::remove_file(notes.join("a.md"))?;
        std::fs::remove_dir_all(&usb)?;
        index_all(&cfg, &db, &Reader::None)?;
        assert_eq!(db.page_count()?, 3);

        cfg.folders = vec![notes];
        forget_outside(&cfg, &db)?;
        assert_eq!(db.page_count()?, 1);
        Ok(())
    }
}
