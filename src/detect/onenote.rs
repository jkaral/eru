//! Notes from OneNote. Its desktop apps save a backup of every notebook on this computer by
//! themselves, and older notebooks can be on this computer in the first place. Pages with only
//! typed text become Markdown files; those with ink or pictures become PDF files, which eru reads
//! like the ones from other note apps. It only ever reads from OneNote.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, anyhow};
use onenote_parser::Parser;
use onenote_parser::contents::{
    Content, EmbeddedObject, Image, Ink, InkStroke, OutlineElement, OutlineItem, ParagraphStyling,
    RichText, Table,
};
use onenote_parser::page::{Page, PageContent};
use tracing::warn;
use typed_path::TypedPath;

use super::Found;
use super::copy::{self, Copy, Note, attached, file_name};
use super::sheet::{self, Mark, Picture, Stroke};
use crate::config::Config;
use crate::ingest::from_the_disk;
use crate::{office, pdftext::has_steps};

pub const APP: &str = "onenote";

/// Raise this when pages come out differently, so that they are all made again.
const VERSION: u32 = 2;
/// Behind the state: when to look again, because the disk or the cloud didn't give a section.
const AGAIN: &str = "\nagain at ";
/// Seconds until then. Every section is read again, so not too often.
const TRY_AGAIN: u64 = 30 * 60;
/// OneNote measures places on a page in half inches, and ink in hundredths of a millimetre.
const HALF_INCH: f32 = 36.0;
const INK: f32 = 72.0 / 2540.0;
/// How far a list goes to the right for each level.
const INDENT: f32 = 27.0;
const TEXT_SIZE: f32 = 11.0;
/// OneNote's own width for a new block of text.
const TEXT_WIDTH: f32 = 468.0;

/// One section, which OneNote keeps in a file of its own.
#[derive(Debug, Clone, PartialEq)]
struct Section {
    file: PathBuf,
    /// The notebook, the section groups and the section's name.
    place: PathBuf,
    changed: SystemTime,
    size: u64,
}

/// The backups of OneNote on Windows and on a Mac. `None` on a computer without them.
fn backups(home: &Path) -> Vec<PathBuf> {
    let versions = |dir: PathBuf| -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return vec![];
        };
        let all = entries.flatten().map(|e| e.path().join("Backup"));
        all.filter(|p| p.is_dir()).collect()
    };
    let mut found = versions(home.join("AppData/Local/Microsoft/OneNote"));
    found.extend(versions(home.join(
        "Library/Containers/com.microsoft.onenote.mac/Data/Library/Application Support/Microsoft User Data/OneNote",
    )));
    found
}

/// Notebooks that were made on this computer: folders in Documents with OneNote's list of sections.
fn local(home: &Path) -> Vec<PathBuf> {
    let has_list = |dir: &Path| {
        std::fs::read_dir(dir).is_ok_and(|files| {
            files
                .flatten()
                .any(|f| f.path().extension().is_some_and(|e| e == "onetoc2"))
        })
    };
    // The name of the folder in between depends on the language.
    let mut all = walkdir::WalkDir::new(home.join("Documents"))
        .min_depth(1)
        .max_depth(2)
        .into_iter();
    let mut found = vec![];
    while let Some(entry) = all.next() {
        let Ok(entry) = entry else { continue };
        if entry.file_type().is_dir() && has_list(entry.path()) {
            // Its section groups and its bin have a list too, and are no notebooks.
            all.skip_current_dir();
            found.push(entry.into_path());
        }
    }
    found
}

