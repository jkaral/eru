//! Turning note files into pages: Markdown, Word, PowerPoint and PDFs (typed or handwritten).

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use chrono::Utc;
use tracing::{info, warn};

use crate::config::Config;
use crate::db::{Db, PageInput};
use crate::detect::sheet::{self, Sheet};
use crate::pdfscan::added::COMMENT;
use crate::practise::parts;
use crate::reader::Reader;
use crate::typed::pictures;
use crate::watch::settings_time;
use crate::{
    canvas, db, embed, idle, lessons, office, pdfscan, pdftext, render, review, second, typed,
};
use names::Names;

mod doubts;
mod names;

/// File types eru knows how to read.
pub fn is_supported(path: &Path) -> bool {
    if office::is_office(path) {
        // While a file is open in Office, "~$" and its name is a small file next to it.
        return !path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("~$"));
    }
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("md" | "markdown" | "txt" | "pdf" | "canvas")
    )
}

/// `??` at the end of a line, once bold, highlight, brackets and a trailing tag are off.
/// `a ?? b` stays unmarked: the marks are in the middle.
fn unsure(line: &str) -> bool {
    let mut s = line.trim().to_string();
    loop {
        let n = s.len();
        s = s.trim_end().to_string();
        for end in [
            "</mark>",
            "</strong>",
            "</span>",
            "</em>",
            "</b>",
            "</i>",
            "</u>",
            "<br>",
            "~~",
        ] {
            if let Some(rest) = s.strip_suffix(end) {
                s = rest.to_string();
            }
        }
        while s.ends_with(|c: char| "*_=)]>）.!,:;…\"“”'’".contains(c)) {
            s.pop();
        }
        if let Some(hat) = s.rfind('^') {
            let name = &s[hat + 1..];
            let block =
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            let spaced = hat > 0 && s[..hat].ends_with(char::is_whitespace);
            if block && spaced {
                s.truncate(hat);
            }
        }
        if let Some(hash) = s.rfind('#') {
            let tag = &s[hash + 1..];
            let word = !tag.is_empty()
                && tag
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '/');
            let spaced = hash == 0 || s[..hash].ends_with(char::is_whitespace);
            if word && spaced {
                s.truncate(hash);
            }
        }
        if s.len() == n {
            break;
        }
    }
    s.ends_with("??") || s.ends_with("？？")
}

/// Pages marked "??", "#review" or "review:", or with a doubt in words, are weak spots. "Literature review:" and
/// "#reviewers" are about something else.
pub fn is_flagged(text: &str) -> bool {
    is_flagged_in(text, typed::has_flashcards(text))
}

/// The same for a part of a note. In one with flashcards, a "?" or "??" on its own line stands
/// between a question and its answer.
pub fn is_flagged_in(text: &str, has_flashcards: bool) -> bool {
    let lower = text.to_lowercase();
    let tagged = lower.split("#review").skip(1).any(|after| {
        let in_word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
        !after.starts_with(in_word)
    });
    tagged
        || lower.lines().any(|l| {
            if has_flashcards && matches!(l.trim(), "?" | "??") {
                return false;
            }
            // After a bullet, a number or a box to tick, or as "to review:".
            let start = l.trim_start_matches(|c: char| !c.is_alphabetic());
            start.starts_with("review:")
                || start.starts_with("to review:")
                // In a table, every cell can have its own.
                || l.split('|').any(unsure)
                || l.trim() == "?"
        })
        || parts::marked_up(text).any(|(line, code)| !code && asks(line))
        || parts::marked_up(&lower).any(|(line, code)| !code && doubts::says(line))
}

/// "?? ask in class" and "no idea?? it was on slide 4". In "a ?? b" the marks stand alone.
fn asks(line: &str) -> bool {
    let start = line.trim_start_matches(|c: char| !(c.is_alphanumeric() || c == '?' || c == '？'));
    line.match_indices("??")
        .chain(line.match_indices("？？"))
        .any(|(at, marks)| {
            let before = line[..at].trim_end_matches('?').chars().next_back();
            let after = line[at + marks.len()..].trim_start_matches('?');
            let is_first = line.len() - start.len() == at;
            (is_first || before.is_some_and(char::is_alphabetic))
            && after.starts_with(' ')
            && after.trim_start().starts_with(char::is_alphabetic)
            // A line of code: `?? throw new Error();`
            && !line.contains([';', '`', '$'])
        })
}

/// The notebook name: the file's path inside its notes folder, without extension. Slides,
/// documents and mind maps keep theirs, because the same lecture is often there as a PDF or a note too.
fn notebook_name(cfg: &Config, path: &Path) -> String {
    let rel = cfg
        .root_for(path)
        .and_then(|root| path.strip_prefix(root).ok())
        .unwrap_or(path);
    let bundle = rel.parent().filter(|_| is_text_of_bundle(rel));
    let name = if let Some(bundle) = bundle {
        bundle.with_extension("")
    } else if office::is_office(path) || canvas::is_canvas(path) {
        rel.to_path_buf()
    } else {
        rel.with_extension("")
    };
    name.to_string_lossy().replace('\\', "/")
}

/// Bear and other Markdown apps can save a note as a folder "Cells.textbundle", with the note in
/// "text.md" and its pictures next to it.
fn is_text_of_bundle(path: &Path) -> bool {
    let folder = path.parent().and_then(|f| f.extension());
    folder.is_some_and(|e| e.eq_ignore_ascii_case("textbundle"))
        && path.file_stem().is_some_and(|n| n == "text")
}

/// One page as read from the file, before handwriting reading.
struct RawPage {
    /// All text in the file for this page (typed text plus any hidden recognition text).
    text: String,
    needs_reading: bool,
    /// Most of that text is hidden: what the note app made of the handwriting.
    rough: bool,
    /// Next to a lot of typed text: only what is hidden.
    hidden: String,
    /// Its text says nothing about the handwriting on it.
    unspelled: bool,
    image: Option<render::RenderedPage>,
}

/// A file read from disk, ready to be stored. Built in parallel across files.
struct Extracted {
    path: PathBuf,
    raw: Vec<RawPage>,
    /// From before it was read, so that a change during the reading is noticed.
    stamp: Option<(i64, i64)>,
    /// A file that can't be opened properly, perhaps because it is only half there.
    damaged: bool,
}

/// What a note app hid on these pages. Without it, the page keeps that text as if it were typed.
fn hidden_on(pdf: &[u8], pages: Vec<usize>) -> HashMap<usize, String> {
    if pages.is_empty() {
        return HashMap::new();
    }
    let texts = unless_it_panics(|| pdftext::hidden(pdf, &pages)).unwrap_or_default();
    pages.into_iter().zip(texts).collect()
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

/// The stamp of a note with these pictures. They are part of it: a photo can arrive after the note.
fn stamp_with(path: &Path, shown: &[PathBuf]) -> Option<(i64, i64)> {
    let (size, modified) = stamp(path)?;
    Some((size + pictures::size(shown), modified))
}

/// The stamp of a file as it is now. The pictures of a note are the ones it had when it was saved:
/// if it has others now, it has changed itself.
fn stamp_now(cfg: &Config, db: &Db, path: &Path) -> Result<Option<(i64, i64)>> {
    let text = if pictures::shows_pictures(path) {
        db.text_with_pictures(&path.to_string_lossy())?
    } else {
        None
    };
    let shown = match (text, cfg.root_for(path)) {
        (Some(text), Some(root)) => pictures::of_note(path, &text, root),
        _ => vec![],
    };
    Ok(stamp_with(path, &shown))
}

/// Run a library that reads a file. Those for PDFs panic on some files, and that would stop eru from indexing any others.
pub fn unless_it_panics<T>(run: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .unwrap_or_else(|_| Err(anyhow::anyhow!("this file is damaged or unusual")))
}

pub fn from_the_disk(e: &anyhow::Error) -> bool {
    e.chain()
        .filter_map(|c| c.downcast_ref::<std::io::Error>())
        .any(|e| e.raw_os_error().is_some())
}

/// The slow, file-only part: parse text, find handwritten pages, render those pages.
fn extract(cfg: &Config, path: &Path, quick: bool) -> Result<Extracted> {
    let stamp = stamp(path);
    if office::is_office(path) {
        let pages = unless_it_panics(|| office::pages(path));
        let damaged = pages.is_err();
        let office::Pages { texts, drawn } = match pages {
            // The disk or the cloud drive didn't give the file, so it is tried again.
            Err(e) if from_the_disk(&e) => return Err(e),
            Err(e) => {
                warn!(file = %path.display(), error = %e, "could not read");
                office::Pages {
                    texts: vec![],
                    drawn: None,
                }
            }
            Ok(pages) => pages,
        };
        let mut images = drawn.map_or(vec![], |(pdf, on)| draw(cfg, path, pdf, &on, quick));
        images.resize_with(texts.len(), || None);
        return Ok(Extracted {
            path: path.to_path_buf(),
            raw: texts
                .into_iter()
                .zip(images)
                .map(|(text, image)| RawPage {
                    text: pdftext::as_typed(text),
                    needs_reading: image.is_some(),
                    rough: false,
                    hidden: String::new(),
                    unspelled: false,
                    image,
                })
                .collect(),
            stamp,
            damaged,
        });
    }
    if !is_pdf(path) {
        let mut text = decode(&std::fs::read(path)?);
        let mut damaged = false;
        if canvas::is_canvas(path) {
            text = canvas::text(&text).unwrap_or_else(|e| {
                warn!(file = %path.display(), error = %e, "could not read");
                damaged = true;
                String::new()
            });
        }
        let text = typed::without_data(&pdftext::as_typed(text));
        let page = |text: String, image: Option<render::RenderedPage>| RawPage {
            text,
            needs_reading: image.is_some(),
            rough: false,
            hidden: String::new(),
            unspelled: false,
            image,
        };
        let shown = cfg
            .root_for(path)
            .map_or(vec![], |root| pictures::of_note(path, &text, root));
        let stamp = stamp.map(|(size, modified)| (size + pictures::size(&shown), modified));
        // A damaged one keeps the page it had.
        let mut raw: Vec<RawPage> = (!damaged).then(|| page(text, None)).into_iter().collect();
        let mut sheets = pictures::sheets(&shown);
        if !sheets.is_empty() {
            // The note itself is the first page, and has nothing drawn.
            sheets.insert(0, Sheet::empty());
            let on: Vec<usize> = (1..sheets.len()).collect();
            // The note is worth having without them too.
            if let Ok(pdf) = sheet::draw_all(&sheets) {
                let images = draw(cfg, path, pdf, &on, quick).into_iter().skip(1);
                raw.extend(images.map(|image| page(String::new(), image)));
            }
        }
        return Ok(Extracted {
            path: path.to_path_buf(),
            raw,
            stamp,
            damaged,
        });
    }
    let bytes = std::fs::read(path)?;
    let texts = unless_it_panics(|| pdftext::pages(&bytes))
        .map_err(|e| warn!(file = %path.display(), error = %e, "no text layer"));
    let no_text = texts.is_err();
    let mut texts = texts.unwrap_or_default();
    let (amounts, added): (Vec<_>, Vec<_>) = unless_it_panics(|| Ok(pdfscan::scan(&bytes)))
        .unwrap_or_default()
        .into_iter()
        .unzip();
    let count = texts.len().max(amounts.len());
    let to_render: Vec<usize> = (0..count)
        .filter(|&i| {
            no_text
                || amounts.get(i).is_none_or(|a| {
                    let text = texts.get(i).map_or("", |t| t.as_str());
                    a.needs_reading() || pdftext::is_lost(text, a.visible) || added[i].by_hand
                })
        })
        .collect();

    // Only now, so that a comment on an empty page doesn't hide that it's empty.
    texts.resize_with(count, String::new);
    for (text, added) in texts.iter_mut().zip(&added) {
        for line in &added.text {
            // Some apps put the marked words in the comment.
            let marked = line.strip_prefix(COMMENT);
            if !marked.is_some_and(|words| one_line(text).contains(words)) {
                *text = format!("{}\n{line}", text.trim_end());
            }
        }
    }

    let mixed: Vec<usize> = (0..amounts.len())
        .filter(|&i| amounts[i].is_mixed())
        .collect();
    let mut hidden: HashMap<usize, String> = hidden_on(&bytes, mixed);
    let mut images = draw(cfg, path, bytes, &to_render, quick);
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
            rough: amounts.get(i).is_some_and(pdfscan::TextAmounts::is_rough),
            hidden: hidden.remove(&i).unwrap_or_default(),
            unspelled: added.get(i).is_some_and(|a| a.by_hand),
            image,
        })
        .collect();
    Ok(Extracted {
        path: path.to_path_buf(),
        raw,
        stamp,
        damaged: no_text && amounts.is_empty(),
    })
}

/// Pictures of these pages (from 0) of a PDF, which has the pages of the file at `path`.
fn draw(
    cfg: &Config,
    path: &Path,
    pdf: Vec<u8>,
    pages: &[usize],
    quick: bool,
) -> Vec<Option<render::RenderedPage>> {
    // One image folder per file, named by a hash of its path.
    let key = blake3::hash(path.to_string_lossy().as_bytes()).to_hex()[..16].to_string();
    let folder = cfg.images_dir().join(key);
    unless_it_panics(|| render::render_changed(pdf, &folder, pages, quick)).unwrap_or_else(|e| {
        warn!(file = %path.display(), error = %e, "could not render pages");
        vec![]
    })
}

/// A page of the student's PDF the way it looks, drawn now. Only pages with handwriting have a
/// picture that eru keeps.
pub fn look_at(db: &Db, notebook: &str, page: i64) -> Result<Vec<u8>> {
    let Some(path) = db.pdf_of(notebook, page)? else {
        anyhow::bail!("page {page} of {notebook} isn't in a PDF");
    };
    draw_page(&path, page)
}

pub fn draw_page(pdf: &str, page: i64) -> Result<Vec<u8>> {
    let bytes = std::fs::read(pdf)?;
    let index = usize::try_from(page - 1)?;
    unless_it_panics(|| render::page(bytes, index))
}

/// The text of a file. Older Windows programs don't write UTF-8.
fn decode(bytes: &[u8]) -> String {
    let encoding = if std::str::from_utf8(bytes).is_ok() {
        encoding_rs::UTF_8
    } else {
        encoding_rs::WINDOWS_1252
    };
    // A mark at the start says which encoding it is, and goes before the guess.
    encoding.decode(bytes).0.into_owned()
}

/// A page whose handwriting still has to be read. The picture stays on disk to save memory.
struct ToRead {
    page: i64,
    image: PathBuf,
    /// The picture's hash.
    hash: String,
    /// The text the file itself has for this page.
    own: String,
    /// What is read takes the place of `own`, see `RawPage::rough`.
    rough: bool,
    /// See `RawPage::hidden`.
    hidden: String,
    /// It has next to no text until it is read, so nobody can find it.
    bare: bool,
}

/// Pages with less text than this can hardly be found by searching.
const BARE: usize = 20;