/// The newest file of every section.
fn sections(home: &Path) -> Vec<Section> {
    let mut newest: BTreeMap<String, Section> = BTreeMap::new();
    let mut add = |root: &Path, below: &Path, is_backup: bool, taken: &[String]| {
        for entry in walkdir::WalkDir::new(root)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let Ok(meta) = entry.metadata() else { continue };
            // Pages the user threw away are in a folder of their own.
            if !meta.is_file()
                || path.extension().is_none_or(|e| e != "one")
                || rel.iter().any(|p| p == "OneNote_RecycleBin")
            {
                continue;
            }
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let name = if is_backup {
                without_date(&stem)
            } else {
                &stem
            };
            let folder = rel.parent().unwrap_or(Path::new(""));
            let mut place: PathBuf = below.iter().collect();
            place.extend(folder.iter().map(|f| file_name(&f.to_string_lossy())));
            // A notebook that is here itself is newer than its backup.
            let notebook = place
                .iter()
                .next()
                .map(|n| n.to_string_lossy().to_lowercase());
            if notebook.is_some_and(|n| taken.contains(&n)) {
                continue;
            }
            place.push(file_name(name));
            let changed = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let key = place.to_string_lossy().to_lowercase();
            if newest.get(&key).is_none_or(|old| old.changed < changed) {
                newest.insert(
                    key,
                    Section {
                        file: path.to_path_buf(),
                        place,
                        changed,
                        size: meta.len(),
                    },
                );
            }
        }
    };
    let mut here = vec![];
    for notebook in local(home) {
        let name = file_name(&notebook.file_name().unwrap_or_default().to_string_lossy());
        add(&notebook, &name, false, &[]);
        here.push(name.to_string_lossy().to_lowercase());
    }
    for root in backups(home) {
        add(&root, Path::new(""), true, &here);
    }
    newest.into_values().collect()
}

/// Backups are called "Lectures (On 12-20-2026)", in the language and the order of the computer.
fn without_date(name: &str) -> &str {
    let Some((before, date)) = name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")) else {
        return name;
    };
    let digits = date.chars().filter(char::is_ascii_digit).count();
    let numbers = date
        .split(|c: char| !c.is_ascii_digit())
        .filter(|n| !n.is_empty())
        .count();
    if numbers == 3 && digits >= 4 {
        before
    } else {
        name
    }
}

/// Offer OneNote's notes when there are any on this computer.
pub fn find(home: &Path, data_dir: &Path) -> Option<Found> {
    if sections(home).is_empty() {
        return None;
    }
    copy::offer(data_dir, APP, "OneNote")
}

/// Bring eru's copy up to date, or remove it when the user removed the folder. Returns how many
/// files changed.
pub fn sync(cfg: &Config) -> Result<usize> {
    let root = copy::root(&cfg.data_dir, APP);
    if !root.is_dir() {
        return Ok(0);
    }
    let seen = cfg.data_dir.join("onenote-state.txt");
    if !copy::is_added(cfg, APP) {
        let _ = std::fs::remove_file(&seen);
        return Ok(Copy::new(&root).finish());
    }
    let home = directories::BaseDirs::new().context("no home folder")?;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?;
    update(&root, &seen, &sections(home.home_dir()), now.as_secs())
}

/// Copy the sections if any changed since the state in `seen`. `now` is in seconds.
fn update(root: &Path, seen: &Path, sections: &[Section], now: u64) -> Result<usize> {
    // Reading a notebook takes a while, so only when something changed. When there is nothing at
    // all, a drive may be missing, and the copy stays.
    let state = format!("{VERSION} {sections:?}");
    let old = std::fs::read_to_string(seen).unwrap_or_default();
    let done = match old
        .strip_prefix(&state)
        .map(|rest| rest.strip_prefix(AGAIN))
    {
        Some(Some(at)) => at.parse().is_ok_and(|at: u64| now < at),
        Some(None) => old == state,
        None => false,
    };
    if sections.is_empty() || done {
        return Ok(0);
    }
    let (changed, all) = copy(root, sections);
    let again = if all {
        String::new()
    } else {
        format!("{AGAIN}{}", now + TRY_AGAIN)
    };
    std::fs::write(seen, state + &again)?;
    Ok(changed)
}

/// Returns how many files changed, and whether the disk gave every section.
fn copy(root: &Path, sections: &[Section]) -> (usize, bool) {
    let mut copy = Copy::new(root);
    let mut all = true;
    for s in sections {
        // The library reads a format that is only partly described, so a file can surprise it.
        let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(s, &mut copy)))
            .unwrap_or_else(|_| Err(anyhow!("this section is damaged or unusual")));
        if let Err(e) = read {
            // For example a section with a password.
            warn!(section = %s.place.display(), error = %e, "could not read a section of OneNote");
            copy.leave(s.place.clone());
            all &= !from_the_disk(&e);
        }
    }
    (copy.finish(), all)
}

fn read(s: &Section, copy: &mut Copy) -> Result<()> {
    let data = std::fs::read(&s.file)?;
    let name = s.file.to_string_lossy();
    let section = Parser::new().parse_section_buffer(&data, TypedPath::derive(name.as_ref()))?;
    for page in section
        .page_series()
        .iter()
        .flat_map(|series| series.pages())
    {
        let title = title(page);
        let changed: SystemTime =
            std::time::Duration::try_from(page.updated_time() - time::UtcDateTime::UNIX_EPOCH)
                .map_or(s.changed, |d| SystemTime::UNIX_EPOCH + d);
        let mut put = |title: &str, extension, content| {
            copy.put(&Note {
                folder: s.place.clone(),
                title: title.into(),
                extension,
                content,
                changed,
            });
        };
        let drawn = needs_drawing(page);
        let mut writer = Writer::default();
        if drawn {
            let mut canvas = Canvas::default();
            canvas.page(page, &title);
            if !canvas.marks.is_empty() {
                put(&title, "pdf", sheet::draw(&canvas.marks)?);
            }
            writer.page(page);
        } else {
            writer.page(page);
            // A page nobody wrote on yet.
            if !writer.text.trim().is_empty() || page.title_text().is_some() {
                let text = format!("# {title}\n\n{}\n", writer.text.trim());
                put(&title, "md", text.into_bytes());
            }
        }
        // Slides and handouts that were attached to the page.
        for (name, extension, content) in writer.files {
            put(&format!("{title}, {name}"), extension, content);
        }
    }
    Ok(())
}

fn title(page: &Page) -> String {
    let mut first = Writer::default();
    let title = page.title_text().map(clean).unwrap_or_default();
    if !title.trim().is_empty() {
        return title.trim().to_string();
    }
    // OneNote shows the first words of a page without a title.
    first.page(page);
    let line = first.text.lines().find(|l| !l.trim().is_empty());
    line.map_or("Untitled page".into(), |l| {
        l.trim_start_matches(['#', '-', ' ', '|'])
            .trim()
            .to_string()
    })
}

/// Pages with ink or pictures have to be looked at, not only their words.
fn needs_drawing(page: &Page) -> bool {
    fn items(list: &[OutlineItem]) -> bool {
        list.iter().any(|i| match i {
            OutlineItem::Group(g) => items(g.outlines()),
            OutlineItem::Element(e) => element(e),
        })
    }
    fn element(e: &OutlineElement) -> bool {
        e.contents().iter().any(|c| match c {
            Content::Ink(_) | Content::Image(_) => true,
            Content::RichText(t) => !t.embedded_objects().is_empty(),
            Content::Table(t) => cells(t).any(element),
            _ => false,
        }) || items(e.children())
    }
    page.contents().iter().any(|c| match c {
        PageContent::Ink(_) | PageContent::Image(_) => true,
        PageContent::Outline(o) => items(o.items()),
        _ => false,
    })
}

fn cells(t: &Table) -> impl Iterator<Item = &OutlineElement> {
    t.contents()
        .iter()
        .flat_map(|row| row.contents())
        .flat_map(|cell| cell.contents())
}

/// The text of a paragraph, with a sign for what stands above or below the line. 10²³ isn't 1023.
fn with_powers(t: &RichText) -> String {
    let small = |f: &ParagraphStyling| match (f.superscript(), f.subscript()) {
        (true, _) => Some('^'),
        (_, true) => Some('_'),
        _ => None,
    };
    let small = t.text_run_formatting().iter().map(small);
    let length = t.text().encode_utf16().count();
    let ends = t.text_run_indices().iter().map(|end| *end as usize);
    marked(t.text(), ends.chain([length]).zip(small))
}

/// `runs` says for each part of the text where it ends, in UTF-16, and the sign for small letters.
fn marked(text: &str, runs: impl Iterator<Item = (usize, Option<char>)>) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut rest, mut at, mut before) = (text, 0, None);
    for (end, small) in runs {
        let mut bytes = 0;
        for c in rest.chars() {
            if at >= end {
                break;
            }
            at += c.len_utf16();
            bytes += c.len_utf8();
        }
        let (part, behind) = rest.split_at(bytes);
        let words = part.trim_end();
        let needs = |sign: &char| match sign {
            '^' => office::is_power(words.trim()),
            _ => office::is_index(words) || office::is_base(&out, words),
        };
        match small.filter(|s| before != Some(*s) && needs(s)) {
            Some(sign) if has_steps(words) => {
                out += &format!("{sign}({words}){}", &part[words.len()..]);
            }
            Some(sign) => {
                out += &format!("{sign}{part}");
                // "log_2 8" and "log_28" are two things.
                if sign == '_' && behind.starts_with(char::is_alphanumeric) {
                    out.push(' ');
                }
            }
            None => out += part,
        }
        (rest, before) = (behind, small);
    }
    out + rest
}