/// A file with handwriting still to be read.
struct Unread {
    path: PathBuf,
    notebook: String,
    stamp: (i64, i64),
    pages: VecDeque<ToRead>,
    /// A page couldn't be read, so the file has to be looked at again another time.
    failed: bool,
}

/// Can the text a note app put in the file be used as it is? Goodnotes reads prose fairly well,
/// but turns maths and chemistry into loose letters. On the owner's pages, 69 to 78% of the
/// prose was in ordinary words, and 14 to 26% of the maths and chemistry.
fn readable(text: &str) -> bool {
    let word = |t: &str| {
        let t = t.trim_matches(|c: char| !c.is_alphanumeric());
        let mut letters = t.chars().filter(|c| !"'’".contains(*c));
        t.chars().count() >= 4
            && letters.next().is_some_and(char::is_alphabetic)
            && letters.all(|c| c.is_alphabetic() && !c.is_uppercase())
    };
    let words: usize = text
        .split_whitespace()
        .filter(|t| word(t))
        .map(length)
        .sum();
    length(text) > BARE && words * 2 >= length(text)
}

/// Typed pages with handwriting that can't be found by what the note app made of it. Hidden text that
/// is on several pages isn't handwriting, but something like the address of the file.
fn garbled(pages: &[RawPage]) -> HashSet<i64> {
    let hidden = |p: &RawPage| one_line(&p.hidden);
    let mut times: HashMap<String, usize> = HashMap::new();
    for page in pages {
        *times.entry(hidden(page)).or_default() += 1;
    }
    let is_garbled =
        |p: &RawPage| length(&p.hidden) > BARE && !readable(&p.hidden) && times[&hidden(p)] == 1;
    let all = (1..).zip(pages).filter(|(_, p)| is_garbled(p));
    all.map(|(page, _)| page).collect()
}

fn length(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

/// What was read on a page of this file. Pictures in slides, documents and
/// typed notes are often photos.
fn in_file(path: &Path, read: String) -> String {
    if is_pdf(path) {
        return read;
    }
    let words = office::only_words(&read);
    let is_document = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("docx") || e.eq_ignore_ascii_case("odt"));
    if words.is_empty() && (is_document || pictures::shows_pictures(path)) {
        // The page is there for this picture, and looks unread without any text.
        return "[Picture without words]".into();
    }
    words
}

/// What a page says when the student or an AI app read its picture. An AI app gives what is in the
/// pictures of a slide, and a student who corrects a slide sees all of its text.
pub fn settle(own: &str, read: String) -> String {
    if office::beside(&read, "").is_some() {
        return read;
    }
    office::beside(own, &read).unwrap_or(read)
}

/// Prefer eru's reading; keep the file's own text when there is nothing better. What is typed on a
/// page stays, once. `rough` text is the same handwriting, only worse, and so is what is `hidden`
/// next to typed text.
fn combine(reader: &Reader, own: &str, rough: bool, hidden: &str, read: &str) -> String {
    let read = &*crate::prep::tagged::as_markdown(read);
    if reader.is_rough() && length(office::own_words(own)) > BARE {
        own.to_string()
    } else if let Some(text) = office::beside(own, read) {
        text
    } else if read.trim().is_empty() {
        own.to_string()
    } else if length(own) > 200 && !rough {
        second::with_typed(read, own, hidden)
    } else if rough && readable(own) {
        with_comments(&second::opinion(read, own), own)
    } else {
        with_comments(read, own)
    }
}

/// Comments in a PDF aren't in the picture of the page. Take them from the file's own text.
fn with_comments(text: &str, own: &str) -> String {
    let missing = |l: &&str| l.starts_with(COMMENT) && !text.lines().any(|t| t == *l);
    let mut all = vec![text];
    all.extend(own.lines().filter(missing));
    all.join("\n")
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Save every page of a file with the text there is right now. Returns how many pages changed,
/// and the handwriting still to be read.
fn save(names: &Names, db: &Db, reader: &Reader, ex: Extracted) -> Result<(usize, Option<Unread>)> {
    let Extracted {
        path,
        raw,
        stamp: stamped,
        damaged,
    } = ex;
    let source = path.to_string_lossy().to_string();
    let notebook = names.of(&path);
    // Note the change when the file was last changed, not when eru happened to read it.
    let at = stamped
        .and_then(|(_, ms)| chrono::DateTime::from_timestamp_millis(ms))
        .unwrap_or_else(Utc::now);
    let count = raw.len() as i64;
    // The picture's hash, for pages with handwriting.
    let pictures: Vec<String> = raw
        .iter()
        .map(|r| match &r.image {
            Some(img) if r.needs_reading => blake3::hash(&img.png).to_hex().to_string(),
            _ => String::new(),
        })
        .collect();
    let hashes: Vec<String> = raw
        .iter()
        .zip(&pictures)
        .map(|(r, picture)| db::page_hash(&r.text, picture, r.needs_reading))
        .collect();
    let same_file = match stamped {
        Some((size, modified)) => db.same_file(&source, size, modified)?,
        None => false,
    };
    if let Some(stamp) = stamped.filter(|_| !damaged) {
        db.recognize_file((&source, &notebook), stamp, &hashes)?;
    }
    // Half a file doesn't say which pages were taken out. In the same file every page is where it was.
    if !(damaged || same_file && db.pages_in_file(&source)? == count) {
        if db.read_by_older_eru(&source)? {
            let texts = raw.iter().map(|r| r.text.clone());
            db.recognize_pages(
                &source,
                &texts.zip(hashes.iter().cloned()).collect::<Vec<_>>(),
            )?;
        }
        db.follow_pages(&source, &notebook, &hashes)?;
    }
    let mut changed = 0;
    let mut pages = VecDeque::new();
    let garbled = garbled(&raw);
    for ((page, raw), hash) in (1..).zip(raw).zip(pictures) {
        let mut text = raw.text;
        let mut by_app = if raw.rough {
            text.clone()
        } else {
            raw.hidden.clone()
        };
        let settled = if hash.is_empty() {
            None
        } else {
            db.settled(&hash)?
        };
        if let Some(read) = settled {
            text = settle(&text, read);
            by_app.clear();
        } else if let Some(img) = raw.image.as_ref().filter(|_| raw.needs_reading) {
            // A better reader may have read this same picture before, and be off right now.
            let better = match reader {
                Reader::None | Reader::Apple | Reader::Windows => db.cached_better(&hash)?,
                _ => None,
            };
            let better = better.map(|read| {
                combine(
                    &Reader::None,
                    &text,
                    raw.rough,
                    &raw.hidden,
                    &in_file(&path, read),
                )
            });
            let known = better.is_some();
            // Until there is a better reading, the page keeps the one it has.
            let before = match better {
                Some(t) => Some(t),
                None => db
                    .text_of_picture(&source, page, &hash)?
                    .map(|t| office::beside(&text, &t).unwrap_or(t))
                    .filter(|t| !t.trim().is_empty() && *t != text),
            };
            // A page with more writing below keeps the text of what was there, until that is read.
            let before = match before {
                None if !reader.is_rough() => db
                    .last_read_on(&source, page)?
                    .filter(|last| last.added(&img.png).is_some())
                    .map(|last| combine(reader, &text, raw.rough, &raw.hidden, &last.text)),
                before => before,
            };
            // The rough reader never replaces text.
            let done = reader.is_none()
                || known
                || (reader.is_rough()
                    && (before.is_some() || length(office::own_words(&text)) > BARE));
            let cached = if done {
                None
            } else {
                db.cached_read(&hash, &reader.id())?
            };
            if let Some(read) = cached {
                text = combine(reader, &text, raw.rough, &raw.hidden, &in_file(&path, read));
            } else {
                let own = text;
                text = before.map_or_else(|| own.clone(), |t| with_comments(&t, &own));
                if !done {
                    // The rest waits until someone opens the page (`Job::opened`).
                    let unspelled = raw.unspelled
                        || !readable(&own)
                        || garbled.contains(&page)
                        || office::matters(&own);
                    if !reader.is_slow() || unspelled {
                        pages.push_back(ToRead {
                            page,
                            image: img.path.clone(),
                            hash: hash.clone(),
                            own,
                            rough: raw.rough,
                            hidden: raw.hidden.clone(),
                            // Nobody misses the photos in a note as much as a handwritten page.
                            bare: length(office::own_words(&text)) <= BARE
                                && !pictures::shows_pictures(&path),
                        });
                    }
                }
            }
        }
        let image_path = raw.image.map(|r| r.path.to_string_lossy().to_string());
        let input = PageInput {
            notebook: &notebook,
            source_path: &source,
            page,
            text: &text,
            image_path: image_path.as_deref(),
            flagged: is_flagged(&text),
            handwritten: raw.needs_reading,
            fingerprint: &hash,
        };
        if db.store_page(&input, at, same_file)? {
            changed += 1;
        }
        db.put_behind(&source, page, &second::only_in(&by_app, &text))?;
    }
    if !damaged {
        db.trim_pages(&source, count)?;
    }
    if let Some((size, modified)) = stamped {
        // Without a reader's name, the file is looked at again when eru starts next time.
        let read_by = if reader.is_none() || !pages.is_empty() {
            String::new()
        } else {
            reader.id()
        };
        db.mark_file(&source, size, modified, &read_by)?;
    }
    if changed > 0 {
        info!(notebook, changed, "indexed");
    }
    let unread = stamped.filter(|_| !pages.is_empty()).map(|stamp| Unread {
        path,
        notebook,
        stamp,
        pages,
        failed: false,
    });
    Ok((changed, unread))
}

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// How far indexing is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    /// The notes are saved and can be used; now their handwriting is being read.
    pub handwriting: bool,
    /// Files, or pages when reading handwriting.
    pub done: usize,
    pub total: usize,
    /// The computer is in use, so the rest of the handwriting waits.
    pub waiting: bool,
    /// About how much longer, once that can be told.
    pub left: Option<Duration>,
}

impl Progress {
    pub fn message(&self) -> String {
        let (done, total) = (self.done, self.total);
        if !self.handwriting {
            return format!("Reading notebooks… {done} of {total}");
        }
        if self.waiting {
            let left = total - done;
            let pages = if left == 1 {
                "page waits"
            } else {
                "pages wait"
            };
            return format!("{left} handwritten {pages} until you take a break");
        }
        let page = (done + 1).min(total);
        let left = self
            .left
            .map(|l| format!(", {} left", about(l)))
            .unwrap_or_default();
        format!("Reading handwriting… page {page} of {total}{left}")
    }
}

/// A rough length of time in words.
fn about(time: Duration) -> String {
    match time.as_secs().div_ceil(60) {
        0 | 1 => "about a minute".into(),
        m @ 2..10 => format!("about {m} minutes"),
        m @ 10..53 => format!("about {} minutes", (m + 2) / 5 * 5),
        53..90 => "about an hour".into(),
        m => format!("about {} hours", (m + 30) / 60),
    }
}

/// What this process is indexing right now.
static NOW: Mutex<Option<Progress>> = Mutex::new(None);

pub fn now() -> Option<Progress> {
    NOW.lock().ok().and_then(|n| *n)
}

fn set_now(value: Option<Progress>) {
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

/// When a folder last reported a change. The watcher sets it, so that a run that is reading or
/// waiting picks up new notes within seconds.
static CHANGED: Mutex<Option<Instant>> = Mutex::new(None);
/// Sync apps write files in bursts, so wait until it has been quiet this long.
const QUIET: Duration = Duration::from_secs(3);

pub fn folder_changed() {
    if let Ok(mut c) = CHANGED.lock() {
        *c = Some(Instant::now());
    }
}

/// Did the folders change, and is it quiet again?
fn take_change() -> bool {
    CHANGED.lock().is_ok_and(|mut c| {
        let quiet = c.is_some_and(|t| t.elapsed() >= QUIET);
        if quiet {
            *c = None;
        }
        quiet
    })
}

/// This process reads without waiting for a break.
static NO_WAITING: AtomicBool = AtomicBool::new(false);

pub fn read_now() {
    NO_WAITING.store(true, Ordering::Relaxed);
}

/// When may a slow reader work?
#[derive(Clone, Copy, PartialEq)]
enum Pace {
    /// The user asked for it.
    Now,
    /// The user is away. When they come back, it stops.
    Away,
    Wait,
}

fn pace(db: &Db) -> Pace {
    let asked =
        NO_WAITING.load(Ordering::Relaxed) || db.kept(db::READ_NOW).is_ok_and(|v| v.is_some());
    if asked {
        Pace::Now
    } else if idle::free() {
        Pace::Away
    } else {
        Pace::Wait
    }
}

/// How often to look for changed files while handwriting is being read.
const LOOK_AGAIN: Duration = Duration::from_secs(300);
/// How many pages to time before saying how long the rest takes.
const TIMED: u32 = 3;

/// Index every supported file in the configured folders. All notes are saved first, with the
/// text there is; then their handwriting is read page by page, which can take hours.
/// `settings` is `settings_time()` from before `cfg` was loaded: when the settings change, this
/// stops early, and the next run continues with the new ones.
pub fn index_all(
    cfg: &Config,
    db: &Db,
    reader: &Reader,
    settings: Option<SystemTime>,
    progress: &dyn Fn(Progress),
) -> Result<usize> {
    // One eru process at a time: several AI apps may each have started one, and reading
    // handwriting twice at once would need twice the memory. Whoever waits finds the work done.
    let lock = index_lock(cfg)?;
    lock.lock()?;
    let stop = || settings_time() != settings;
    // They may have changed during the wait.
    if stop() {
        return Ok(0);
    }
    let read = |png: &[u8]| reader.read(png);
    let mut job = Job::new(cfg, db, reader, &read);
    job.stop = &stop;
    let pace = || pace(db);
    job.pace = &pace;
    job.progress = progress;
    job.all()
}

/// Index files that just changed. If eru is indexing already, that run finds them by itself.
pub fn index_files(
    cfg: &Config,
    db: &Db,
    reader: &Reader,
    settings: Option<SystemTime>,
    paths: impl IntoIterator<Item = PathBuf>,
) -> Result<usize> {
    let lock = index_lock(cfg)?;
    if lock.try_lock().is_err() {
        return Ok(0);
    }
    let mut todo = vec![];
    for path in with_their_files(cfg, db, paths)? {
        let Some(root) = cfg.root_for(&path) else {
            continue;
        };
        if is_hidden(&path, root) || !is_supported(&path) {
            continue;
        }
        if !path.exists() {
            // Without its whole folder, the drive isn't connected, and its notes stay.
            if root.is_dir() && matches!(path.try_exists(), Ok(false)) {
                db.remove_file(&path.to_string_lossy())?;
            }
        } else if changed_on_disk(cfg, db, &path)? {
            todo.push(path);
        }
    }
    if todo.is_empty() {
        return Ok(0);
    }
    let read = |png: &[u8]| reader.read(png);
    let stop = || settings_time() != settings;
    let mut job = Job::new(cfg, db, reader, &read);
    job.stop = &stop;
    let pace = || pace(db);
    job.pace = &pace;
    job.run(todo)
}

/// Read the pages someone opened since the last time, unless eru is indexing: then that run
/// reads them.
pub fn read_opened(
    cfg: &Config,
    db: &Db,
    reader: &Reader,
    settings: Option<SystemTime>,
) -> Result<()> {
    let lock = index_lock(cfg)?;
    if !reader.is_slow() || lock.try_lock().is_err() {
        return Ok(());
    }
    let read = |png: &[u8]| reader.read(png);
    let stop = || settings_time() != settings;
    let mut job = Job::new(cfg, db, reader, &read);
    job.stop = &stop;
    let pace = || pace(db);
    job.pace = &pace;
    job.asked = db.take_asked()?;
    if !job.asked.is_empty() {
        let _working = Working;
        job.read_handwriting()?;
    }
    Ok(())
}

pub fn index_lock(cfg: &Config) -> Result<std::fs::File> {
    std::fs::create_dir_all(&cfg.data_dir)?;
    Ok(std::fs::File::create(cfg.data_dir.join("index.lock"))?)
}

fn changed_on_disk(cfg: &Config, db: &Db, path: &Path) -> Result<bool> {
    Ok(match stamp_now(cfg, db, path)? {
        Some((size, modified)) => !db.file_unchanged(&path.to_string_lossy(), size, modified)?,
        None => true,
    })
}

/// Every file in the notes folders that changed since it was indexed.
fn changed_files(cfg: &Config, db: &Db) -> Result<Vec<PathBuf>> {
    let mut found = vec![];
    for root in &cfg.folders {
        for path in notes_in(root).filter(|p| !is_hidden(p, root)) {
            // One of these folders can be inside another one. Then its notes come up twice.
            if cfg.root_for(&path) == Some(root) && changed_on_disk(cfg, db, &path)? {
                found.push(path);
            }
        }
    }
    Ok(found)
}

fn notes_in(folder: &Path) -> impl Iterator<Item = PathBuf> {
    walkdir::WalkDir::new(folder)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && is_supported(e.path()))
        .map(|e| e.into_path())
}