/// The words of a paragraph. Links have their address in front, hidden behind a mark, and maths
/// uses letters that nobody can type into a search box.
fn clean(text: &str) -> String {
    const LINK: &str = "\u{fddf}HYPERLINK \"";
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(LINK) {
        out += before;
        rest = after.split_once('"').map_or("", |(_, rest)| rest);
    }
    out += rest;
    out.chars()
        .filter_map(|c| match c {
            '\u{b}' | '\r' => Some('\n'),
            '\u{a0}' => Some(' '),
            // Marks inside equations and in front of pictures.
            '\u{fdd0}'..='\u{fdef}' | '\u{fffc}' => None,
            c => Some(plain_letter(c)),
        })
        .collect()
}

/// Formulas say "𝑎", a letter that a search for "a" doesn't find.
pub fn plain_letter(c: char) -> char {
    let n = c as u32;
    let nth = |letters: &str, i: u32| letters.chars().nth(i as usize).unwrap_or(c);
    match n {
        0x210e => 'h',
        0x1d400..=0x1d6a3 => nth(
            "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz",
            (n - 0x1d400) % 52,
        ),
        0x1d6a8..=0x1d7c9 => nth(
            "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΘΣΤΥΦΧΨΩ∇αβγδεζηθικλμνξοπρςστυφχψω∂εθκφρπ",
            (n - 0x1d6a8) % 58,
        ),
        0x1d7ce..=0x1d7ff => nth("0123456789", (n - 0x1d7ce) % 10),
        _ => c,
    }
}

fn heading(t: &RichText) -> Option<usize> {
    let id = t.paragraph_style().style_id()?;
    let level: usize = id.strip_prefix('h')?.parse().ok()?;
    (1..=6).contains(&level).then_some(level)
}

/// Turns a typed page into Markdown.
#[derive(Default)]
struct Writer {
    text: String,
    /// The PDF, Word and PowerPoint files on the page: name, extension and content.
    files: Vec<(String, &'static str, Vec<u8>)>,
}

impl Writer {
    fn page(&mut self, page: &Page) {
        for c in page.contents() {
            match c {
                PageContent::Outline(o) => {
                    self.items(o.items(), 0);
                    self.text.push('\n');
                }
                PageContent::EmbeddedFile(f) => self.file(f),
                _ => {}
            }
        }
    }

    fn file(&mut self, f: &onenote_parser::contents::EmbeddedFile) {
        let Some((stem, extension, start)) = attached(f.filename()) else {
            return;
        };
        let mut content = vec![];
        if f.read().read_to_end(&mut content).is_ok() && content.starts_with(start) {
            self.files.push((stem.to_string(), extension, content));
        }
    }

    fn items(&mut self, items: &[OutlineItem], depth: usize) {
        for i in items {
            match i {
                OutlineItem::Group(g) => self.items(g.outlines(), depth + 1),
                OutlineItem::Element(e) => self.element(e, depth),
            }
        }
    }