/// When a whole folder is moved, renamed or deleted, only the folder is reported. This puts the
/// notes in it in its place.
fn with_their_files(
    cfg: &Config,
    db: &Db,
    paths: impl IntoIterator<Item = PathBuf>,
) -> Result<HashSet<PathBuf>> {
    let (mut files, mut gone) = (HashSet::new(), vec![]);
    for path in paths {
        if path.is_dir() {
            files.extend(notes_in(&path));
            // Another folder can have had this name until just now.
            gone.push(path);
        } else if pictures::is_picture(&path) {
            let notes = db.notes_that_show(&path)?;
            files.extend(notes.into_iter().map(PathBuf::from));
        } else if is_supported(&path) {
            files.insert(path);
        } else if !path.exists() && cfg.root_for(&path).is_some_and(is_there) {
            gone.push(path);
        }
    }
    if !gone.is_empty() {
        let known = db.sources()?.into_iter().map(PathBuf::from);
        let lost = |k: &PathBuf| gone.iter().any(|g| k.starts_with(g)) && !k.exists();
        files.extend(known.filter(lost));
    }
    Ok(files)
}

/// A folder on a drive that isn't connected right now looks empty or missing.
fn is_there(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some())
}

/// One run of indexing.
struct Job<'a> {
    cfg: &'a Config,
    db: &'a Db,
    reader: &'a Reader,
    /// Reads one picture (PNG) with `reader`.
    read: &'a dyn Fn(&[u8]) -> Result<String>,
    /// Should this run end early?
    stop: &'a dyn Fn() -> bool,
    progress: &'a dyn Fn(Progress),
    look_again: Duration,
    pace: &'a dyn Fn() -> Pace,
    /// How long to wait before asking again whether the user is away.
    nap: Duration,
    /// Most urgent file first.
    queue: Vec<Unread>,
    /// Pages someone opened, newest first. They go before everything else.
    asked: Vec<(String, i64)>,
}

impl<'a> Job<'a> {
    fn new(
        cfg: &'a Config,
        db: &'a Db,
        reader: &'a Reader,
        read: &'a dyn Fn(&[u8]) -> Result<String>,
    ) -> Self {
        Self {
            cfg,
            db,
            reader,
            read,
            stop: &|| false,
            progress: &|_| {},
            look_again: LOOK_AGAIN,
            pace: &|| Pace::Now,
            nap: Duration::from_secs(3),
            queue: vec![],
            asked: vec![],
        }
    }

    fn report(&self, p: Progress) {
        set_now(Some(p));
        (self.progress)(p);
    }

    fn all(&mut self) -> Result<usize> {
        // Before any file that got another name is taken out of the index.
        if let Err(e) = self.db.look_for_comments() {
            warn!(error = %e, "could not look for comments in PDFs");
        }
        prune(self.cfg, self.db)?;
        if let Err(e) = remove_old_pictures(self.cfg, self.db) {
            warn!(error = %e, "could not remove old pictures");
        }
        if let Err(e) = self.db.clean_typed() {
            warn!(error = %e, "could not clean typed notes");
        }
        if let Err(e) = self.db.repair_pdf_text() {
            warn!(error = %e, "could not repair the text of PDFs");
        }
        if !self.reader.is_none() {
            self.db.forget_unread(&self.reader.id())?;
        }
        let todo = changed_files(self.cfg, self.db)?;
        if !todo.is_empty() {
            info!(files = todo.len(), "files to index");
        }
        self.run(todo)
    }

    fn run(&mut self, todo: Vec<PathBuf>) -> Result<usize> {
        let _working = Working;
        let changed = self.save_files(&todo, true)?;
        Ok(changed + self.read_handwriting()?)
    }

    /// First part: save these files with the text there is, and queue their handwriting.
    fn save_files(&mut self, todo: &[PathBuf], report: bool) -> Result<usize> {
        use rayon::prelude::*;

        let show = |job: &Self, done| {
            if report {
                job.report(Progress {
                    done,
                    total: todo.len(),
                    ..Default::default()
                });
            }
        };
        show(self, 0);
        let (mut done, mut changed) = (0, 0);
        let quick = self.db.quick_pictures()?;
        let known = self.db.sources()?.into_iter().map(PathBuf::from);
        let names = Names::new(self.cfg, known.chain(todo.iter().cloned()));
        // A file that a new one takes the name from takes its scores along first.
        let taken: HashSet<String> = todo.iter().map(|f| names.of(f)).collect();
        self.db.rename_notebooks(|source, old| {
            let path = Path::new(source);
            (taken.contains(old) || todo.iter().any(|f| f == path)).then(|| names.of(path))
        })?;
        // Small batches keep memory low while still using every CPU core.
        for batch in todo.chunks(rayon::current_num_threads().max(2) * 2) {
            if (self.stop)() {
                return Ok(changed);
            }
            let extracted: Vec<_> = batch
                .par_iter()
                .map(|p| (p, extract(self.cfg, p, quick)))
                .collect();
            for (path, ex) in extracted {
                match ex.and_then(|ex| save(&names, self.db, self.reader, ex)) {
                    Ok((n, unread)) => {
                        changed += n;
                        self.queue.extend(unread);
                    }
                    Err(e) => warn!(file = %path.display(), error = %e, "skipped"),
                }
                done += 1;
                show(self, done);
            }
        }
        name_notebooks(self.cfg, self.db)?;
        for file in &mut self.queue {
            file.notebook = names.of(&file.path);
        }
        self.sort()?;
        self.prepare_meaning();
        Ok(changed)
    }

    /// Areas that matter most come first, then what changed last.
    fn sort(&mut self) -> Result<()> {
        if self.queue.len() < 2 {
            return Ok(());
        }
        let courses = lessons::courses(self.db, chrono::Local::now().date_naive())?;
        let most = review::matter_most(
            &review::plan_now(self.db, &self.cfg.plan, &courses)?,
            &courses,
        );
        self.queue
            .sort_by_key(|f| (!most.contains(&f.notebook), Reverse(f.stamp.1)));
        Ok(())
    }

    /// Which page to read next, as places in the queue and in that file: one that someone just
    /// opened, then pages without text, then the rest.
    fn next(&mut self) -> Result<Option<(usize, usize)>> {
        let mut asked = self.db.take_asked()?;
        asked.append(&mut self.asked);
        self.asked = asked;
        while !self.asked.is_empty() {
            let (notebook, page) = self.asked.remove(0);
            let found = self.queue.iter().enumerate().find_map(|(f, file)| {
                let p = file.pages.iter().position(|p| p.page == page)?;
                (file.notebook == notebook).then_some((f, p))
            });
            if found.is_some() {
                return Ok(found);
            }
            if self.reader.is_slow()
                && let Some(file) = self.opened(&notebook, page)?
            {
                self.queue.push(file);
                return Ok(Some((self.queue.len() - 1, 0)));
            }
        }
        let bare = self.queue.iter().enumerate().find_map(|(f, file)| {
            let p = file.pages.iter().position(|p| p.bare)?;
            Some((f, p))
        });
        Ok(bare.or((!self.queue.is_empty()).then_some((0, 0))))
    }

    /// A page that wasn't in the queue, because its text could be used as it was.
    fn opened(&self, notebook: &str, page: i64) -> Result<Option<Unread>> {
        let Some(p) = self.db.unread_page(notebook, page)? else {
            return Ok(None);
        };
        let path = PathBuf::from(p.source_path);
        let at = usize::try_from(page - 1)?;
        let pdf = is_pdf(&path).then(|| std::fs::read(&path).ok()).flatten();
        let amounts = pdf
            .as_ref()
            .and_then(|pdf| Some(pdfscan::scan(pdf).get(at)?.0))
            .unwrap_or_default();
        let mixed = amounts.is_mixed().then_some(at).into_iter().collect();
        let hidden = hidden_on(&pdf.unwrap_or_default(), mixed).remove(&at);
        Ok(stamp_now(self.cfg, self.db, &path)?.map(|stamp| Unread {
            path,
            notebook: notebook.to_string(),
            stamp,
            pages: VecDeque::from([ToRead {
                page,
                image: p.image_path.into(),
                hash: p.picture,
                own: p.text,
                rough: amounts.is_rough(),
                hidden: hidden.unwrap_or_default(),
                bare: false,
            }]),
            // This says nothing about the rest of the file, so it must not be marked as done.
            failed: true,
        }))
    }

    fn prepare_meaning(&self) {
        if let Err(e) = embed::catch_up(self.cfg, self.db) {
            warn!(error = %e, "could not prepare search by meaning");
        }
    }

    /// Second part: read the queued pages one at a time, saving each at once.
    fn read_handwriting(&mut self) -> Result<usize> {
        if self.queue.is_empty() && self.asked.is_empty() {
            self.db.keep(db::READ_NOW, None)?;
            return Ok(0);
        }
        let (mut done, mut changed) = (0, 0);
        let (mut timed, mut spent) = (0u32, Duration::ZERO);
        let mut looked = Instant::now();
        while !(self.stop)() {
            if looked.elapsed() >= self.look_again || take_change() {
                changed += self.look_for_changes()?;
                // Pages read since the last time have new text.
                self.prepare_meaning();
                looked = Instant::now();
            }
            let left: usize = self.queue.iter().map(|f| f.pages.len()).sum::<usize>()
                + if self.queue.is_empty() {
                    self.asked.len()
                } else {
                    0
                };
            let pace = if self.reader.is_slow() {
                (self.pace)()
            } else {
                Pace::Now
            };
            if pace == Pace::Wait {
                self.reader.rest();
                self.drop_known()?;
                if self.queue.is_empty() && self.asked.is_empty() {
                    break;
                }
                self.report(Progress {
                    handwriting: true,
                    done,
                    total: done + left,
                    waiting: true,
                    left: None,
                });
                std::thread::sleep(self.nap);
                continue;
            }
            idle::can_stop(pace == Pace::Away);
            self.report(Progress {
                handwriting: true,
                done,
                total: done + left,
                waiting: false,
                left: (timed >= TIMED).then(|| spent / timed * left as u32),
            });
            let Some((at, page)) = self.next()? else {
                break;
            };
            let file = &mut self.queue[at];
            if let Some(page) = file.pages.remove(page) {
                match read_page(self.db, self.reader, self.read, file, &page) {
                    Ok(Some(time)) => {
                        timed += 1;
                        spent += time;
                    }
                    Ok(None) => {}
                    Err(e) if e.is::<idle::Paused>() => {
                        file.pages.push_front(page);
                        continue;
                    }
                    Err(e) => {
                        warn!(notebook = file.notebook, page = page.page, error = %e, "could not read page");
                        file.failed = true;
                    }
                }
                done += 1;
            }
            if file.pages.is_empty() {
                let file = self.queue.remove(at);
                if !file.failed {
                    let (size, modified) = file.stamp;
                    let source = file.path.to_string_lossy();
                    self.db
                        .mark_file(&source, size, modified, &self.reader.id())?;
                }
            }
        }
        idle::can_stop(false);
        self.reader.rest();
        if self.queue.is_empty() {
            self.db.keep(db::READ_NOW, None)?;
        }
        self.prepare_meaning();
        Ok(changed)
    }

    /// Opened pages that an AI app has read in the meantime need no reading any more.
    fn drop_known(&mut self) -> Result<()> {
        let mut asked = self.db.take_asked()?;
        asked.append(&mut self.asked);
        for (notebook, page) in asked {
            if self.db.unread_page(&notebook, page)?.is_some()
                && !self.asked.contains(&(notebook.clone(), page))
            {
                self.asked.push((notebook, page));
            }
        }
        Ok(())
    }

    /// Notes that changed while handwriting is being read are saved right away.
    fn look_for_changes(&mut self) -> Result<usize> {
        prune(self.cfg, self.db)?;
        let (cfg, db) = (self.cfg, self.db);
        self.queue
            .retain(|f| stamp_now(cfg, db, &f.path).is_ok_and(|now| now == Some(f.stamp)));
        let todo = changed_files(self.cfg, self.db)?;
        if todo.is_empty() {
            name_notebooks(self.cfg, self.db)?;
            return Ok(0);
        }
        self.queue.retain(|f| !todo.contains(&f.path));
        self.save_files(&todo, false)
    }
}

/// Read one page and save its text. Returns how long the reader took, if it was needed.
fn read_page(
    db: &Db,
    reader: &Reader,
    read: &dyn Fn(&[u8]) -> Result<String>,
    file: &Unread,
    page: &ToRead,
) -> Result<Option<Duration>> {
    let id = reader.id();
    let source = file.path.to_string_lossy();
    if let Some(text) = db.settled(&page.hash)? {
        let text = settle(&page.own, text);
        db.store_reading(&source, page.page, &page.hash, &text, is_flagged(&text))?;
        return Ok(None);
    }
    let mut took = None;
    // The same picture may have come up earlier in this run.
    let text = match db.cached_read(&page.hash, &id)? {
        Some(t) => t,
        None => {
            let png = std::fs::read(&page.image)?;
            anyhow::ensure!(
                blake3::hash(&png).to_hex().as_str() == page.hash,
                "the page changed in the meantime"
            );
            info!(
                notebook = file.notebook,
                page = page.page,
                "reading handwriting"
            );
            let start = Instant::now();
            // Maths and chemistry are read less well in parts, so those pages are always read whole.
            let last = db
                .last_read(&page.hash)?
                .filter(|l| l.goes_with(&id) && readable(&l.text));
            let added = last.and_then(|last| Some((last.added(&png)?, last.text)));
            let t = match added {
                Some((lines, before)) => {
                    let new = read(&lines)?;
                    format!("{}\n\n{}", before.trim_end(), new.trim())
                        .trim_end()
                        .to_string()
                }
                None => read(&png)?,
            };
            took = Some(start.elapsed());
            db.store_read(&page.hash, &id, &t)?;
            // Only makes the next time quicker.
            if let Err(e) = db.remember_read(&page.hash, &id, &t, &png) {
                warn!(error = %e, "could not remember the page");
            }
            t
        }
    };
    let text = combine(
        reader,
        &page.own,
        page.rough,
        &page.hidden,
        &in_file(&file.path, text),
    );
    db.store_reading(&source, page.page, &page.hash, &text, is_flagged(&text))?;
    let by_app = if page.rough { &page.own } else { &page.hidden };
    db.put_behind(&source, page.page, &second::only_in(by_app, &text))?;
    Ok(took)
}

/// Forget files the user deleted, and files outside the folders they chose.
pub fn prune(cfg: &Config, db: &Db) -> Result<()> {
    // The notes of a drive that isn't connected stay.
    let present: Vec<&Path> = cfg
        .folders
        .iter()
        .map(|f| f.as_path())
        .filter(|f| is_there(f))
        .collect();
    for source in db.sources()? {
        let path = Path::new(&source);
        let gone = match cfg.root_for(path) {
            None => true,
            Some(root) => {
                is_hidden(path, root)
                    || (present.contains(&root) && matches!(path.try_exists(), Ok(false)))
            }
        };
        if gone {
            db.remove_file(&source)?;
        }
    }
    db.forget_old_last_reads()?;
    db.forget_long_gone()?;
    db.forget_old_corrections()
}

/// Give every notebook the name it has now. That changes when the student chooses other folders, or
/// when another file with the same name comes or goes.
///
/// Only after new files are saved: one of them can be a file that is gone, under another name, and
/// it finds its scores by the old one.
fn name_notebooks(cfg: &Config, db: &Db) -> Result<()> {
    let names = Names::new(cfg, db.sources()?.into_iter().map(PathBuf::from));
    db.rename_notebooks(|source, _| {
        let path = Path::new(source);
        cfg.root_for(path).map(|_| names.of(path))
    })
}