    fn element(&mut self, e: &OutlineElement, depth: usize) {
        for c in e.contents() {
            match c {
                Content::RichText(t) => {
                    let text = clean(&with_powers(t));
                    let mark = match (heading(t), e.list_contents().is_empty()) {
                        // One lower, because the page's title is the first.
                        (Some(n), _) => format!("{} ", "#".repeat(n + 1)),
                        (None, false) => format!("{}- ", "  ".repeat(depth.min(8))),
                        (None, true) => String::new(),
                    };
                    if text.trim().is_empty() {
                        self.text.push('\n');
                    } else {
                        self.text += &format!("{mark}{}\n", text.trim_end());
                    }
                }
                Content::Table(t) => {
                    for (i, row) in t.contents().iter().enumerate() {
                        let cells: Vec<String> = row
                            .contents()
                            .iter()
                            .map(|cell| {
                                let mut inner = Writer::default();
                                cell.contents().iter().for_each(|e| inner.element(e, 0));
                                self.files.append(&mut inner.files);
                                let words: Vec<_> = inner.text.split_whitespace().collect();
                                words.join(" ").replace('|', "\\|")
                            })
                            .collect();
                        self.text += &format!("| {} |\n", cells.join(" | "));
                        if i == 0 {
                            self.text += &format!("|{}\n", " --- |".repeat(cells.len()));
                        }
                    }
                }
                Content::EmbeddedFile(f) => self.file(f),
                _ => {}
            }
        }
        self.items(e.children(), depth + 1);
    }
}

/// Puts a page's ink, pictures and words where OneNote shows them. How high a block of text is
/// isn't in the file, so that is estimated.
#[derive(Default)]
struct Canvas {
    marks: Vec<Mark>,
}

/// Where the next thing in a block goes.
#[derive(Clone, Copy)]
struct Pen {
    x: f32,
    y: f32,
    /// How much room there is to the right.
    width: f32,
}

impl Canvas {
    fn page(&mut self, page: &Page, title: &str) {
        for c in page.contents() {
            match c {
                PageContent::Outline(o) => {
                    let mut pen = Pen {
                        x: o.offset_horizontal().unwrap_or(1.0) * HALF_INCH,
                        y: o.offset_vertical().unwrap_or(2.4) * HALF_INCH,
                        width: o
                            .layout_max_width()
                            .map_or(TEXT_WIDTH, |w| w * HALF_INCH)
                            .max(HALF_INCH),
                    };
                    self.items(o.items(), &mut pen);
                }
                PageContent::Image(i) => {
                    let mut pen = Pen {
                        x: i.offset_horizontal().unwrap_or(0.0) * HALF_INCH,
                        y: i.offset_vertical().unwrap_or(0.0) * HALF_INCH,
                        width: f32::MAX,
                    };
                    self.image(i, &mut pen);
                }
                PageContent::Ink(i) => self.ink(i, (0.0, 0.0)),
                _ => {}
            }
        }
        if self.marks.is_empty() {
            return;
        }
        if page.title_text().is_some() {
            let (x, y) = page
                .title()
                .map_or((1.0, 0.4), |t| (t.offset_horizontal(), t.offset_vertical()));
            self.marks.push(Mark::Text {
                x: x * HALF_INCH,
                y: y * HALF_INCH,
                size: 20.0,
                text: title.into(),
            });
        }
        // The words OneNote read in the ink are there until eru reads it.
        if let (Some(read), Some(Mark::Stroke(first))) = (
            page.ink_recognition(),
            self.marks.iter().find(|m| matches!(m, Mark::Stroke(_))),
        ) {
            let (x, y) = first.points[0];
            self.marks.push(Mark::Hidden {
                x,
                y,
                text: clean(&read.text()),
            });
        }
    }

    fn items(&mut self, items: &[OutlineItem], pen: &mut Pen) {
        for i in items {
            match i {
                OutlineItem::Group(g) => self.indented(g.outlines(), pen),
                OutlineItem::Element(e) => self.element(e, pen),
            }
        }
    }

    fn indented(&mut self, items: &[OutlineItem], pen: &mut Pen) {
        let mut inner = Pen {
            x: pen.x + INDENT,
            y: pen.y,
            width: (pen.width - INDENT).max(HALF_INCH),
        };
        self.items(items, &mut inner);
        pen.y = inner.y;
    }

    fn element(&mut self, e: &OutlineElement, pen: &mut Pen) {
        for c in e.contents() {
            match c {
                Content::RichText(t) => self.paragraph(t, !e.list_contents().is_empty(), pen),
                Content::Image(i) => self.image(i, pen),
                Content::Ink(i) => pen.y += self.drawing(i, pen.x, pen.y).1,
                Content::Table(t) => self.table(t, pen),
                Content::EmbeddedFile(f) => self.line(f.filename(), TEXT_SIZE, pen),
                _ => {}
            }
        }
        self.indented(e.children(), pen);
    }

    fn table(&mut self, t: &Table, pen: &mut Pen) {
        let even = pen.width / t.cols().max(1) as f32;
        for row in t.contents() {
            let (mut x, mut bottom) = (pen.x, pen.y);
            for (i, cell) in row.contents().iter().enumerate() {
                let width = t.col_widths().get(i).map_or(even, |w| w * HALF_INCH);
                let mut inner = Pen {
                    x,
                    y: pen.y,
                    width: width.max(HALF_INCH),
                };
                cell.contents()
                    .iter()
                    .for_each(|e| self.element(e, &mut inner));
                bottom = bottom.max(inner.y);
                x += inner.width;
            }
            pen.y = bottom;
        }
    }

    fn paragraph(&mut self, t: &RichText, in_list: bool, pen: &mut Pen) {
        let size = t
            .paragraph_style()
            .font_size()
            .map_or(TEXT_SIZE, |half| half as f32 / 2.0)
            .clamp(6.0, 40.0);
        let text = clean(&with_powers(t));
        // Handwriting that OneNote keeps like words in a line.
        let (mut x, mut high) = (pen.x, 0.0_f32);
        for o in t.embedded_objects() {
            match o {
                EmbeddedObject::Ink(ink) => {
                    let (w, h) = self.drawing(ink.ink(), x, pen.y);
                    x += w;
                    high = high.max(h);
                }
                EmbeddedObject::InkSpace(s) => x += s.width() * INK,
                EmbeddedObject::InkLineBreak => {
                    x = pen.x;
                    pen.y += high.max(size * 1.2);
                    high = 0.0;
                }
            }
        }
        pen.y += high;
        if high > 0.0 && text.trim().is_empty() {
            return;
        }
        for (i, line) in text.split('\n').enumerate() {
            if in_list && i == 0 {
                self.line(&format!("• {line}"), size, pen);
            } else {
                self.line(line, size, pen);
            }
        }
    }