/// Delete the pictures of pages that aren't in the index any more. Only while holding the index
/// lock and before reading files: their pictures are made before their pages are saved.
fn remove_old_pictures(cfg: &Config, db: &Db) -> Result<()> {
    // The folder of the note and the name in it, so it doesn't matter where the data is now.
    let name = |path: &Path| {
        let folder = path.parent()?.file_name()?.to_os_string();
        Some((folder, path.file_name()?.to_os_string()))
    };
    let used: HashSet<_> = db
        .image_paths()?
        .iter()
        .filter_map(|p| name(Path::new(p)))
        .collect();
    let Ok(folders) = std::fs::read_dir(cfg.images_dir()) else {
        return Ok(()); // No pictures yet.
    };
    for folder in folders {
        let folder = folder?.path();
        if !folder.is_dir() {
            continue;
        }
        let mut left = false;
        for file in std::fs::read_dir(&folder)? {
            let file = file?.path();
            if file.extension().is_none_or(|e| e != "png") {
                continue;
            }
            if name(&file).is_some_and(|n| !used.contains(&n)) {
                std::fs::remove_file(&file)?;
            } else {
                left = true;
            }
        }
        if !left {
            render::forget_drawn(&folder);
        }
        // This only works when nothing is left in it.
        let _ = std::fs::remove_dir(&folder);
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

/// Skip dot-folders such as `.obsidian` and `.trash`, and the empty notes a student starts from.
pub fn is_hidden(path: &Path, root: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return false;
    };
    let names: Vec<_> = rel.iter().map(|n| n.to_string_lossy()).collect();
    names.iter().any(|n| n.starts_with('.'))
        // Logseq keeps old versions of every page here, as ordinary notes.
        || names
            .windows(2)
            .any(|n| n[0] == "logseq" && (n[1] == "bak" || n[1] == "version-files"))
        || names[..names.len().saturating_sub(1)].iter().any(|n| {
            BY_PROGRAMS.iter().any(|p| n.eq_ignore_ascii_case(p))
        })
        || is_template(path, root)
}

/// Folders with nothing of the student's own: parts of programs, and what was thrown away on a USB
/// stick or a home server.
const BY_PROGRAMS: [&str; 7] = [
    "node_modules",
    "site-packages",
    "__MACOSX",
    "$RECYCLE.BIN",
    "System Volume Information",
    "#recycle",
    "@eaDir",
];

/// Is this note in the folder Obsidian takes its templates from? The settings of the vault name
/// that folder. It also has to be called something like "Templates": some students keep their
/// templates between their notes, and those notes must never go missing.
fn is_template(path: &Path, root: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .take_while(|folder| *folder != root)
        .filter(|folder| {
            let name = folder.file_name().unwrap_or_default();
            name.to_string_lossy().to_lowercase().contains("templat")
        })
        .any(|folder| {
            let mut vaults = folder.ancestors().skip(1);
            vaults.any(|vault| template_folders(vault).contains(&folder.to_path_buf()))
        })
}

/// The folders that Obsidian's own templates and the Templater plugin use in this vault.
fn template_folders(vault: &Path) -> Vec<PathBuf> {
    [
        ("templates.json", "folder"),
        ("plugins/templater-obsidian/data.json", "templates_folder"),
    ]
    .iter()
    .filter_map(|(file, name)| {
        let text = std::fs::read(vault.join(".obsidian").join(file)).ok()?;
        let settings: serde_json::Value = serde_json::from_slice(&text).ok()?;
        let folder = settings[name].as_str()?.trim_matches('/');
        Some(vault.join(folder))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prep;
    use std::cell::{Cell, RefCell};

    fn test_cfg(dir: &Path) -> Config {
        Config {
            name: String::new(),
            folders: vec![dir.to_path_buf()],
            data_dir: dir.join("data"),
            session_gap_minutes: 30,
            weekly_goal_minutes: 0,
            always_on: None,
            plan: Default::default(),
            reader: Default::default(),
            drive: None,
        }
    }

    fn index(cfg: &Config, db: &Db) -> Result<usize> {
        index_all(cfg, db, &Reader::None, settings_time(), &|_| {})
    }

    #[test]
    fn flags_review_marks() {
        assert!(is_flagged("Heaps\n#review this"));
        assert!(is_flagged("why does this work??"));
        assert!(!is_flagged("What is a heap? A tree."));
        assert!(is_flagged("Heaps\n- [ ] Review: sifting down"));
        assert!(is_flagged("**To review:** heaps"));
        assert!(is_flagged("heaps #review, trees"));
        assert!(!is_flagged("Literature review: three studies"));
        assert!(!is_flagged("Preview: next week"));
        assert!(!is_flagged("Thanks to our #reviewers"));
    }

    #[test]
    fn flags_a_mark_inside_the_line() {
        for line in [
            "**why does this work??**",
            "*why??*",
            "==ask Mr Lee??==",
            "(why??)",
            "why?? #bio",
            "why does this work？？",
        ] {
            assert!(is_flagged(line), "{line}");
        }
        assert!(is_flagged("Heaps\n?\nwhat is sifting"));
        let cards = "#flashcards/cs\n\nWhat is a heap\n?\nA tree\n\nHeap\n??\nTree\n";
        assert!(!is_flagged(cards));
        assert!(is_flagged(&format!("{cards}why is it a tree??")));
        assert!(!is_flagged("a ?? b"));
        assert!(is_flagged("- ?? ask in class"));
        assert!(is_flagged("The proof\nno idea?? it was on slide 4"));
        assert!(!is_flagged("?? throw new Error();"));
        assert!(!is_flagged("```\nname\n  ?? other\n```"));
        assert!(!is_flagged("m = ?? kg"));
        assert!(!is_flagged("What is a heap? A tree."));
    }

    #[test]
    fn flags_a_mark_before_a_tag_or_inside_one() {
        for line in [
            "Krebs cycle ?? #bio/cell",
            "Krebs cycle ?? #café",
            "<mark>Krebs cycle ??</mark>",
            "<b>Krebs cycle??</b>",
            "Krebs cycle ??<br>",
            "~~Krebs cycle??~~",
            "Krebs cycle ?? ^a1b2c3",
            "Krebs cycle ?? #bio",
            "| Krebs cycle ?? | makes NADH |",
            "Krebs cycle | **makes NADH??** | matrix",
        ] {
            assert!(is_flagged(line), "{line}");
        }
        for line in [
            "a ?? b",
            "Krebs cycle ? #bio/cell",
            "x ?? <y>",
            "| a ?? b | why? |",
            "https://example.org/?q=??&x=1",
        ] {
            assert!(!is_flagged(line), "{line}");
        }
    }

    #[test]
    fn flags_a_double_question_before_punctuation() {
        let rows = [
            ("Krebs cycle ??.", true),
            ("Krebs cycle ??!", true),
            ("Krebs cycle ??:", true),
            ("Krebs cycle ??;", true),
            ("Krebs cycle??…", true),
            ("Krebs cycle (??).", true),
            ("\"Krebs cycle??\"", true),
            ("“Krebs cycle??”", true),
            ("Krebs cycle ???.", true),
            ("Krebs cycle ??", true),
            ("a ?? b.", false),
            ("Krebs cycle?.", false),
            ("let x = a ?? b;", false),
        ];
        for (line, weak) in rows {
            assert_eq!(is_flagged(line), weak, "{line}");
        }
    }

    #[test]
    fn indexes_a_markdown_folder() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::create_dir_all(dir.path().join("cs/.obsidian"))?;
        std::fs::write(dir.path().join("cs/graphs.md"), "BFS uses a queue")?;
        std::fs::write(dir.path().join("cs/.obsidian/x.md"), "ignored")?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        assert_eq!(index(&cfg, &db)?, 1);
        let hits = db.search("queue", None, 5)?;
        assert_eq!(hits[0].notebook, "cs/graphs");
        Ok(())
    }

    #[test]
    fn a_mind_map_is_a_notebook_of_its_own() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        std::fs::write(dir.path().join("Cells.md"), "Mitosis")?;
        let map = dir.path().join("Cells.canvas");
        let card = r#"{"nodes":[{"id":"a","type":"text","text":"Osmosis moves water"}]}"#;
        std::fs::write(&map, card)?;
        let db = Db::open_in_memory()?;
        index(&cfg, &db)?;
        let found = |word: &str| db.search(word, None, 5).unwrap();
        assert_eq!(found("osmosis")[0].notebook, "Cells.canvas");
        assert_eq!(found("mitosis")[0].notebook, "Cells");
        assert_eq!(lessons::find_notebook(&db, "cells.canvas")?, "Cells.canvas");

        // Half of it, while it is being saved, doesn't take the page away.
        std::fs::write(&map, &card[..30])?;
        index(&cfg, &db)?;
        assert_eq!(found("osmosis").len(), 1);
        Ok(())
    }

    #[test]
    fn a_photo_in_a_note_is_read_as_a_page_behind_it() -> Result<()> {
        use crate::typed::pictures::tests::png;
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let reader = model("a");
        let count = Cell::new(0);
        let read = |_: &[u8]| {
            count.set(count.get() + 1);
            Ok(match count.get() {
                2 => "<figure>Type: photo of a cat</figure>".to_string(),
                n => format!("reading {n}"),
            })
        };
        let index = || Job::new(&cfg, &db, &reader, &read).all().unwrap();
        let note = "# Osmosis\n![[board.png]]\n![[icon.png]]\n![[cat.png]]";
        std::fs::write(dir.path().join("Osmosis.md"), note)?;
        std::fs::write(dir.path().join("icon.png"), png(20, 20))?;
        index();
        assert_eq!(texts(&db, "Osmosis"), [note]);

        // The photos arrive after the note, which stays the same.
        let board = dir.path().join("attachments/board.png");
        std::fs::create_dir(board.parent().unwrap())?;
        std::fs::write(&board, png(400, 300))?;
        std::fs::write(dir.path().join("cat.png"), png(300, 300))?;
        let notes = with_their_files(&cfg, &db, [board.clone()])?;
        assert_eq!(notes, HashSet::from([dir.path().join("Osmosis.md")]));
        index();
        let all = [note, "reading 1", "[Picture without words]"];
        assert_eq!(texts(&db, "Osmosis"), all);
        // Nothing changed, so nothing is read again.
        assert_eq!((index(), count.get()), (0, 2));

        // Another photo with the same name, and one that is gone.
        std::fs::write(&board, png(500, 300))?;
        std::fs::remove_file(dir.path().join("cat.png"))?;
        index();
        assert_eq!(texts(&db, "Osmosis"), [note, "reading 3"]);
        assert_eq!((index(), count.get()), (0, 3));
        Ok(())
    }

    #[test]
    fn a_note_from_bear_has_its_own_name() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        for (file, name) in [
            ("Biology/Cells.textbundle/text.md", "Biology/Cells"),
            ("Dr. Who.TextBundle/text.markdown", "Dr. Who"),
            (
                "Cells.textbundle/assets/Slides.pdf",
                "Cells.textbundle/assets/Slides",
            ),
            ("Biology/text.md", "Biology/text"),
        ] {
            assert_eq!(notebook_name(&cfg, &dir.path().join(file)), name);
        }
        let bundle = dir.path().join("Biology/Cells.textbundle");
        std::fs::create_dir_all(&bundle)?;
        std::fs::write(bundle.join("text.md"), "# Cells\nMitosis has phases")?;
        let db = Db::open_in_memory()?;
        index(&cfg, &db)?;
        assert_eq!(db.notebooks()?[0].notebook, "Biology/Cells");
        Ok(())
    }

    #[test]
    fn a_folder_inside_another_one_is_read_once() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::create_dir(dir.path().join("Biology"))?;
        std::fs::write(dir.path().join("Biology/Cells.md"), "Mitosis")?;
        std::fs::write(dir.path().join("Plan.md"), "Exams in May")?;
        let mut cfg = test_cfg(dir.path());
        cfg.folders.push(dir.path().join("Biology"));
        let db = Db::open_in_memory()?;
        assert_eq!(changed_files(&cfg, &db)?.len(), 2);
        cfg.folders.reverse();
        assert_eq!(changed_files(&cfg, &db)?.len(), 2);
        Ok(())
    }

    #[test]
    fn templates_of_obsidian_are_not_notes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let vault = dir.path().join("Vault");
        let settings = vault.join(".obsidian/plugins/templater-obsidian");
        std::fs::create_dir_all(&settings)?;
        std::fs::create_dir_all(vault.join("Extra/Templates/Daily"))?;
        std::fs::create_dir_all(vault.join("Law/Contract templates"))?;
        for note in [
            "Extra/Templates/Daily/Lecture",
            "Extra/Real",
            "Law/Contract templates/Lease",
        ] {
            std::fs::write(vault.join(note).with_extension("md"), "energy")?;
        }
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let notebooks = || -> Result<Vec<String>> {
            index(&cfg, &db)?;
            let mut all: Vec<_> = db.notebooks()?.into_iter().map(|n| n.notebook).collect();
            all.sort();
            Ok(all)
        };
        let all = notebooks()?;
        assert_eq!(all.len(), 3);
        // Notes stay when the folder is the whole vault, or has another name.
        for folder in ["", "/", "Extra"] {
            let text = format!("{{\"folder\": \"{folder}\"}}");
            std::fs::write(vault.join(".obsidian/templates.json"), text)?;
            assert_eq!(notebooks()?, all, "{folder}");
        }
        std::fs::write(
            settings.join("data.json"),
            r#"{"templates_folder": "Extra/Templates"}"#,
        )?;
        let notes = ["Vault/Extra/Real", "Vault/Law/Contract templates/Lease"];
        assert_eq!(notebooks()?, notes);
        std::fs::remove_file(settings.join("data.json"))?;
        assert_eq!(notebooks()?, all);
        Ok(())
    }

    /// The library that takes text out of PDFs gives up on some that other programs open.
    #[test]
    fn one_odd_pdf_does_not_stop_the_others() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let pdf = std::fs::read("tests/fixtures/hello.pdf")?;
        let (from, to) = (b"/Encoding /WinAnsiEncoding", b"/Encoding/StandardEncoding");
        let at = pdf.windows(from.len()).position(|w| w == from).unwrap();
        let odd = [&pdf[..at], to, &pdf[at + from.len()..]].concat();
        std::fs::write(dir.path().join("odd.pdf"), odd)?;
        std::fs::write(dir.path().join("fine.md"), "photosynthesis")?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        index(&cfg, &db)?;
        assert_eq!(db.search("photosynthesis", None, 5)?.len(), 1);
        // Its text can't be taken out, so the page is read from its picture.
        let odd = &db.read_pages("odd", 1, 1)?[0];
        assert!(odd.handwritten && odd.image_path.is_some());
        Ok(())
    }

    /// Some PDFs show words, but don't say which letters they are.
    #[test]
    fn a_page_without_letters_in_its_text_is_read_from_its_picture() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Osmosis.pdf");
        std::fs::copy("tests/fixtures/no-letters.pdf", &path)?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        // What versions before 0.9 kept of it.
        let before = PageInput {
            notebook: "Osmosis",
            source_path: &path.to_string_lossy(),
            page: 1,
            text: "\0\u{1}\u{2} \0",
            image_path: None,
            flagged: false,
            handwritten: false,
            fingerprint: "",
        };
        let (size, modified) = stamp(&path).unwrap();
        let at = chrono::DateTime::from_timestamp_millis(modified).unwrap();
        db.upsert_page(&before, at)?;
        db.mark_file(&path.to_string_lossy(), size, modified, "")?;

        db.repair_pdf_text()?;
        index(&cfg, &db)?;
        let page = &db.read_pages("Osmosis", 1, 1)?[0];
        assert_eq!(page.text, "");
        assert!(page.handwritten && page.image_path.is_some());
        // Nobody wrote anything.
        assert!(db.study_times()?.iter().all(|(_, t)| *t == at));
        Ok(())
    }

    /// Slides someone wrote on in Preview, Acrobat or Edge.
    #[test]
    fn what_someone_adds_to_a_pdf_is_read() -> Result<()> {
        use lopdf::{Object, dictionary, text_string};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Slides.pdf");
        std::fs::copy("tests/fixtures/powers.pdf", &path)?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        index(&cfg, &db)?;
        let before = db.read_pages("Slides", 1, 1)?.remove(0);
        assert!(!before.handwritten);

        let mut doc = lopdf::Document::load(&path)?;
        let page = doc.get_pages()[&1];
        let mut notes: Vec<Object> = vec![
            dictionary! { "Subtype" => "FreeText", "Contents" => text_string("Krebs cycle!") }.into(),
            dictionary! { "Subtype" => "Text", "Contents" => text_string("On the exam ??") }.into(),
            // Acrobat can put the marked words here.
            dictionary! { "Subtype" => "Highlight", "Contents" => text_string(&one_line(&before.text)) }
                .into(),
        ];
        doc.get_dictionary_mut(page)?.set("Annots", notes.clone());
        doc.save(&path)?;
        index(&cfg, &db)?;
        let typed = db.read_pages("Slides", 1, 1)?.remove(0);
        let text = format!("{}\nKrebs cycle!\nComment: On the exam ??", before.text);
        assert_eq!(typed.text, text);
        assert!(!typed.handwritten);
        assert_eq!(db.weak_spots(3, 10)?.len(), 1);

        // Handwriting, which nothing in the file spells out.
        let stroke: Object = vec![10.into(), 10.into(), 30.into(), 40.into()].into();
        notes.push(
            dictionary! { "Subtype" => "Ink", "AP" => Object::Null, "InkList" => vec![stroke; 9] }
                .into(),
        );
        doc.get_dictionary_mut(page)?.set("Annots", notes);
        doc.save(&path)?;
        index(&cfg, &db)?;
        let inked = db.read_pages("Slides", 1, 1)?.remove(0);
        assert!(inked.handwritten && inked.image_path.is_some());
        assert_eq!(inked.text, text);
        assert!(extract(&cfg, &path, false)?.raw[0].unspelled);

        // A library from before gets the same without the file changing.
        db.conn.execute(
            "UPDATE pages SET text = ?1, handwritten = 0, hash = ''",
            [&before.text],
        )?;
        db.keep("pdf_comments", None)?;
        db.look_for_comments()?;
        assert!(db.kept("pdf_comments")?.is_some());
        index(&cfg, &db)?;
        assert_eq!(db.read_pages("Slides", 1, 1)?[0].text, text);
        assert_eq!(db.read_pages("Slides", 1, 9)?.len(), 1);
        Ok(())
    }

    #[test]
    fn hidden_text_is_a_second_opinion() {
        let own = "Most birds never leave the island.\nComment: why?";
        let read = "Most birds were[?] leave[?] the island.";
        let both = combine(&model("a"), own, true, "", read);
        assert_eq!(both, "Most birds never[?] leave the island.\nComment: why?");
        // Typed on the page, it is something else. And loose letters say nothing.
        let typed = combine(&model("a"), own, false, "", read);
        assert!(typed.starts_with(read));
        let loose = "Most birds n3v3r l e a v e th3 1sland 2Cytomolo = 6moColCosttSO";
        assert_eq!(combine(&model("a"), loose, true, "", read), read);
    }

    #[test]
    fn comments_stay_when_a_page_is_read() {
        let own = "short\nComment: ask ??";
        let read = combine(&model("a"), own, false, "", "what the page says");
        assert_eq!(read, "what the page says\nComment: ask ??");
        assert_eq!(with_comments(&read, own), read);
    }

    /// Chrome's PDF of a Hebrew page with English in it, and an Arabic one.
    #[test]
    fn text_from_the_right_comes_out_in_reading_order() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Cells.pdf");
        std::fs::copy("tests/fixtures/right-to-left.pdf", &path)?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        // What eru kept of it until now, letter by letter from left to right.
        let mut before = PageInput {
            notebook: "Cells",
            source_path: &path.to_string_lossy(),
            page: 1,
            text: ".(רפסב בותכ ךכ) םייחה תדיחי אוה אתה\n\n.וב רצונ ATP-ו תונרבממ 2  וב שי\n\nThe cell is called את in Hebrew.",
            image_path: None,
            flagged: false,
            handwritten: false,
            fingerprint: "",
        };
        let (size, modified) = stamp(&path).unwrap();
        let at = chrono::DateTime::from_timestamp_millis(modified).unwrap();
        db.upsert_page(&before, at)?;
        (before.page, before.text) = (
            2,
            ".(بﺎﺘﻜﻟا ﻲﻓ ءﺎﺟ ﺎﻤﻛ) ةﺎﻴﺤﻠﻟ ﺔﻴﺳﺎﺳﻷا ةﺪﺣﻮﻟا ﻲﻫ ﺔﻴﻠﺨﻟا\n\n.ﺎﻳﻼﺨﻟا ﻲﻓ ATP ءيﺰﺟ 36  ﺞﺘﻨﺗ",
        );
        db.upsert_page(&before, at)?;
        db.mark_file(&path.to_string_lossy(), size, modified, "")?;

        db.repair_pdf_text()?;
        let repaired = db.read_pages("Cells", 1, 2)?;
        assert_eq!(
            repaired[0].text,
            "התא הוא יחידת החיים (כך כתוב בספר).\n\nיש בו 2 ממברנות ו-ATP נוצר בו.\n\nThe cell is called תא in Hebrew."
        );
        assert_eq!(
            repaired[1].text,
            "الخلية هي الوحدة الأساسية للحياة (كما جاء في الكتاب).\n\nتنتج 36 جزيء ATP في الخلايا."
        );
        // Reading the file again finds the same, and nobody wrote anything.
        db.mark_file(&path.to_string_lossy(), 0, 0, "")?;
        index(&cfg, &db)?;
        assert_eq!(db.read_pages("Cells", 1, 2)?[0].text, repaired[0].text);
        assert!(db.study_times()?.iter().all(|(_, t)| *t == at));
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
                rough: true,
                hidden: String::new(),
                unspelled: false,
                image: Some(render::RenderedPage {
                    png: png.clone(),
                    path: dir.path().join("1.png"),
                }),
            }];
            let path = dir.path().join("a.pdf");
            let stamp = None;
            let (_, unread) = save(
                &Names::new(&cfg, []),
                &db,
                &reader,
                Extracted {
                    path,
                    raw,
                    stamp,
                    damaged: false,
                },
            )?;
            assert!(unread.is_none());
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
        index(&cfg, &db)?;
        assert_eq!(db.page_count()?, 4);

        std::fs::remove_file(notes.join("a.md"))?;
        std::fs::remove_dir_all(&usb)?;
        index(&cfg, &db)?;
        assert_eq!(db.page_count()?, 3);

        cfg.folders = vec![notes];
        forget_outside(&cfg, &db)?;
        assert_eq!(db.page_count()?, 1);
        Ok(())
    }

    /// A PDF with only drawn lines: one page per height, each a different picture.
    fn write_drawing(path: &Path, heights: &[i64]) -> Result<()> {
        let line = |h: &i64| format!("5 w 10 10 m 90 {h} l S");
        write_pages(path, heights.iter().map(line).collect())
    }

    fn write_page(path: &Path, strokes: &str) -> Result<()> {
        write_pages(path, vec![format!("1 w {strokes}")])
    }

    fn write_pages(path: &Path, drawings: Vec<String>) -> Result<()> {
        use lopdf::{Document, Object, Stream, dictionary};
        let mut doc = Document::with_version("1.5");
        let pages = doc.new_object_id();
        let kids: Vec<Object> = drawings
            .into_iter()
            .map(|drawing| {
                let content = doc.add_object(Stream::new(dictionary! {}, drawing.into_bytes()));
                doc.add_object(dictionary! {
                    "Type" => "Page", "Parent" => pages, "Contents" => content,
                    "Resources" => dictionary! { "Font" => dictionary! { "F" => dictionary! {
                        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
                    } } },
                    "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
                })
                .into()
            })
            .collect();
        let count = kids.len() as i64;
        doc.objects.insert(
            pages,
            dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }.into(),
        );
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", root);
        std::fs::create_dir_all(path.parent().unwrap())?;
        doc.save(path)?;
        Ok(())
    }

    fn set_age(path: &Path, minutes: u64) -> Result<()> {
        let file = std::fs::File::options().write(true).open(path)?;
        file.set_modified(SystemTime::now() - Duration::from_secs(minutes * 60))?;
        Ok(())
    }

    /// Never asked anything: the tests pass their own way to read.
    fn model(name: &str) -> Reader {
        Reader::Ollama {
            url: String::new(),
            model: name.into(),
        }
    }

    fn texts(db: &Db, notebook: &str) -> Vec<String> {
        let pages = db.read_pages(notebook, 1, 99).unwrap();
        pages.into_iter().map(|p| p.text).collect()
    }

    #[test]
    fn saves_first_reads_later_and_continues_after_a_stop() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let reader = model("a");
        write_drawing(&dir.path().join("bio/cells.pdf"), &[20, 50, 80])?;
        std::fs::write(dir.path().join("bio/plants.md"), "leaves")?;

        let count = Cell::new(0);
        let read = |_: &[u8]| {
            assert_eq!(db.page_count()?, 4, "everything is saved before reading");
            count.set(count.get() + 1);
            Ok(format!("reading {}", count.get()))
        };
        let stop = || count.get() == 1;
        let mut job = Job::new(&cfg, &db, &reader, &read);
        job.stop = &stop;
        assert_eq!(job.all()?, 4);
        assert_eq!(texts(&db, "bio/cells"), ["reading 1", "", ""]);

        assert_eq!(Job::new(&cfg, &db, &reader, &read).all()?, 0);
        assert_eq!(count.get(), 3, "the first page isn't read twice");
        assert_eq!(
            texts(&db, "bio/cells"),
            ["reading 1", "reading 2", "reading 3"]
        );
        assert_eq!(db.search("reading", None, 9)?.len(), 3);
        assert!(db.page_infos()?.iter().all(|p| p.revisions == 1));
        assert_eq!(Job::new(&cfg, &db, &reader, &read).all()?, 0);
        assert_eq!(count.get(), 3, "nothing is left to read");
        Ok(())
    }

    #[test]
    fn a_better_reader_replaces_the_text_only_when_it_is_done() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        write_drawing(&dir.path().join("cells.pdf"), &[20, 50])?;
        let rough = |_: &[u8]| Ok("cels".to_string());
        Job::new(&cfg, &db, &Reader::Windows, &rough).all()?;
        assert_eq!(texts(&db, "cells"), ["cels", "cels"]);
        let events = || db.sessions(Default::default(), 30).map(|s| s[0].started);
        let (before, times) = (events()?, db.study_times()?.len());

        // The better one fails on the second page, so that page keeps its text.
        let good = model("good");
        let calls = Cell::new(0);
        let read = |_: &[u8]| {
            assert!(texts(&db, "cells").contains(&"cels".to_string()));
            calls.set(calls.get() + 1);
            anyhow::ensure!(calls.get() != 2, "out of memory");
            Ok("cells".to_string())
        };
        Job::new(&cfg, &db, &good, &read).all()?;
        assert_eq!(texts(&db, "cells"), ["cells", "cels"]);
        // The rough reader leaves the good text alone, and the failed page is tried again.
        Job::new(&cfg, &db, &Reader::Windows, &rough).all()?;
        assert_eq!(texts(&db, "cells"), ["cells", "cels"]);
        Job::new(&cfg, &db, &good, &read).all()?;
        assert_eq!(texts(&db, "cells"), ["cells", "cells"]);
        assert_eq!(calls.get(), 3);

        assert!(db.page_infos()?.iter().all(|p| p.revisions == 1));
        assert_eq!((events()?, db.study_times()?.len()), (before, times));
        Ok(())
    }

    #[test]
    fn reads_what_matters_most_first_and_notices_changes() -> Result<()> {
        use crate::config::{Area, Emphasis};
        let dir = tempfile::tempdir()?;
        let mut cfg = test_cfg(dir.path());
        cfg.plan.areas = vec![Area {
            name: "Bio".into(),
            emphasis: Emphasis::Most,
            exam: None,
        }];
        let file = |name: &str| dir.path().join(name);
        write_drawing(&file("art/old.pdf"), &[10])?;
        write_drawing(&file("art/new.pdf"), &[20])?;
        write_drawing(&file("art/gone.pdf"), &[30])?;
        write_drawing(&file("bio/cells.pdf"), &[40, 50])?;
        set_age(&file("art/old.pdf"), 30)?;
        set_age(&file("art/new.pdf"), 20)?;
        set_age(&file("art/gone.pdf"), 40)?;
        set_age(&file("bio/cells.pdf"), 50)?;

        let db = Db::open_in_memory()?;
        let reader = model("a");
        let count = Cell::new(0);
        let read = |_: &[u8]| {
            count.set(count.get() + 1);
            if count.get() == 1 {
                std::fs::remove_file(file("art/gone.pdf"))?;
                write_drawing(&file("bio/late.pdf"), &[60])?;
            }
            Ok(format!("{}", count.get()))
        };
        let shown = RefCell::new(vec![]);
        let progress = |p: Progress| {
            if p.handwriting {
                shown.borrow_mut().push((p.done, p.total));
            }
        };
        let mut job = Job::new(&cfg, &db, &reader, &read);
        job.look_again = Duration::ZERO;
        job.progress = &progress;
        job.all()?;
        assert_eq!(texts(&db, "bio/cells"), ["1", "3"]);
        assert_eq!(texts(&db, "bio/late"), ["2"], "joins at its place");
        assert_eq!(texts(&db, "art/new"), ["4"]);
        assert_eq!(texts(&db, "art/old"), ["5"]);
        assert!(texts(&db, "art/gone").is_empty());
        assert_eq!(shown.borrow()[..2], [(0, 5), (1, 5)]);
        assert_eq!(shown.borrow().last(), Some(&(5, 5)));
        Ok(())
    }

    #[test]
    fn reads_opened_pages_first_then_pages_without_text() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        write_drawing(&dir.path().join("new.pdf"), &[10, 20, 30])?;
        let old = dir.path().join("old.pdf");
        write_drawing(&old, &[40, 50])?;
        set_age(&old, 60)?;
        let db = Db::open_in_memory()?;
        let rough = |_: &[u8]| Ok("a rough reading of a whole page".to_string());
        Job::new(&cfg, &db, &Reader::Windows, &rough).all()?;
        // One page of the older notebook has no text.
        db.conn_for_tests().execute(
            "UPDATE pages SET text = '' WHERE notebook = 'old' AND page = 2",
            [],
        )?;

        let reader = model("a");
        let count = Cell::new(0);
        let read = |_: &[u8]| {
            count.set(count.get() + 1);
            if count.get() == 1 {
                db.ask_for("new", 3)?;
            }
            Ok(count.get().to_string())
        };
        Job::new(&cfg, &db, &reader, &read).all()?;
        assert_eq!(texts(&db, "old"), ["5", "1"]);
        assert_eq!(texts(&db, "new"), ["3", "4", "2"]);
        Ok(())
    }

    const PROSE: &str = "Stalin goes back on the Atlantic treaties and began supporting communist \
                         groups across Easter Europe .";

    #[test]
    fn tells_prose_from_garbled_maths() {
        assert!(readable(PROSE));
        assert!(readable("Le café était fermé, d'après l'étudiant"));
        assert!(!readable(
            "a) Al .moAl-mA33A73gAlImolAICIs 3) 42.Al.A 16 1 Total-Reacts = Left ove rRout allI"
        ));
        assert!(!readable(
            "2 . 35 mo 2. (3Hy + 50 = 320 + 4H20 ) In t e = 36 b)"
        ));
        assert!(!readable("Unit 4"));
    }

    #[test]
    fn readable_pages_are_read_only_when_opened() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let reader = model("a");
        let raw = |n: usize, text: &str| {
            let png = format!("picture {n}").into_bytes();
            let path = dir.path().join(format!("{n}.png"));
            std::fs::write(&path, &png).unwrap();
            RawPage {
                text: text.into(),
                needs_reading: true,
                rough: true,
                hidden: String::new(),
                unspelled: false,
                image: Some(render::RenderedPage { png, path }),
            }
        };
        let path = dir.path().join("a.pdf");
        std::fs::write(&path, "x")?;
        let ex = Extracted {
            stamp: stamp(&path),
            raw: vec![
                raw(1, PROSE),
                raw(2, "2Cytomolo = 6moColCosttSO"),
                raw(3, PROSE),
            ],
            path,
            damaged: false,
        };
        let read = |_: &[u8]| Ok("a good reading".to_string());
        let (_, unread) = save(&Names::new(&cfg, []), &db, &reader, ex)?;
        let mut job = Job::new(&cfg, &db, &reader, &read);
        job.queue.extend(unread);
        job.read_handwriting()?;
        assert_eq!(texts(&db, "a"), [PROSE, "a good reading", PROSE]);
        // Nothing is left over that would have the file looked at again.
        db.forget_unread(&reader.id())?;
        let (size, modified) = stamp(&dir.path().join("a.pdf")).unwrap();
        let source = dir.path().join("a.pdf").to_string_lossy().to_string();
        assert!(db.file_unchanged(&source, size, modified)?);

        db.ask_for("a", 3)?;
        job.read_handwriting()?;
        assert_eq!(
            texts(&db, "a"),
            [PROSE, "a good reading", PROSE],
            "not asked yet"
        );
        job.asked = db.take_asked()?;
        job.read_handwriting()?;
        assert_eq!(texts(&db, "a"), [PROSE, "a good reading", "a good reading"]);
        db.ask_for("a", 3)?;
        assert!(db.take_asked()?.is_empty(), "it has been read");
        Ok(())
    }

    /// What Goodnotes makes of handwriting is hidden behind it. What is typed can be seen.
    #[test]
    fn what_was_read_takes_the_place_of_hidden_text() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let reader = model("a");
        let page = |mode: u8, height: u8, text: &str| {
            let line = |y: usize| format!("1 0 0 1 2 {y} Tm ({text}) Tj ");
            let lines: String = (1..9).map(|n| line(n * 10)).collect();
            format!("BT {mode} Tr /F 2 Tf {lines}ET 5 w 10 10 m 90 {height} l S")
        };
        let (odd, typed) = (
            "M0s7 b1rd5 l34v3 7h3 15l4nd 1n w1n73r",
            "Typed on this slide, not by hand",
        );
        let hidden = "nothing much in here";
        let drawings = vec![
            page(3, 50, odd),
            page(3, 60, "Puffins dig a hole for a single egg"),
            format!(
                "{} BT 3 Tr /F 2 Tf 5 95 Td ({hidden}) Tj ET",
                page(0, 70, typed)
            ),
        ];
        write_pages(&dir.path().join("a.pdf"), drawings)?;
        let read = |_: &[u8]| Ok("a good reading".to_string());
        let mut job = Job::new(&cfg, &db, &reader, &read);
        job.all()?;
        db.ask_for("a", 2)?;
        db.ask_for("a", 3)?;
        job.asked = db.take_asked()?;
        job.read_handwriting()?;
        let check = || {
            let texts = texts(&db, "a");
            assert_eq!(texts[..2], ["a good reading", "a good reading"]);
            let on_slide = texts[2].strip_prefix("a good reading\n").unwrap();
            assert!(on_slide.starts_with(typed) && on_slide.contains(hidden));
            // What only the note app read can still be found.
            let found = |words: &str| db.search(words, None, 9).unwrap();
            assert_eq!(found("puffins egg")[0].page, 2);
            assert_eq!(found("reading").len(), 3);
        };
        check();
        // The same when the file is looked at again.
        set_age(&dir.path().join("a.pdf"), 5)?;
        Job::new(&cfg, &db, &reader, &read).all()?;
        check();
        // An AI app or the student knows better than a note app.
        let hash: String = db.conn_for_tests().query_row(
            "SELECT substr(hash, 7, 12) FROM pages WHERE page = 1",
            [],
            |r| r.get(0),
        )?;
        let picture = db.picture("a", 1, &hash)?.unwrap();
        db.put_behind(&picture.source_path, 1, "heron")?;
        assert_eq!(db.search("heron", None, 9)?.len(), 1);
        db.store_ai_reading("app", "a", 1, &picture, "a good reading", false)?;
        assert!(db.search("heron", None, 9)?.is_empty());
        let (image, hash): (String, String) = db.conn_for_tests().query_row(
            "SELECT image_path, hash FROM pages WHERE page = 2",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        db.correct(&image, &hash, "a better reading", false)?;
        assert!(db.search("puffins", None, 9)?.is_empty());
        Ok(())
    }

    #[test]
    fn garbled_handwriting_on_typed_slides_is_read_without_being_opened() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let reader = model("a");
        let typed = |hidden: &str| {
            let line =
                |y: usize| format!("1 0 0 1 2 {y} Tm (Typed on this slide, not by hand) Tj ");
            let lines: String = (1..9).map(|n| line(n * 10)).collect();
            format!(
                "BT /F 2 Tf {lines}ET BT 3 Tr /F 2 Tf 5 95 Td ({hidden}) Tj ET 5 w 10 10 m 90 50 l S"
            )
        };
        let garbled = "M0s7 b1rd5 l34v3 7h3 15l4nd 1n w1n73r";
        let address = "id:10.99/4b-77x_2c.1/88-ff/0a0b0c";
        let pages = [
            garbled,
            "Puffins dig a hole for a single egg",
            address,
            address,
        ];
        write_pages(
            &dir.path().join("a.pdf"),
            pages.iter().map(|p| typed(p)).collect(),
        )?;
        let read = |_: &[u8]| Ok("a good reading".to_string());
        Job::new(&cfg, &db, &reader, &read).all()?;
        let is_read: Vec<bool> = texts(&db, "a")
            .iter()
            .map(|t| t.contains("a good reading"))
            .collect();
        assert_eq!(is_read, [true, false, false, false]);
        Ok(())
    }

    #[test]
    fn a_slow_reader_waits_until_the_computer_is_free() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let reader = model("a");
        write_drawing(&dir.path().join("cells.pdf"), &[20, 50])?;

        // The user is busy at first, then away, back in the middle of a page, and away again.
        let (asked, tried) = (Cell::new(0), Cell::new(0));
        let pace = || {
            asked.set(asked.get() + 1);
            if asked.get() < 3 {
                assert_eq!(
                    db.page_count().unwrap(),
                    2,
                    "notes are saved without waiting"
                );
                assert_eq!(tried.get(), 0);
                Pace::Wait
            } else {
                Pace::Away
            }
        };
        let read = |_: &[u8]| {
            tried.set(tried.get() + 1);
            if tried.get() == 1 {
                return Err(idle::Paused.into());
            }
            Ok(format!("reading {}", tried.get()))
        };
        let waited = Cell::new(0);
        let progress = |p: Progress| waited.set(waited.get() + usize::from(p.waiting));
        let mut job = Job::new(&cfg, &db, &reader, &read);
        job.pace = &pace;
        job.progress = &progress;
        job.nap = Duration::ZERO;
        job.all()?;
        assert_eq!(waited.get(), 2);
        assert_eq!(texts(&db, "cells"), ["reading 2", "reading 3"]);
        Ok(())
    }

    #[test]
    fn what_an_ai_app_read_stays() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let file = dir.path().join("cells.pdf");
        write_drawing(&file, &[20, 50])?;
        let read = |_: &[u8]| Ok("a guess".to_string());
        Job::new(&cfg, &db, &model("a"), &read).all()?;

        let id = db.picture_id("cells", 1)?.unwrap();
        let p = db.picture("cells", 1, &id)?.unwrap();
        db.store_ai_reading("Claude Desktop", "cells", 1, &p, "Mitosis", false)?;
        // Neither a new version of the file nor a better reader changes that.
        write_drawing(&file, &[20, 80])?;
        Job::new(&cfg, &db, &model("a"), &read).all()?;
        assert_eq!(texts(&db, "cells"), ["Mitosis", "a guess"]);
        write_drawing(&file, &[20, 80, 90])?;
        let better = |_: &[u8]| Ok("a better guess".to_string());
        Job::new(&cfg, &db, &model("b"), &better).all()?;
        assert_eq!(texts(&db, "cells")[0], "Mitosis");

        db.forget_ai_readings()?;
        Job::new(&cfg, &db, &model("b"), &better).all()?;
        assert_eq!(texts(&db, "cells"), ["a better guess"; 3]);
        Ok(())
    }

    #[test]
    fn what_the_student_corrected_stays() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let file = dir.path().join("cells.pdf");
        write_drawing(&file, &[20, 50])?;
        let read = |_: &[u8]| Ok("mitosls[?]".to_string());
        Job::new(&cfg, &db, &model("a"), &read).all()?;
        let picture = db.image_paths()?.swap_remove(0);
        let page = db.reading(&picture)?.unwrap();
        db.correct(&picture, &page.picture, "Mitosis", false)?;

        // Neither a new version of the file nor a better reader changes that.
        write_drawing(&file, &[20, 80])?;
        Job::new(&cfg, &db, &model("a"), &read).all()?;
        write_drawing(&file, &[20, 80, 90])?;
        let better = |_: &[u8]| Ok("a better guess".to_string());
        Job::new(&cfg, &db, &model("b"), &better).all()?;
        assert_eq!(texts(&db, "cells")[0], "Mitosis");
        assert_eq!(db.search("mitosis", None, 5)?.len(), 1);

        // The better reading comes once the correction is undone.
        let picture = db.image_paths()?.swap_remove(0);
        db.undo_correction(&picture, &is_flagged)?;
        Job::new(&cfg, &db, &model("b"), &better).all()?;
        assert_eq!(texts(&db, "cells"), ["a better guess"; 3]);

        // Writing more on the page has it read again, and the correction is still there.
        let picture = db.image_paths()?.swap_remove(0);
        let page = db.reading(&picture)?.unwrap();
        db.correct(&picture, &page.picture, "Mitosis", false)?;
        write_drawing(&file, &[25, 80, 90])?;
        Job::new(&cfg, &db, &model("b"), &better).all()?;
        assert_eq!(texts(&db, "cells")[0], "a better guess");
        let picture = db.image_paths()?.swap_remove(0);
        let page = db.reading(&picture)?.unwrap();
        assert_eq!(page.earlier.as_deref(), Some("Mitosis"));
        Ok(())
    }

    #[test]
    fn reads_only_what_was_added_below() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        let file = dir.path().join("cells.pdf");
        // Lines of writing on one page, each this far from the bottom.
        let write = |lines: &[i64]| {
            let strokes: Vec<String> = lines
                .iter()
                .map(|y| format!("10 {y} m 90 {y} l S"))
                .collect();
            write_page(&file, &strokes.join(" "))
        };
        let seen = Mutex::new(vec![]);
        let read = |png: &[u8]| {
            let writing = prep::prepare(png, prep::QWEN_SIZE)?;
            seen.lock().unwrap().push(writing.map_or(0, |w| w.height));
            Ok(format!(
                "living cells were read here {}",
                seen.lock().unwrap().len()
            ))
        };
        let read_all = |name: &str| Job::new(&cfg, &db, &model(name), &read).all();
        write(&[90, 70])?;
        read_all("a")?;
        assert_eq!(texts(&db, "cells"), ["living cells were read here 1"]);

        // Until the new line is read, the page can still be found.
        write(&[90, 70, 40])?;
        index(&cfg, &db)?;
        assert_eq!(texts(&db, "cells"), ["living cells were read here 1"]);
        read_all("a")?;
        assert_eq!(
            texts(&db, "cells"),
            ["living cells were read here 1\n\nliving cells were read here 2"]
        );
        write(&[90, 70, 40, 10])?;
        read_all("a")?;
        assert_eq!(
            texts(&db, "cells"),
            [
                "living cells were read here 1\n\nliving cells were read here 2\n\nliving cells were read here 3"
            ]
        );
        let heights = seen.lock().unwrap().clone();
        assert!(
            heights[1] < heights[0] && heights[2] < heights[0],
            "{heights:?}"
        );

        // Something was erased, and something was written in between: read it all again.
        write(&[90, 40, 10])?;
        read_all("a")?;
        assert_eq!(texts(&db, "cells"), ["living cells were read here 4"]);
        write(&[90, 60, 40, 10])?;
        read_all("a")?;
        assert_eq!(texts(&db, "cells"), ["living cells were read here 5"]);

        // What the student corrected isn't lost when they write on.
        write(&[90, 70])?;
        read_all("a")?;
        let picture = db.image_paths()?.swap_remove(0);
        let page = db.reading(&picture)?.unwrap();
        db.correct(
            &picture,
            &page.picture,
            "cells are living things here",
            false,
        )?;
        write(&[90, 70, 40])?;
        read_all("a")?;
        assert_eq!(
            texts(&db, "cells"),
            ["cells are living things here\n\nliving cells were read here 7"]
        );
        let picture = db.image_paths()?.swap_remove(0);
        assert_eq!(db.reading(&picture)?.unwrap().earlier, None);

        // A better reader doesn't build on what another one read.
        write(&[90, 70, 40, 10])?;
        read_all("b")?;
        assert_eq!(texts(&db, "cells"), ["living cells were read here 8"]);
        Ok(())
    }

    #[test]
    fn says_how_long_it_takes() {
        let p = |done, left: Option<u64>| {
            Progress {
                handwriting: true,
                done,
                total: 664,
                waiting: false,
                left: left.map(|m| Duration::from_secs(m * 60)),
            }
            .message()
        };
        assert_eq!(p(0, None), "Reading handwriting… page 1 of 664");
        assert_eq!(
            p(39, Some(190)),
            "Reading handwriting… page 40 of 664, about 3 hours left"
        );
        assert!(p(600, Some(23)).ends_with("about 25 minutes left"));
        assert!(p(660, Some(1)).ends_with("about a minute left"));
        assert!(p(600, Some(89)).ends_with("about an hour left"));
        assert!(p(600, Some(90)).ends_with("about 2 hours left"));
    }

    /// Every page's picture and how often it was changed, in page order.
    fn revisions(db: &Db) -> Vec<(i64, i64)> {
        let infos = db.page_infos().unwrap();
        infos.iter().map(|p| (p.page, p.revisions)).collect()
    }

    /// The day a notebook was studied, as how many days ago.
    fn studied(db: &Db, notebook: &str) -> Vec<i64> {
        let mut days: Vec<i64> = db
            .study_times()
            .unwrap()
            .into_iter()
            .filter(|(n, _)| n == notebook)
            .map(|(_, at)| (Utc::now() - at).num_days())
            .collect();
        days.sort_unstable();
        days.dedup();
        days
    }

    fn quiz(db: &Db, notebook: &str, page: i64) -> Result<()> {
        db.save_recall(&db::Recall {
            at: Utc::now(),
            app: "Claude".into(),
            notebook: notebook.into(),
            page: Some(page),
            topic: "waves".into(),
            confidence: 40,
            note: String::new(),
        })
    }

    #[test]
    fn a_file_that_eru_reads_better_was_not_studied() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Maths.pdf");
        std::fs::copy("tests/fixtures/powers.pdf", &path)?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        index(&cfg, &db)?;
        let better = texts(&db, "Maths");
        // As an older version left it: with other words, long before the file was saved last.
        let long_ago = (Utc::now() - chrono::Duration::days(30)).to_rfc3339();
        db.conn_for_tests().execute(
            "UPDATE pages SET text = 'x n i=1', hash = 'old', last_changed = ?1",
            [&long_ago],
        )?;
        db.conn_for_tests()
            .execute("UPDATE events SET at = ?1", [&long_ago])?;
        let before = revisions(&db);
        db.keep("pdf_comments", Some("yes"))?;
        index(&cfg, &db)?;
        assert_eq!(texts(&db, "Maths"), better);
        assert_eq!(revisions(&db), before);
        assert_eq!(studied(&db, "Maths"), [30]);
        // Once is enough.
        assert!(changed_files(&cfg, &db)?.is_empty());

        // A file that someone changed at the same time still counts.
        db.conn_for_tests()
            .execute("UPDATE pages SET text = 'x n i=1', hash = 'old'", [])?;
        db.keep("pdf_comments", Some("yes"))?;
        set_age(&path, 1)?;
        index(&cfg, &db)?;
        assert_eq!(studied(&db, "Maths"), [0, 30]);
        Ok(())
    }

    #[test]
    fn a_page_put_in_front_does_not_count_as_changing_the_others() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Maths.pdf");
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        write_drawing(&path, &[20, 30, 40, 50])?;
        set_age(&path, 60 * 24 * 10)?;
        assert_eq!(index(&cfg, &db)?, 4);
        quiz(&db, "Maths", 2)?;
        for (page, question) in [(1, "One?"), (2, "Two?")] {
            db.save_question("Maths", page, question, "Yes")?.unwrap();
        }
        let asked = |db: &Db| -> Vec<(i64, String)> {
            let cards = crate::practise::round(db, "Maths").unwrap().into_iter();
            cards.map(|c| (c.page, c.heading)).collect()
        };
        db.save_lesson(&db::SavedLesson {
            course: "Maths".into(),
            title: "Waves".into(),
            notebook: Some("Maths".into()),
            first_page: Some(1),
            last_page: Some(3),
            status: "learning".into(),
            ..Default::default()
        })?;
        let lesson = |db: &Db| {
            let l = db.saved_lessons().unwrap().remove(0);
            (l.first_page, l.last_page)
        };
        // A new first page, and the page that shows 40 is changed as well.
        write_drawing(&path, &[10, 20, 30, 45, 50])?;
        assert_eq!(index(&cfg, &db)?, 2);
        assert_eq!(revisions(&db), [(1, 1), (2, 1), (3, 1), (4, 2), (5, 1)]);
        assert_eq!(db.recalls()?[0].page, Some(3));
        assert_eq!(lesson(&db), (Some(2), Some(4)));
        assert_eq!(asked(&db), [(2, "One?".into()), (3, "Two?".into())]);
        // The page that shows 20 is taken out.
        write_drawing(&path, &[10, 30, 45, 50])?;
        assert_eq!(index(&cfg, &db)?, 0);
        assert_eq!(revisions(&db), [(1, 1), (2, 1), (3, 2), (4, 1)]);
        assert_eq!(db.recalls()?[0].page, Some(2));
        assert_eq!(lesson(&db), (Some(2), Some(3)));
        assert_eq!(asked(&db), [(2, "Two?".into())]);
        Ok(())
    }

    /// The settings have the courses to study, and their exams, by the name of the folder.
    #[test]
    fn a_renamed_course_stays_in_review() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        for (name, text) in [
            ("BIO/Cells", "Cells are the smallest things that live"),
            ("BIO/Osmosis", "Water moves to where there is more salt"),
            ("Art/Colours", "Red and green stand across from each other"),
        ] {
            let path = dir.path().join(format!("{name}.md"));
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(&path, text)?;
            set_age(&path, 60 * 24 * 10)?;
        }
        index(&cfg, &db)?;
        let lesson = |title: &str, notebook: Option<&str>| db::SavedLesson {
            course: "BIO".into(),
            title: title.into(),
            notebook: notebook.map(String::from),
            status: "planned".into(),
            ..Default::default()
        };
        db.save_lesson(&lesson("Membranes", Some("BIO/Osmosis")))?;
        db.save_lesson(&lesson("Next week", None))?;
        let today = Utc::now().date_naive();
        cfg.plan.areas = vec![crate::config::Area {
            name: "BIO".into(),
            emphasis: crate::config::Emphasis::Most,
            exam: Some(today + chrono::Duration::days(9)),
        }];
        let look = |cfg: &Config| -> Result<(String, Vec<String>)> {
            let courses = lessons::courses(&db, today)?;
            let o = review::overview(&db, &cfg.plan, &courses, Utc::now(), &Utc)?;
            let mut due: Vec<_> = o.due().iter().map(|i| i.notebook.clone()).collect();
            due.sort();
            Ok((o.exams.exams[0].area.clone(), due))
        };
        let expected = |course: &str| {
            let notebooks = ["Cells", "Osmosis"].map(|n| format!("{course}/{n}"));
            (course.to_string(), notebooks.to_vec())
        };
        assert_eq!(look(&cfg)?, expected("BIO"));
        // Where the lesson is that has no notes yet.
        let planned_in = || -> Result<String> {
            let all = db.saved_lessons()?.into_iter();
            Ok(all
                .filter(|l| l.title == "Next week")
                .map(|l| l.course)
                .collect())
        };
        // Twice, and then back to the first name.
        for (from, to) in [
            ("BIO", "Biology"),
            ("Biology", "Biology 12"),
            ("Biology 12", "BIO"),
        ] {
            std::fs::rename(dir.path().join(from), dir.path().join(to))?;
            index(&cfg, &db)?;
            assert_eq!(look(&cfg)?, expected(to));
            assert_eq!(planned_in()?, to);
        }
        // One note that moves doesn't take the course along.
        std::fs::rename(
            dir.path().join("BIO/Cells.md"),
            dir.path().join("Art/Cells.md"),
        )?;
        index(&cfg, &db)?;
        assert_eq!(look(&cfg)?, ("BIO".into(), vec!["BIO/Osmosis".into()]));
        // Neither does the last one, because Art was there already.
        std::fs::rename(
            dir.path().join("BIO/Osmosis.md"),
            dir.path().join("Art/Osmosis.md"),
        )?;
        index(&cfg, &db)?;
        assert_eq!(planned_in()?, "BIO");
        Ok(())
    }

    #[test]
    fn a_renamed_notebook_keeps_its_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let old = dir.path().join("Maths.pdf");
        let new = dir.path().join("Year 1/Calculus.pdf");
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        write_drawing(&old, &[20, 30, 40])?;
        set_age(&old, 60 * 24 * 10)?;
        index(&cfg, &db)?;
        write_drawing(&old, &[20, 30, 45])?;
        set_age(&old, 60 * 24 * 5)?;
        index(&cfg, &db)?;
        quiz(&db, "Maths", 3)?;
        db.mark_reviewed("Maths", Utc::now() - chrono::Duration::days(2))?;

        // The note app writes the file again under its new name.
        std::fs::remove_file(&old)?;
        write_drawing(&new, &[20, 30, 45])?;
        assert_eq!(index(&cfg, &db)?, 0);
        assert_eq!(db.page_count()?, 3);
        assert_eq!(studied(&db, "Year 1/Calculus"), [2, 5, 10]);
        assert_eq!(revisions(&db), [(1, 1), (2, 1), (3, 2)]);
        assert_eq!(db.recalls()?[0].notebook, "Year 1/Calculus");

        // This time eru sees the new file before the old one is gone.
        write_drawing(&old, &[20, 30, 45])?;
        index(&cfg, &db)?;
        std::fs::remove_file(&new)?;
        index(&cfg, &db)?;
        assert_eq!(studied(&db, "Maths"), [2, 5, 10]);
        assert_eq!(revisions(&db), [(1, 1), (2, 1), (3, 2)]);
        assert_eq!(db.recalls()?[0].notebook, "Maths");
        Ok(())
    }

    /// Typed pages, each with these two sentences.
    fn write_typed(path: &Path, pages: &[(&str, &str)]) -> Result<()> {
        let page = |(one, two): &(&str, &str)| {
            format!("BT /F 3 Tf 5 70 Td ({one}) Tj ET BT /F 3 Tf 5 40 Td ({two}) Tj ET")
        };
        write_pages(path, pages.iter().map(page).collect())
    }

    /// An eru from before read these files, and put the second sentence of each page first.
    fn read_by_older(db: &Db) -> Result<()> {
        let all: Vec<(i64, String)> = db
            .conn
            .prepare("SELECT id, text FROM pages")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, text) in all {
            let (one, two) = text.trim().split_once('\n').unwrap();
            let text = format!("{}\n{one}", two.trim());
            let hash = db::page_hash(&text, "", false);
            db.conn.execute(
                "UPDATE pages SET text = ?2, hash = ?3 WHERE id = ?1",
                rusqlite::params![id, text, hash],
            )?;
        }
        db.keep("pdf_comments", None)
    }

    const CELLS: [(&str, &str); 3] = [
        ("Mitochondria make energy", "Ribosomes build proteins"),
        ("Glucose crosses the membrane", "Sodium leaves the cell"),
        ("Enzymes lower the barrier", "Heat breaks their shape"),
    ];

    /// Someone put a page in front of a notebook and wrote another one again, and then eru was
    /// updated. The new version reads every page a little differently.
    #[test]
    fn a_notebook_that_changed_before_an_update_keeps_its_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Cells.pdf");
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        write_typed(&path, &CELLS)?;
        set_age(&path, 60 * 24 * 10)?;
        index(&cfg, &db)?;
        quiz(&db, "Cells", 2)?;
        read_by_older(&db)?;

        let cover = ("Biology notebook", "Autumn term");
        let again = ("Lipids store energy", "Hormones carry signals");
        write_typed(&path, &[cover, CELLS[0], CELLS[1], again])?;
        set_age(&path, 60 * 24 * 2)?;
        // Only the cover and the page that was written again.
        assert_eq!(index(&cfg, &db)?, 2);
        assert_eq!(revisions(&db), [(1, 1), (2, 1), (3, 1), (4, 2)]);
        assert_eq!(db.recalls()?[0].page, Some(3));
        let first = db.read_pages("Cells", 2, 2)?.remove(0);
        assert!(first.text.starts_with("Mitochondria"), "{}", first.text);
        assert!(!db.read_by_older_eru(&path.to_string_lossy())?);
        Ok(())
    }

    #[test]
    fn a_notebook_renamed_before_an_update_keeps_its_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let old = dir.path().join("Biology/Cells.pdf");
        let new = dir.path().join("Biology 2/Cells.pdf");
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        write_typed(&old, &CELLS)?;
        // Most of its pages are in a longer notebook too.
        let more = [("Light", "bends"), ("Waves", "add up"), ("Forces", "push")];
        let all = [&CELLS[..2], &more].concat();
        write_typed(&dir.path().join("All.pdf"), &all)?;
        set_age(&old, 60 * 24 * 10)?;
        index(&cfg, &db)?;
        quiz(&db, "Biology/Cells", 2)?;
        read_by_older(&db)?;

        std::fs::create_dir(new.parent().unwrap())?;
        std::fs::rename(&old, &new)?;
        assert_eq!(index(&cfg, &db)?, 0);
        assert_eq!(studied(&db, "Biology 2/Cells"), [10]);
        let score = db.recalls()?.remove(0);
        assert_eq!((&*score.notebook, score.page), ("Biology 2/Cells", Some(2)));
        assert_eq!(db.page_count()?, 8);
        Ok(())
    }

    #[test]
    fn two_lectures_with_one_name_are_two_notebooks() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut cfg = test_cfg(&dir.path().join("Biology"));
        cfg.folders.push(dir.path().join("Chemistry"));
        let (one, two) = (cfg.folders[0].clone(), cfg.folders[1].clone());
        let db = Db::open_in_memory()?;
        let names = |db: &Db| -> Vec<(String, i64)> {
            let all = db.notebooks().unwrap().into_iter();
            let mut all: Vec<_> = all.map(|n| (n.notebook, n.pages)).collect();
            all.sort();
            all
        };
        write_drawing(&one.join("Lecture 1.pdf"), &[20, 30])?;
        index(&cfg, &db)?;
        assert_eq!(names(&db), [("Lecture 1".into(), 2)]);
        quiz(&db, "Lecture 1", 2)?;

        // The other one arrives: both get a longer name, and the score goes with its page.
        write_drawing(&two.join("Lecture 1.pdf"), &[40, 50, 60])?;
        index(&cfg, &db)?;
        let both = [
            ("Biology/Lecture 1".to_string(), 2),
            ("Chemistry/Lecture 1".to_string(), 3),
        ];
        assert_eq!(names(&db), both);
        assert_eq!(db.recalls()?[0].notebook, "Biology/Lecture 1");
        // The same for a typed note that a PDF takes the name from.
        std::fs::write(two.join("Acids.md"), "Acids give away protons")?;
        index(&cfg, &db)?;
        quiz(&db, "Acids", 1)?;
        write_drawing(&two.join("Acids.pdf"), &[70])?;
        index(&cfg, &db)?;
        assert!(db.recalls()?.iter().any(|r| r.notebook == "Acids.md"));
        std::fs::remove_file(two.join("Acids.md"))?;
        std::fs::remove_file(two.join("Acids.pdf"))?;
        index(&cfg, &db)?;
        assert_eq!(names(&db), both);

        // Without the first one, the other has its short name again.
        std::fs::remove_file(one.join("Lecture 1.pdf"))?;
        write_drawing(&one.join("Else.pdf"), &[10])?;
        index(&cfg, &db)?;
        let left = [("Else".to_string(), 1), ("Lecture 1".to_string(), 3)];
        assert_eq!(names(&db), left);
        Ok(())
    }

    #[test]
    fn a_notebook_stays_whole_when_the_folder_around_it_is_chosen() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Biology/Cells.pdf");
        let mut cfg = test_cfg(&dir.path().join("Biology"));
        let db = Db::open_in_memory()?;
        write_drawing(&path, &[20, 30, 40])?;
        set_age(&path, 60 * 24 * 10)?;
        index(&cfg, &db)?;
        quiz(&db, "Cells", 3)?;
        db.mark_reviewed("Cells", Utc::now() - chrono::Duration::days(2))?;

        // A folder with the same name inside it, so that one name goes to another notebook.
        let inner = dir.path().join("Biology/Biology/Cells.pdf");
        write_drawing(&inner, &[50])?;
        index(&cfg, &db)?;
        db.mark_reviewed("Biology/Cells", Utc::now())?;

        cfg.folders = vec![dir.path().to_path_buf()];
        index(&cfg, &db)?;
        assert_eq!(studied(&db, "Biology/Biology/Cells"), [0]);
        std::fs::remove_file(&inner)?;
        index(&cfg, &db)?;
        let names = |db: &Db| -> Result<Vec<(String, i64)>> {
            let all = db.notebooks()?.into_iter();
            Ok(all.map(|n| (n.notebook, n.pages)).collect())
        };
        assert_eq!(names(&db)?, [("Biology/Cells".into(), 3)]);
        assert_eq!(studied(&db, "Biology/Cells"), [2, 10]);
        assert_eq!(db.recalls()?[0].notebook, "Biology/Cells");

        // Also when an older version already broke it in two.
        db.conn_for_tests()
            .execute("UPDATE pages SET notebook = 'Cells' WHERE page != 2", [])?;
        db.conn_for_tests()
            .execute("UPDATE recalls SET notebook = 'Cells'", [])?;
        index(&cfg, &db)?;
        assert_eq!(names(&db)?, [("Biology/Cells".into(), 3)]);
        assert_eq!(db.recalls()?[0].notebook, "Biology/Cells");
        Ok(())
    }

    #[test]
    fn follows_a_folder_that_is_moved() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let notes = dir.path().join("notes");
        let cfg = Config {
            folders: vec![notes.clone()],
            data_dir: dir.path().join("data"),
            ..test_cfg(dir.path())
        };
        let db = Db::open_in_memory()?;
        std::fs::create_dir_all(notes.join("CS 201"))?;
        std::fs::write(notes.join("CS 201/Trees.md"), "Red-black trees")?;
        std::fs::write(notes.join("Todo.md"), "Buy a pen")?;
        let index = |names: &[&str]| -> Result<Vec<String>> {
            let paths = names.iter().map(|n| notes.join(n));
            index_files(&cfg, &db, &Reader::None, settings_time(), paths)?;
            let mut names: Vec<_> = db.notebooks()?.into_iter().map(|n| n.notebook).collect();
            names.sort();
            Ok(names)
        };
        // Only the folder is reported, not what is in it.
        assert_eq!(index(&["CS 201", "Todo.md"])?, ["CS 201/Trees", "Todo"]);
        std::fs::rename(notes.join("CS 201"), notes.join("CS 202"))?;
        assert_eq!(index(&["CS 201", "CS 202"])?, ["CS 202/Trees", "Todo"]);
        // Another folder takes its name right away.
        std::fs::rename(notes.join("CS 202"), dir.path().join("out"))?;
        std::fs::create_dir(notes.join("CS 202"))?;
        std::fs::write(notes.join("CS 202/Sets.md"), "Unions")?;
        assert_eq!(index(&["CS 202"])?, ["CS 202/Sets", "Todo"]);
        std::fs::remove_dir_all(notes.join("CS 202"))?;
        assert_eq!(index(&["CS 202"])?, ["Todo"]);
        // The drive went away, which looks the same.
        std::fs::remove_file(notes.join("Todo.md"))?;
        assert_eq!(index(&["Somewhere"])?, ["Todo"]);
        Ok(())
    }

    /// Some systems report every file on a drive that is taken out as deleted.
    #[test]
    fn a_drive_that_goes_away_does_not_delete_its_notes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let notes = dir.path().join("notes");
        let cfg = Config {
            folders: vec![notes.clone()],
            data_dir: dir.path().join("data"),
            ..test_cfg(dir.path())
        };
        let db = Db::open_in_memory()?;
        std::fs::create_dir_all(&notes)?;
        let files = [notes.join("Trees.md"), notes.join("Graphs.md")];
        for file in &files {
            std::fs::write(file, "Red-black trees")?;
        }
        let index = || index_files(&cfg, &db, &Reader::None, settings_time(), files.clone());
        index()?;
        assert_eq!(db.page_count()?, 2);
        let away = dir.path().join("away");
        std::fs::rename(&notes, &away)?;
        index()?;
        assert_eq!(db.page_count()?, 2);
        // It is back, and now the student deletes one note and then the last one.
        std::fs::rename(&away, &notes)?;
        std::fs::remove_file(&files[0])?;
        index()?;
        assert_eq!(db.page_count()?, 1);
        std::fs::remove_file(&files[1])?;
        index()?;
        assert_eq!(db.page_count()?, 0);
        Ok(())
    }

    #[test]
    fn leaves_out_folders_of_programs_and_the_recycle_bin() {
        let root = Path::new("/notes/node_modules");
        let hidden = |p: &str| is_hidden(&root.join(p), root);
        assert!(hidden("Website/node_modules/marked/README.md"));
        assert!(hidden("$Recycle.Bin/S-1-5/$R1.pdf") && hidden("#recycle/Bio.pdf"));
        assert!(!hidden("node_modules.md") && !hidden("Website/README.md"));
    }

    #[test]
    fn leaves_out_old_versions_that_logseq_keeps() {
        let root = Path::new("/notes");
        let hidden = |p: &str| is_hidden(&root.join(p), root);
        assert!(hidden("logseq/bak/pages/Ethics/2026-12-18.md"));
        assert!(hidden("Graph/logseq/version-files/local/a.md"));
        assert!(!hidden("pages/logseq.md") && !hidden("Graph/pages/bak/a.md"));
    }

    #[test]
    fn another_notebook_does_not_get_the_history_of_a_deleted_one() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        // All three begin with the same empty page.
        for (name, last) in [("Maths", 20), ("Art", 30)] {
            let path = dir.path().join(name).with_extension("pdf");
            write_drawing(&path, &[10, last])?;
            set_age(&path, 60 * 24 * 10)?;
        }
        index(&cfg, &db)?;
        quiz(&db, "Maths", 2)?;
        std::fs::remove_file(dir.path().join("Maths.pdf"))?;
        write_drawing(&dir.path().join("Physics.pdf"), &[10, 50, 60])?;
        assert_eq!(index(&cfg, &db)?, 3);
        assert_eq!(studied(&db, "Physics"), [0]);
        assert_eq!(studied(&db, "Art"), [10]);
        // The scores wait, in case the deleted one comes back.
        assert!(db.recalls()?.is_empty());
        Ok(())
    }

    /// Notepad and other Windows programs used to save text this way, and some still do.
    #[test]
    fn reads_text_files_from_older_windows_programs() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let files: [(&str, &[u8], &str); 3] = [
            ("ansi", b"Caf\xe9 \x96 25 \xb0C", "Café – 25 °C"),
            ("utf16", b"\xff\xfeC\0a\0f\0\xe9\0", "Café"),
            ("utf8", b"\xef\xbb\xbf# Caf\xc3\xa9", "# Café"),
        ];
        for (name, bytes, _) in files {
            std::fs::write(dir.path().join(name).with_extension("txt"), bytes)?;
        }
        let db = Db::open_in_memory()?;
        index(&test_cfg(dir.path()), &db)?;
        for (name, _, text) in files {
            assert_eq!(texts(&db, name), [text]);
        }
        Ok(())
    }

    /// A backup that is only half there for a moment must not take the pages with it.
    #[test]
    fn word_and_powerpoint_files_are_notes_too() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Lecture 3.docx");
        let words = |t: &str| [office::tests::word(&format!("<w:p><w:t>{t}</w:t></w:p>"))];
        office::tests::write(&path, &words("Osmosis"))?;
        // The same lecture with the student's writing on it, and what Word keeps next to it.
        std::fs::write(dir.path().join("Lecture 3.txt"), "Mine")?;
        std::fs::write(dir.path().join("~$Lecture 3.docx"), "someone")?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        assert_eq!(index(&cfg, &db)?, 2);
        assert_eq!(texts(&db, "Lecture 3.docx"), ["Osmosis"]);
        assert_eq!(texts(&db, "Lecture 3"), ["Mine"]);

        // Half of it, while a cloud drive is still busy.
        let whole = std::fs::read(&path)?;
        std::fs::write(&path, &whole[..whole.len() / 2])?;
        assert_eq!(index(&cfg, &db)?, 0);
        assert_eq!(texts(&db, "Lecture 3.docx"), ["Osmosis"]);
        office::tests::write(&path, &words("Osmosis and diffusion"))?;
        assert_eq!(index(&cfg, &db)?, 1);
        assert_eq!(texts(&db, "Lecture 3.docx"), ["Osmosis and diffusion"]);
        Ok(())
    }

    #[test]
    fn a_damaged_pdf_keeps_the_pages_it_had() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Maths.pdf");
        write_drawing(&path, &[10, 20, 30])?;
        set_age(&path, 60 * 24 * 10)?;
        let whole = std::fs::read(&path)?;
        let cfg = test_cfg(dir.path());
        let db = Db::open_in_memory()?;
        assert_eq!(index(&cfg, &db)?, 3);
        std::fs::write(&path, &whole[..whole.len() / 2])?;
        assert_eq!(index(&cfg, &db)?, 0);
        assert_eq!(texts(&db, "Maths").len(), 3);
        // Whole again: nothing was studied in between, so nothing counts as changed.
        std::fs::write(&path, &whole)?;
        assert_eq!(index(&cfg, &db)?, 0);
        // Pages that were really taken out do go.
        write_drawing(&path, &[10, 20])?;
        index(&cfg, &db)?;
        assert_eq!(texts(&db, "Maths").len(), 2);
        Ok(())
    }

    #[test]
    fn pictures_go_with_their_pages() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = test_cfg(dir.path());
        let (maths, art) = (dir.path().join("Maths.pdf"), dir.path().join("Art.pdf"));
        let db = Db::open_in_memory()?;
        let pictures = || {
            walkdir::WalkDir::new(cfg.images_dir())
                .into_iter()
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|e| e == "png"))
                .count()
        };
        write_drawing(&maths, &[10, 20, 30])?;
        write_drawing(&art, &[40, 50])?;
        index(&cfg, &db)?;
        index(&cfg, &db)?;
        assert_eq!(pictures(), 5);
        write_drawing(&maths, &[10])?;
        std::fs::remove_file(&art)?;
        index(&cfg, &db)?;
        index(&cfg, &db)?;
        assert_eq!(pictures(), 1);
        let left = db.image_paths()?;
        assert!(left.len() == 1 && Path::new(&left[0]).exists());
        assert_eq!(std::fs::read_dir(cfg.images_dir())?.count(), 1);
        Ok(())
    }
}