    /// Typed text, on as many lines as it needs.
    fn line(&mut self, text: &str, size: f32, pen: &mut Pen) {
        let mut line = String::new();
        let mut done = |line: &mut String, y: &mut f32| {
            if !line.trim().is_empty() {
                self.marks.push(Mark::Text {
                    x: pen.x,
                    y: *y,
                    size,
                    text: std::mem::take(line),
                });
            }
            *y += size * 1.22;
        };
        for word in text.split_whitespace() {
            if !line.is_empty()
                && sheet::text_width(&line, size) + sheet::text_width(word, size) > pen.width
            {
                done(&mut line, &mut pen.y);
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line += word;
        }
        done(&mut line, &mut pen.y);
    }

    fn image(&mut self, i: &Image, pen: &mut Pen) {
        let mut file = vec![];
        let read = i
            .read()
            .is_some_and(|mut r| r.read_to_end(&mut file).is_ok());
        let picture = if read { Picture::load(file) } else { None };
        let inches = |size: Option<f32>| size.filter(|s| *s > 0.0).map(|s| s * HALF_INCH);
        let shape = picture
            .as_ref()
            .map_or(1.0, |p| p.height as f32 / p.width.max(1) as f32);
        let width = inches(i.layout_max_width())
            .or(inches(i.picture_width()))
            .or(picture.as_ref().map(|p| p.width as f32 * 0.75))
            .unwrap_or(TEXT_WIDTH);
        let height = inches(i.layout_max_height()).unwrap_or(width * shape);
        let says = clean(i.text().or(i.alt_text()).unwrap_or_default());
        match picture {
            Some(picture) => self.marks.push(Mark::Picture {
                x: pen.x,
                y: pen.y,
                width,
                height,
                picture,
                turn: 0.0,
                crop: [0.0; 4],
                says,
            }),
            // A kind of picture eru can't show. What is in it can still be found.
            None => self.marks.push(Mark::Hidden {
                x: pen.x,
                y: pen.y,
                text: says,
            }),
        }
        pen.y += height;
    }

    /// Ink with its own place on the page.
    fn ink(&mut self, ink: &Ink, from: (f32, f32)) {
        let at = (
            from.0 + ink.offset_horizontal().unwrap_or(0.0) * HALF_INCH,
            from.1 + ink.offset_vertical().unwrap_or(0.0) * HALF_INCH,
        );
        for s in ink.ink_strokes() {
            self.marks.extend(stroke(s, at));
        }
        for group in ink.child_groups() {
            self.ink(group, at);
        }
    }

    /// Ink inside a block of text, moved to where the text is. Returns its width and height.
    fn drawing(&mut self, ink: &Ink, x: f32, y: f32) -> (f32, f32) {
        let start = self.marks.len();
        self.ink(ink, (0.0, 0.0));
        let points = |marks: &[Mark]| -> Vec<(f32, f32)> {
            let strokes = marks.iter().filter_map(|m| match m {
                Mark::Stroke(s) => Some(s.points.iter().copied()),
                _ => None,
            });
            strokes.flatten().collect()
        };
        let all = points(&self.marks[start..]);
        let least = |f: fn(&(f32, f32)) -> f32| all.iter().map(f).fold(f32::MAX, f32::min);
        let most = |f: fn(&(f32, f32)) -> f32| all.iter().map(f).fold(f32::MIN, f32::max);
        if all.is_empty() {
            return (0.0, 0.0);
        }
        let (left, top) = (least(|p| p.0), least(|p| p.1));
        let size = (most(|p| p.0) - left, most(|p| p.1) - top);
        for m in &mut self.marks[start..] {
            if let Mark::Stroke(s) = m {
                for p in &mut s.points {
                    *p = (p.0 - left + x, p.1 - top + y);
                }
            }
        }
        size
    }
}

fn stroke(s: &InkStroke, at: (f32, f32)) -> Option<Mark> {
    let points: Vec<(f32, f32)> = s
        .absolute_path()
        .iter()
        .map(|p| (at.0 + p.x() * INK, at.1 + p.y() * INK))
        .filter(|p| p.0.is_finite() && p.1.is_finite())
        .collect();
    if points.is_empty() {
        return None;
    }
    let [r, g, b, _] = s.color().unwrap_or(0).to_le_bytes();
    let mut color = [r, g, b].map(|c| c as f32 / 255.0);
    // White ink is for a dark page, and this one is white.
    if color.iter().all(|c| *c > 0.85) {
        color = [0.2; 3];
    }
    Some(Mark::Stroke(Stroke {
        points,
        color,
        width: (s.width() * INK).clamp(0.6, 30.0),
        opacity: (1.0 - s.transparency().unwrap_or(0) as f32 / 255.0).max(0.25),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn file(path: &Path, days: u64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "not a real section").unwrap();
        let day = SystemTime::UNIX_EPOCH + Duration::from_secs(days * 86_400);
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(day).unwrap();
    }

    fn places(home: &Path) -> Vec<String> {
        let all = sections(home).into_iter();
        all.map(|s| s.place.to_string_lossy().replace('\\', "/"))
            .collect()
    }

    #[test]
    fn takes_the_newest_backup_of_every_section() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        assert!(find(h, h).is_none());
        let backup = h.join("AppData/Local/Microsoft/OneNote/16.0/Backup");
        file(&backup.join("Biology/Cells (On 12-13-2026).one"), 10);
        file(&backup.join("Biology/Cells (On 12-20-2026).one"), 17);
        file(&backup.join("Biology/Labs/Week 1 (Am 20.12.2026).one"), 17);
        file(
            &backup.join("Biology/OneNote_RecycleBin/Old (On 12-20-2026).one"),
            17,
        );
        file(&backup.join("Biology/Open Notebook.onetoc2"), 17);
        assert_eq!(places(h), ["Biology/Cells", "Biology/Labs/Week 1"]);
        assert!(sections(h)[0].file.ends_with("Cells (On 12-20-2026).one"));
        assert_eq!(find(h, h).unwrap().label, "OneNote");

        // A notebook that is on this computer goes before its backup.
        let local = h.join("Documents/OneNote Notebooks/Biology");
        file(&local.join("Open Notebook.onetoc2"), 1);
        file(&local.join("Cells (chapter 3).one"), 1);
        assert_eq!(places(h), ["Biology/Cells (chapter 3)"]);

        // One that is right in Documents, with a section group and thrown away pages.
        let local = h.join("Documents/Physics");
        for folder in ["", "Labs", "OneNote_RecycleBin"] {
            file(&local.join(folder).join("Open Notebook.onetoc2"), 1);
            file(&local.join(folder).join("Light.one"), 1);
        }
        assert_eq!(
            places(h),
            [
                "Biology/Cells (chapter 3)",
                "Physics/Labs/Light",
                "Physics/Light"
            ]
        );
    }

    #[test]
    fn only_dates_are_taken_off_a_name() {
        for (name, short) in [
            ("Cells (On 1-2-2026)", "Cells"),
            ("Zellen (Am 02.01.2026)", "Zellen"),
            ("Cells (2026-01-02)", "Cells"),
            ("Exam (2025-2026)", "Exam (2025-2026)"),
            ("Cells (part 2)", "Cells (part 2)"),
        ] {
            assert_eq!(without_date(name), short);
        }
    }

    #[test]
    fn keeps_a_copy_when_its_section_cannot_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("onenote");
        file(&root.join("Biology/Cells/Mitosis.md"), 1);
        file(&root.join("Biology/Gone/Old.md"), 1);
        let damaged = dir.path().join("Cells.one");
        file(&damaged, 2);
        let section = Section {
            file: damaged,
            place: "Biology/Cells".into(),
            changed: SystemTime::UNIX_EPOCH,
            size: 1,
        };
        assert_eq!(copy(&root, &[section]), (1, true));
        assert!(root.join("Biology/Cells/Mitosis.md").exists());
        assert!(!root.join("Biology/Gone").exists());
    }

    #[test]
    fn a_section_that_the_disk_did_not_give_is_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let (root, seen) = (dir.path().join("onenote"), dir.path().join("state.txt"));
        let section = Section {
            file: dir.path().join("Cells.one"),
            place: "Biology/Cells".into(),
            changed: SystemTime::UNIX_EPOCH,
            size: 3,
        };
        let state = || std::fs::read_to_string(&seen).unwrap();
        let look = |now| update(&root, &seen, std::slice::from_ref(&section), now).unwrap();
        // It is in the list, but opening it fails, as for a file in OneDrive without internet.
        look(1_000);
        assert!(state().ends_with("again at 2800"));
        // Not every time, because reading a notebook takes a while.
        look(2_000);
        assert!(state().ends_with("again at 2800"));
        look(3_000);
        assert!(state().ends_with("again at 4800"));
        // A section that is damaged stays damaged.
        file(&section.file, 0);
        look(5_000);
        assert!(!state().contains("again"));
    }

    #[test]
    fn words_come_without_marks_and_in_letters_people_type() {
        assert_eq!(
            clean("\u{fddf}HYPERLINK \"https://a.b\"see here"),
            "see here"
        );
        assert_eq!(clean("𝑎=𝑏, 𝛼+𝟙, ℎ"), "a=b, α+1, h");
    }

    #[test]
    fn powers_are_not_part_of_the_number() {
        let text = "𝑁 = 10²3 a mol-1 on the 1st";
        // "𝑁" counts double in UTF-16.
        let runs = [
            (7, None),
            (8, None),
            (9, Some('^')),
            (15, None),
            (17, Some('^')),
        ];
        let runs = runs.into_iter().chain([(26, None), (28, Some('^'))]);
        assert_eq!(marked(text, runs), "𝑁 = 10²^3 a mol^-1 on the 1st");
        let runs = [(1, None), (4, Some('^')), (13, None), (15, Some('^'))];
        assert_eq!(
            marked("2n+1 is not e2n", runs.into_iter()),
            "2^(n+1) is not e^(2n)"
        );
        let runs = [(1, None), (4, Some('_')), (9, None), (10, Some('_'))];
        let runs = runs.into_iter().chain([(14, None), (15, Some('_'))]);
        assert_eq!(marked("Fn-1, log28, H2O", runs), "F_(n-1), log_2 8, H2O");
        // A file that says something odd.
        assert_eq!(marked("a2", [(90, None), (3, Some('^'))].into_iter()), "a2");
        assert_eq!(marked("a2", [].into_iter()), "a2");
    }

    #[test]
    fn files_on_a_page_come_along_when_eru_can_read_them() {
        let kind = |name| attached(name).map(|(stem, extension, _)| (stem, extension));
        assert_eq!(kind("Week 1.2.PPTX"), Some(("Week 1.2", "pptx")));
        assert_eq!(kind("Essay.docx"), Some(("Essay", "docx")));
        assert_eq!(kind("Handout.pdf"), Some(("Handout", "pdf")));
        assert_eq!(kind("Marks.xlsx"), None);
        assert_eq!(kind("pdf"), None);
    }
}
