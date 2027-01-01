//! Word documents and PowerPoint slides as text. Both are zip files with XML inside, so Office
//! isn't needed. The pictures and pen strokes that can have writing on them are drawn for the
//! handwriting reader (`pictures.rs`). The others are left out, with a sign where they were.
//! LibreOffice's files are different inside (`open.rs`), and come out the same way.

mod arrows;
mod cells;
mod charts;
mod diagrams;
mod looks;
mod mathml;
mod numbers;
mod open;
mod order;
mod pictures;
mod signs;
mod tabs;
pub use signs::{in_formula, in_pdf, is_base, is_index, is_power, is_private, is_variable, piece};

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use anyhow::{Context, Result, bail};
use roxmltree::{Document, Node, NodeId};
use zip::ZipArchive;

use looks::Looks;
use numbers::Numbers;
use pictures::Frame;

use crate::detect::onenote::plain_letter;
use crate::detect::sheet::{self, Sheet};
use crate::pdfscan::added::COMMENT;

/// More XML than this isn't text someone wrote. A long textbook has about 10 MB.
const MOST_IN_A_PART: u64 = 40_000_000;
const MOST_IN_A_FILE: u64 = 200_000_000;
/// The same for pictures.
const MOST_IN_A_PICTURE: u64 = 40_000_000;
const MOST_PICTURES: u64 = 400_000_000;
/// Text inside more boxes than this is left out, because each one takes room on the stack.
const DEEPEST: usize = 200;

/// What was read in the pictures of a slide comes behind the slide's own text and this line, or the
/// next one if something was written on it.
pub const IN_PICTURES: &str = "In the pictures:";
const BY_HAND: &str = "Written on the slide:";
const NOT_YET: &str = "(eru hasn't read this yet)";
/// Slides with less text than this say most of it in their pictures.
const LITTLE: usize = 200;

/// The pages of a file: a slide is a page, and a document is one long page, like a Markdown note,
/// with its pictures behind it.
pub struct Pages {
    pub texts: Vec<String>,
    /// A PDF file with a sheet for every page, and which of them (from 0) have something on them.
    pub drawn: Option<(Vec<u8>, Vec<usize>)>,
}

pub fn pages(path: &Path) -> Result<Pages> {
    let mut file = Parts::open(path)?;
    let (texts, sheets) = if ["odt", "odp"].iter().any(|e| has_extension(path, e)) {
        open::pages(&mut file)?
    } else if is_slides(path) {
        slides(&mut file)?
    } else {
        document(&mut file)?
    };
    let filled: Vec<usize> = (0..sheets.len())
        .filter(|&i| !sheets[i].marks.is_empty())
        .collect();
    let drawn = if filled.is_empty() {
        None
    } else {
        // The text is worth having without them too.
        sheet::draw_all(&sheets).ok().map(|pdf| (pdf, filled))
    };
    Ok(Pages { texts, drawn })
}

/// The text of a slide up to and with the line before what was read, and what was read.
fn parts(text: &str) -> Option<(&str, &str)> {
    let at = [IN_PICTURES, BY_HAND]
        .iter()
        .filter_map(|line| Some(text.rfind(&format!("{line}\n"))? + line.len()))
        .max()?;
    Some((&text[..at], text[at..].trim()))
}

/// Put what was read in a slide's pictures behind its own text. `None` when `own` isn't a slide
/// with pictures. `read` can also be such a text, from before.
pub fn beside(own: &str, read: &str) -> Option<String> {
    let (own, _) = parts(own)?;
    let read = parts(read).map_or(read, |(_, read)| read).trim();
    if read.is_empty() {
        let own = own.rsplit_once('\n').map_or("", |(own, _)| own);
        return Some(own.trim_end().to_string());
    }
    Some(format!("{own}\n{read}"))
}

/// What the reader says without its guesses. It describes photos and diagrams in its own words,
/// sometimes in another language, and gets things wrong. Only what it quotes is in the picture.
pub fn only_words(read: &str) -> String {
    let mut out = String::new();
    let mut rest = read;
    while let Some((before, after)) = rest.split_once("<figure>") {
        let (figure, behind) = after.split_once("</figure>").unwrap_or((after, ""));
        out += before;
        if figure.contains("Type:") {
            let quoted = figure.split(['"', '“', '”']).skip(1).step_by(2);
            for words in quoted.map(|q| q.trim_matches([' ', ',', '.'])) {
                if !words.is_empty() && !out.lines().any(|l| l == words) {
                    out += &format!("{words}\n");
                }
            }
        } else {
            out += figure;
        }
        rest = behind;
    }
    out += rest;
    let lines = out.lines().filter(|l| !l.trim().starts_with("![image]("));
    lines.collect::<Vec<_>>().join("\n").trim().to_string()
}

pub fn has_pictures(text: &str) -> bool {
    parts(text).is_some()
}

/// Does this text say something, or only that a picture hasn't been read yet?
pub fn own_words(text: &str) -> &str {
    match parts(text) {
        Some((own, NOT_YET)) => own.rsplit_once('\n').map_or("", |(own, _)| own).trim_end(),
        _ => text,
    }
}

/// Should the pictures of this slide be read before someone opens it?
pub fn matters(text: &str) -> bool {
    parts(text).is_some_and(|(own, _)| own.ends_with(BY_HAND) || own.len() < LITTLE)
}

pub fn is_office(path: &Path) -> bool {
    is_slides(path) || has_extension(path, "docx") || has_extension(path, "odt")
}

pub fn is_slides(path: &Path) -> bool {
    has_extension(path, "pptx") || has_extension(path, "odp")
}

fn has_extension(path: &Path, wanted: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(wanted))
}

struct Parts {
    zip: ZipArchive<BufReader<File>>,
    left: u64,
    pictures_left: u64,
}

/// A link from one part of the file to another.
struct Link {
    kind: String,
    to: String,
}

impl Parts {
    fn open(path: &Path) -> Result<Self> {
        let zip = ZipArchive::new(BufReader::new(File::open(path)?))
            .context("not an Office file, or it has a password")?;
        Ok(Self {
            zip,
            left: MOST_IN_A_FILE,
            pictures_left: MOST_PICTURES,
        })
    }

    fn has(&self, name: &str) -> bool {
        self.zip.index_for_name(name).is_some()
    }

    fn read(&mut self, name: &str) -> Result<String> {
        let most = self.left.min(MOST_IN_A_PART);
        let part = self.zip.by_name(name).with_context(|| name.to_string())?;
        let mut bytes = vec![];
        part.take(most + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > most {
            bail!("{name} is too big");
        }
        self.left -= bytes.len() as u64;
        let text = String::from_utf8(bytes)?;
        Ok(text.trim_start_matches('\u{feff}').to_string())
    }

    /// A picture.
    fn bytes(&mut self, name: &str) -> Result<Vec<u8>> {
        let most = self.pictures_left.min(MOST_IN_A_PICTURE);
        let mut bytes = vec![];
        let part = self.zip.by_name(name)?;
        part.take(most + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > most {
            bail!("{name} is too big");
        }
        self.pictures_left -= bytes.len() as u64;
        Ok(bytes)
    }

    /// The links of a part, by their id.
    fn links(&mut self, part: &str) -> Result<HashMap<String, Link>> {
        let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
        let list = format!("{folder}/_rels/{name}.rels");
        if !self.has(&list) {
            return Ok(HashMap::new());
        }
        let xml = self.read(&list)?;
        Ok(Document::parse(&xml)?
            .descendants()
            .filter(|n| named(n, "Relationship"))
            .filter_map(|n| {
                let kind = n.attribute("Type")?.rsplit('/').next()?.to_string();
                let to = full_name(folder, n.attribute("Target")?);
                Some((n.attribute("Id")?.to_string(), Link { kind, to }))
            })
            .collect())
    }
}

/// "../notesSlides/notesSlide1.xml", seen from "ppt/slides".
fn full_name(folder: &str, target: &str) -> String {
    if let Some(from_top) = target.strip_prefix('/') {
        return from_top.to_string();
    }
    let mut path: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for piece in target.split('/') {
        match piece {
            ".." => {
                path.pop();
            }
            "." | "" => {}
            piece => path.push(piece),
        }
    }
    path.join("/")
}

/// Is this element called `name`? Files saved as "Strict" use other namespaces for the same names.
fn named(node: &Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| named(c, name))
}

fn inside<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.descendants().find(|c| named(c, name))
}

/// An attribute by its name alone, as in `w:val`.
fn value<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == name)
        .map(|a| a.value())
}

fn document(file: &mut Parts) -> Result<(Vec<String>, Vec<Sheet>)> {
    let main = "word/document.xml";
    let xml = file.read(main)?;
    let doc = Document::parse(&xml)?;
    let mut part = |name: &str| file.has(name).then(|| file.read(name)).transpose();
    let named = part("word/styles.xml")?;
    let numbers = Numbers::new(part("word/numbering.xml")?.as_deref(), named.as_deref())?;
    let styles = named
        .as_deref()
        .map(styles)
        .transpose()?
        .unwrap_or_default();
    let links = file.links(main)?;
    let (mut sheets, places) = pictures::in_document(file, &doc, &links);
    let notes = doc.descendants().filter_map(note).collect();
    let drawn = diagrams::all(file, &links)?;
    let looks = Looks::new(named.as_deref())?;
    let writer = Writer {
        usual: looks.usual_size(&doc),
        looks,
        styles,
        numbers,
        places,
        notes,
        charts: charts::all(file, &links),
        diagrams: drawn.iter().cloned().collect(),
    };
    let mut text = writer.text_of(doc.root_element());
    text += &footnotes(file, &writer.notes)?;
    let said = comments(file, &links, &commented(&doc))?;
    if !said.is_empty() {
        text += &format!("\n\n{}", said.join("\n"));
    }
    for (_, words) in drawn.iter().filter(|d| !diagrams::is_placed(&doc, &d.0)) {
        text += &format!("\n{words}");
    }
    let tops: Vec<&str> = links
        .values()
        .filter(|l| l.kind == "header" && file.has(&l.to))
        .map(|l| &*l.to)
        .collect();
    let mut said = vec![];
    for name in tops {
        let xml = file.read(name)?;
        said.push(Writer::default().text_of(Document::parse(&xml)?.root_element()));
    }
    text += &on_top(&text, said);
    let mut texts = vec![text];
    texts.resize(sheets.len() + 1, String::new());
    // The text itself has nothing drawn.
    sheets.insert(0, Sheet::empty());
    Ok((texts, sheets))
}

const ON_TOP: &str = "At the top of each page: ";

/// What stands at the top of every page, on a line behind the text: often the course and the subject, which
/// nothing else says. `said` has what each kind of page has there.
fn on_top(text: &str, said: Vec<String>) -> String {
    const LONGEST: usize = 200;
    let mut lines: Vec<String> = said.iter().map(|s| one_line(s)).collect();
    lines.sort();
    lines.dedup();
    lines.retain(|line| {
        // "Meyer 3" and "Page 1 of 9"
        let words = line.split(|c: char| !c.is_alphanumeric());
        let words = words.filter(|w| w.chars().count() > 2 && !w.contains(char::is_numeric));
        let words = words.filter(|w| !["page", "seite", "pagina"].contains(&&*w.to_lowercase()));
        words.count() > 1 && line.chars().count() <= LONGEST && !text.contains(&**line)
    });
    match lines.is_empty() {
        true => String::new(),
        false => format!("\n\n{ON_TOP}{}", lines.join("; ")),
    }
}

/// The text of a document without that line. It says what the notes are about, and nobody has to know it.
pub fn without_top(text: &str) -> &str {
    let last = text.trim_end().rsplit_once('\n');
    match last {
        Some((before, line)) if line.starts_with(ON_TOP) => before.trim_end(),
        _ => text,
    }
}

/// The footnotes and endnotes, behind the text.
fn footnotes(file: &mut Parts, notes: &[(&str, String)]) -> Result<String> {
    let mut said = vec![String::new(); notes.len()];
    for list in ["footnote", "endnote"] {
        let part = format!("word/{list}s.xml");
        if !notes.iter().any(|n| n.0 == list) || !file.has(&part) {
            continue;
        }
        let xml = file.read(&part)?;
        let doc = Document::parse(&xml)?;
        for node in doc.descendants().filter(|n| named(n, list)) {
            let id = value(node, "id").unwrap_or_default();
            if let Some(n) = notes.iter().position(|n| n.0 == list && n.1 == id) {
                said[n] = one_line(&Writer::default().text_of(node));
            }
        }
    }
    let lines = (1..).zip(&said).filter(|(_, words)| !words.is_empty());
    let lines: String = lines.map(|(n, words)| format!("\n[{n}] {words}")).collect();
    Ok(if lines.is_empty() {
        lines
    } else {
        format!("\n\nFootnotes:{lines}")
    })
}

/// What someone wrote in the margin of a document or slide, such as a teacher, in lines like the
/// ones for comments in a PDF. `about` has the words that some comments belong to, by their id.
fn comments(
    file: &mut Parts,
    links: &HashMap<String, Link>,
    about: &HashMap<String, String>,
) -> Result<Vec<String>> {
    let mut lists: Vec<&str> = links
        .values()
        .filter(|l| l.kind == "comments" && file.has(&l.to))
        .map(|l| l.to.as_str())
        .collect();
    lists.sort_unstable();
    let mut out = vec![];
    for list in lists {
        let xml = file.read(list)?;
        let doc = Document::parse(&xml)?;
        // Word calls them "comment", PowerPoint "cm", with the answers as "reply" inside it.
        let all = doc
            .descendants()
            .filter(|n| named(n, "comment") || named(n, "cm"))
            .flat_map(|n| {
                [n].into_iter()
                    .chain(n.descendants().filter(|c| named(c, "reply")))
            });
        for node in all {
            let words = if named(&node, "comment") {
                Writer::default().text_of(node)
            } else if let Some(body) = child(node, "txBody") {
                Writer::default().text_of(body)
            } else {
                let text = child(node, "text").and_then(|t| t.text());
                text.unwrap_or_default().to_string()
            };
            let words = one_line(&words);
            if words.is_empty() {
                continue;
            }
            let about = value(node, "id").and_then(|id| about.get(id));
            out.push(match about {
                Some(about) => format!("Comment on \"{about}\": {words}"),
                None => format!("{COMMENT}{words}"),
            });
        }
    }
    Ok(out)
}

/// The words each comment in a document belongs to, by the id of the comment.
fn commented(doc: &Document) -> HashMap<String, String> {
    /// A comment can be about a whole page. Its start is enough to find the place.
    const MOST: usize = 60;
    let mut open: Vec<(String, String)> = vec![];
    let mut done = HashMap::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "commentRangeStart" => open.extend(value(node, "id").map(|i| (i.into(), "".into()))),
            "commentRangeEnd" => {
                let id = value(node, "id").unwrap_or_default();
                if let Some(at) = open.iter().position(|(i, _)| i == id) {
                    let (id, words) = open.remove(at);
                    let words = one_line(&words);
                    let mut short: String = words.chars().take(MOST).collect();
                    if short.len() < words.len() {
                        short.push('…');
                    }
                    if !short.is_empty() {
                        done.insert(id, short);
                    }
                }
            }
            "p" | "tab" | "br" => open.iter_mut().for_each(|(_, words)| words.push(' ')),
            "t" if !open.is_empty() => {
                let text = signs::text(node);
                open.iter_mut().for_each(|(_, words)| words.push_str(&text));
            }
            _ => {}
        }
    }
    done
}

fn slides(file: &mut Parts) -> Result<(Vec<String>, Vec<Sheet>)> {
    let main = "ppt/presentation.xml";
    let xml = file.read(main)?;
    let doc = Document::parse(&xml)?;
    let links = file.links(main)?;
    // The order of the slides is in this list, not in the names of their files.
    let order: Vec<&str> = doc
        .descendants()
        .filter(|n| named(n, "sldId"))
        .filter_map(|n| {
            let id = n
                .attributes()
                .find(|a| a.name() == "id" && a.namespace().is_some())?;
            Some(links.get(id.value())?.to.as_str())
        })
        .collect();
    let size = inside(doc.root_element(), "sldSz")
        .and_then(|s| {
            let side = |name| Some(value(s, name)?.parse::<f32>().ok()? / 12_700.0);
            Some((side("cx")?, side("cy")?))
        })
        .filter(|(w, h)| (100.0..10_000.0).contains(w) && (100.0..10_000.0).contains(h))
        .unwrap_or((960.0, 540.0));
    let mut used = HashMap::new();
    for name in &order {
        let (xml, links) = (file.read(name)?, file.links(name)?);
        pictures::count(&xml, &links, &mut used);
    }
    let (mut texts, mut sheets) = (vec![], vec![]);
    let mut layouts = Layouts::new();
    for name in order {
        let (text, sheet) = slide(file, name, size, &used, &mut layouts)?;
        texts.push(text);
        sheets.push(sheet);
    }
    Ok((texts, sheets))
}

fn slide(
    file: &mut Parts,
    name: &str,
    size: (f32, f32),
    used: &HashMap<String, usize>,
    layouts: &mut Layouts,
) -> Result<(String, Sheet)> {
    let xml = file.read(name)?;
    let links = file.links(name)?;
    let doc = Document::parse(&xml)?;
    let (titles, rest): (Vec<_>, Vec<_>) = shapes(&doc)
        .into_iter()
        .partition(|s| matches!(placeholder(*s), Some("title" | "ctrTitle")));
    let drawn = diagrams::all(file, &links)?;
    let writer = Writer {
        charts: charts::all(file, &links),
        diagrams: drawn.iter().cloned().collect(),
        ..Default::default()
    };
    let mut parts = vec![];
    for title in titles {
        let words = one_line(&writer.text_of(title));
        if !words.is_empty() {
            parts.push(format!("# {words}"));
        }
    }
    let mut boxes = vec![];
    for shape in rest {
        let own = pictures::frame_of(shape, 0);
        let frame = own.or_else(|| layout_place(file, layouts, &links, shape));
        boxes.push((frame, writer.text_of(shape)));
    }
    parts.extend(order::read(boxes));
    parts.push(arrows::between(&doc, |shape| writer.text_of(shape)));
    let others = drawn.iter().filter(|d| !diagrams::is_placed(&doc, &d.0));
    let others: Vec<&str> = others.map(|d| &*d.1).collect();
    parts.push(others.join("\n"));

    if let Some(notes) = links.values().find(|l| l.kind == "notesSlide") {
        let xml = file.read(&notes.to)?;
        let doc = Document::parse(&xml)?;
        let said: Vec<String> = shapes(&doc)
            .into_iter()
            .filter(|s| placeholder(*s) == Some("body"))
            .map(|s| writer.text_of(s))
            .filter(|t| !t.is_empty())
            .collect();
        if !said.is_empty() {
            parts.push(format!("Speaker notes:\n{}", said.join("\n")));
        }
    }
    parts.push(comments(file, &links, &HashMap::new())?.join("\n"));
    let drawn = pictures::on_slide(file, &doc, &links, size, used);
    let sheet = match drawn {
        Some((sheet, by_hand)) => {
            let line = if by_hand { BY_HAND } else { IN_PICTURES };
            parts.push(format!("{line}\n{NOT_YET}"));
            sheet
        }
        None => Sheet::empty(),
    };
    parts.retain(|p| !p.is_empty());
    Ok((parts.join("\n\n"), sheet))
}

/// The boxes that a layout gives to the slides made from it, by the part it is in: their type, their
/// number, and where they are.
type Layouts = HashMap<String, Layout>;

#[derive(Default)]
struct Layout {
    boxes: Vec<(Option<String>, Option<String>, Frame)>,
    /// The layout this one is made from.
    parent: Option<String>,
}

/// Where a box is that doesn't say so itself: PowerPoint leaves that out as long as nobody moves it.
fn layout_place(
    file: &mut Parts,
    layouts: &mut Layouts,
    links: &HashMap<String, Link>,
    shape: Node,
) -> Option<Frame> {
    let holder = |shape: Node| {
        let mut parts = shape.children().filter(|n| n.is_element());
        let holder = child(child(parts.next()?, "nvPr")?, "ph")?;
        let text = |name| value(holder, name).map(String::from);
        Some((text("type"), text("idx")))
    };
    let (kind, number) = holder(shape)?;
    let parent = |links: &HashMap<String, Link>, kind: &str| {
        let link = links.values().find(|l| l.kind == kind);
        link.map(|l| l.to.clone())
    };
    let mut next = parent(links, "slideLayout");
    for is_layout in [true, false] {
        let name = next?;
        if !layouts.contains_key(&name) {
            let mut layout = Layout::default();
            // A layout that can't be read only leaves the order as it is.
            if let (Ok(xml), Ok(links)) = (file.read(&name), file.links(&name))
                && let Ok(doc) = Document::parse(&xml)
            {
                layout.parent = parent(&links, "slideMaster");
                let places = shapes(&doc).into_iter().filter_map(|s| {
                    let (kind, number) = holder(s)?;
                    Some((kind, number, pictures::frame_of(s, 0)?))
                });
                layout.boxes = places.collect();
            }
            layouts.insert(name.clone(), layout);
        }
        let layout = &layouts[&name];
        let same = layout.boxes.iter().find(|(k, n, _)| match is_layout {
            true if number.is_some() => *n == number,
            true => *k == kind,
            // A master has one box for text of any kind.
            false => k.as_deref() == Some("body"),
        });
        if let Some((.., frame)) = same {
            return Some(*frame);
        }
        next = layout.parent.clone();
    }
    None
}

/// Everything on a slide, without its number, date and footer.
fn shapes<'a, 'i>(doc: &'a Document<'i>) -> Vec<Node<'a, 'i>> {
    let Some(tree) = inside(doc.root_element(), "spTree") else {
        return vec![];
    };
    tree.children()
        .filter(|n| n.is_element())
        .filter(|n| !matches!(placeholder(*n), Some("sldNum" | "dt" | "ftr" | "hdr")))
        .collect()
}

/// What a box on a slide is for, such as "title".
fn placeholder<'a>(shape: Node<'a, '_>) -> Option<&'a str> {
    let about = child(shape, "nvSpPr")?;
    value(inside(about, "ph")?, "type")
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Style {
    Heading(usize),
    List,
    /// A table of contents says everything twice.
    Contents,
}

/// What Word's styles mean. Their ids are in the language of whoever made the file, the names of
/// Word's own styles aren't.
fn styles(xml: &str) -> Result<HashMap<String, Style>> {
    let doc = Document::parse(xml)?;
    let mut found = HashMap::new();
    let mut based_on = vec![];
    for style in doc.descendants().filter(|n| named(n, "style")) {
        let Some(id) = value(style, "styleId") else {
            continue;
        };
        let name = child(style, "name")
            .and_then(|n| value(n, "val"))
            .unwrap_or(id)
            .to_lowercase();
        let level = name
            .strip_prefix("heading ")
            .and_then(|n| n.parse::<usize>().ok())
            .or_else(|| named_by_pages(&name))
            .or_else(|| outline(style));
        let meaning = match level {
            _ if name.starts_with("toc ") => Some(Style::Contents),
            _ if name == "title" => Some(Style::Heading(1)),
            Some(n) => Some(Style::Heading(n)),
            None if name.starts_with("list ") && name != "list paragraph" => Some(Style::List),
            None => None,
        };
        if let Some(meaning) = meaning {
            found.insert(id.to_string(), meaning);
        } else if let Some(parent) = child(style, "basedOn").and_then(|n| value(n, "val")) {
            based_on.push((id, parent));
        }
    }
    // Styles made from other styles, a few steps deep.
    for _ in 0..5 {
        for (id, parent) in &based_on {
            if let Some(meaning) = found.get(*parent).copied() {
                found.insert(id.to_string(), meaning);
            }
        }
    }
    Ok(found)
}

/// How high a heading in one of the styles of Apple Pages is: "Title A", "Heading" and "Heading 2 A".
fn named_by_pages(name: &str) -> Option<usize> {
    let (front, letter) = name.rsplit_once(' ').unwrap_or((name, ""));
    let is_copy = letter.len() == 1 && letter.chars().all(|c| c.is_ascii_lowercase());
    let name = if is_copy { front } else { name };
    match name {
        "title" | "heading" => Some(1),
        _ => name.strip_prefix("heading ")?.parse().ok(),
    }
}

/// Can this line be the name of what comes after it?
fn is_like_a_name(words: &str) -> bool {
    const LONGEST: usize = 60;
    let words = words.trim();
    let is_short = words.chars().count() <= LONGEST && words.contains(char::is_alphabetic);
    is_short
        && !words.contains(['*', '[', '\n', '\t', tabs::TAB])
        && !words.ends_with(['.', ',', ';'])
}

/// A short line without an end above a paragraph is its name, also when nothing marks it.
fn is_above_a_text(paragraph: Node, words: &str) -> bool {
    const MOST_WORDS: usize = 8;
    /// About a line and a half.
    const TEXT: usize = 100;
    let count = words.split_whitespace().count();
    let is_short = (1..=MOST_WORDS).contains(&count) && is_like_a_name(words);
    let begins = words.trim_start().chars().next();
    let is_name = is_short
        && begins.is_some_and(|c| c.is_alphabetic() && !c.is_lowercase())
        && !words.trim_end().ends_with(['?', '!', ':'])
        && !words.contains('=');
    let next = || paragraph.next_sibling_element().filter(|n| named(n, "p"));
    let long = |next: Node| -> usize {
        let text = next.descendants().filter(|n| named(n, "t"));
        text.filter_map(|t| t.text())
            .map(|t| t.chars().count())
            .sum()
    };
    let is_in_text = paragraph.parent().is_some_and(|p| named(&p, "body"));
    is_name && is_in_text && next().is_some_and(|n| long(n) >= TEXT)
}

/// The bold words that a paragraph of a document begins with.
fn bold_in_front(paragraph: Node, looks: &Looks) -> String {
    let said = paragraph.descendants().filter(|n| named(n, "t"));
    let bold = said.take_while(|t| {
        let is_empty = t.text().is_none_or(|t| t.trim().is_empty());
        is_empty
            || t.parent()
                .is_some_and(|run| named(&run, "r") && looks.is_bold(run))
    });
    bold.filter_map(|t| t.text()).collect()
}

/// "**Encoding.** Turning what we see into …": a paragraph that begins with its name keeps it in bold.
/// `bold` is how much of its front is in bold. Only a sign behind the name tells it from a word that matters.
fn with_name_in_front(words: &str, bold: &str) -> Option<String> {
    let words = words.trim();
    let name = bold.trim();
    let rest = words.strip_prefix(name)?;
    // "**Theorem 2** (Ratio test). If ..." as LaTeX writes it.
    let called = || {
        let (inside, after) = rest.strip_prefix(" (")?.split_once(')')?;
        let is_numbered = name.ends_with(|c: char| c.is_ascii_digit());
        let is_short = inside.chars().count() <= 60 && after.starts_with(['.', ':']);
        (is_numbered && is_short).then_some(inside.len() + 4)
    };
    let (sign, text) = match rest.chars().next()? {
        ' ' if let Some(end) = called() => rest.split_at(end),
        _ if name.ends_with(['.', ':', '?', '–', '—']) => ("", rest),
        c @ ('.' | ':' | '?') => rest.split_at(c.len_utf8()),
        _ if [" – ", " — ", " - "].iter().any(|s| rest.starts_with(s)) => ("", rest),
        _ => return None,
    };
    let is_name = is_like_a_name(name.trim_end_matches('.'));
    (is_name && text.starts_with(' ') && text.contains(char::is_alphabetic))
        .then(|| format!("**{name}{sign}**{text}"))
}

/// Whoever presses Shift and Enter, as many notes from Google Docs do, has many lines in one paragraph. Their
/// names and the words they begin with stay in bold, as if each were a paragraph of its own.
fn with_bold_lines(paragraph: Node, words: &str, looks: &Looks) -> Option<String> {
    let lines: Vec<&str> = words.trim_end().split('\n').collect();
    // What each line says, and how much of its front is in bold.
    let mut said = vec![(String::new(), String::new())];
    for n in paragraph.descendants() {
        let line = said.last_mut().expect("there is always one");
        if named(&n, "br") || named(&n, "cr") {
            said.push(Default::default());
        } else if let Some(text) = n.text().filter(|_| named(&n, "t")) {
            let bold = n
                .parent()
                .is_some_and(|r| named(&r, "r") && looks.is_bold(r));
            if line.0 == line.1 && (bold || text.trim().is_empty()) {
                line.1 += text;
            }
            line.0 += text;
        }
    }
    if lines.len() < 2 || said.len() < lines.len() {
        return None;
    }
    let mut out = String::new();
    let mut found = false;
    for (i, line) in lines.iter().enumerate() {
        let (all, bold) = &said[i];
        let is_name = |i: usize| said[i].0.trim() == said[i].1.trim();
        let is_same = !bold.trim().is_empty() && all.trim() == line.trim();
        let has_text = lines.get(i + 1).is_some_and(|l| !l.trim().is_empty()) && !is_name(i + 1);
        if is_same && is_name(i) && has_text && is_like_a_name(line) {
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            out += &format!("**{}**", line.trim());
            found = true;
        } else if let Some(line) = with_name_in_front(line, bold).filter(|_| is_same) {
            out += &line;
            found = true;
        } else {
            out += line;
        }
        out.push('\n');
    }
    found.then_some(out)
}

/// Many people make a heading by hand: a short line of its own, all of it in bold, underlined or in
/// larger letters than `usual`.
fn is_name_by_hand(paragraph: Node, words: &str, usual: usize, looks: &Looks) -> bool {
    // In a cell, only what it begins with.
    let is_first = || {
        let before = paragraph.prev_siblings().skip(1);
        is_in_cell(paragraph) && !{ before }.any(|n| named(&n, "p"))
    };
    let is_in_text = paragraph.parent().is_some_and(|p| named(&p, "body"));
    if !is_like_a_name(words) || !(is_in_text || is_first()) {
        return false;
    }
    let is_underlined = |run: Node| {
        let line = child(run, "rPr").and_then(|r| child(r, "u"));
        line.is_some_and(|u| value(u, "val") != Some("none"))
    };
    // A point and a half larger.
    let is_large = |run: Node| looks.size(run) >= usual + 3;
    let said = paragraph.descendants().filter(|n| named(n, "t"));
    let said = said.filter(|t| t.text().is_some_and(|t| !t.trim().is_empty()));
    let runs: Vec<Option<Node>> = said.map(|t| t.parent()).collect();
    let all = |is_it: &dyn Fn(Node) -> bool| {
        let is_it = |run: &Option<Node>| run.is_some_and(|run| named(&run, "r") && is_it(run));
        // A picture has no text of its own.
        !runs.is_empty() && runs.iter().all(is_it)
    };
    all(&|run| looks.is_bold(run)) || all(&is_underlined) || all(&is_large)
}

/// Was the break behind this paragraph deleted, or moved away, while changes were tracked? Then it goes on
/// with the next one, or is gone when it has no words left.
fn ends_without_break(paragraph: Node) -> bool {
    let mark = child(paragraph, "pPr").and_then(|p| child(p, "rPr"));
    mark.is_some_and(|m| child(m, "del").is_some() || child(m, "moveFrom").is_some())
}

/// The heading level set on a style or paragraph itself. 9 is ordinary text.
fn outline(node: Node) -> Option<usize> {
    let level = value(child(child(node, "pPr")?, "outlineLvl")?, "val")?;
    level
        .parse::<usize>()
        .ok()
        .filter(|l| *l < 9)
        .map(|l| l + 1)
}

#[derive(Default)]
struct Writer {
    /// The size of most letters (`Looks::usual_size`).
    usual: usize,
    looks: Looks,
    styles: HashMap<String, Style>,
    numbers: Numbers,
    /// The pictures and pen strokes that are on a sheet behind the text, counted from 0.
    places: HashMap<NodeId, usize>,
    /// The footnotes in the order of the text: which list they are in, and their id there.
    notes: Vec<(&'static str, String)>,
    /// What the charts say, by the id of the link to each.
    charts: HashMap<String, String>,
    /// What the diagrams say, in the same way.
    diagrams: HashMap<String, String>,
}

/// The footnote or endnote that a sign in the text stands for.
fn note(node: Node) -> Option<(&'static str, String)> {
    let list = match node.tag_name().name() {
        "footnoteReference" => "footnote",
        "endnoteReference" => "endnote",
        _ => return None,
    };
    Some((list, value(node, "id")?.to_string()))
}

/// How the Japanese or Chinese words in a paragraph are said, when Word shows that above them:
/// " (東京 とうきょう, 食 た)". It goes behind the paragraph, because between the letters of a word
/// nobody would find the word any more.
fn readings(paragraph: Node) -> String {
    let words = |node: Option<Node>| -> String {
        let texts = node.into_iter().flat_map(|n| n.descendants());
        let texts = texts.filter(|n| named(n, "t"));
        texts.filter_map(|t| t.text()).collect()
    };
    let mut found: Vec<(String, String)> = vec![];
    let mut before = None;
    for ruby in paragraph.descendants().filter(|n| named(n, "ruby")) {
        // Not those of a text box in it.
        if ruby.ancestors().find(|n| named(n, "p")) != Some(paragraph) {
            continue;
        }
        let (word, said) = (words(child(ruby, "rubyBase")), words(child(ruby, "rt")));
        let run = ruby.parent();
        // Many people do this letter by letter.
        let goes_on = before.is_some() && run.and_then(|r| r.prev_sibling_element()) == before;
        before = run;
        match found.last_mut() {
            Some(last) if goes_on => {
                last.0 += &word;
                last.1 += &said;
            }
            _ => found.push((word, said)),
        }
    }
    let mut list: Vec<String> = vec![];
    for (word, said) in found {
        let line = format!("{} {}", word.trim(), said.trim());
        if !said.trim().is_empty() && !list.contains(&line) {
            list.push(line);
        }
    }
    if list.is_empty() {
        return String::new();
    }
    format!(" ({})", list.join(", "))
}

/// What stands around words that are crossed out, as in Markdown.
const STRUCK: &str = "~~";

/// These words with the signs around them.
fn crossed_out(words: &str) -> String {
    let bare = words.trim();
    if bare.is_empty() || bare.contains(['\n', '~']) {
        return words.to_string();
    }
    let (before, after) = words.split_once(bare).unwrap_or_default();
    format!("{before}{STRUCK}{bare}{STRUCK}{after}")
}

/// Write these words behind the others. The same crossed out line can go on: Word cuts it where anything
/// changes.
fn go_on(out: &mut String, words: &str) {
    let before = out.trim_end_matches(' ');
    if let Some(rest) = words.strip_prefix(STRUCK)
        && let Some(open) = before.strip_suffix(STRUCK)
    {
        let space = " ".repeat(out.len() - before.len());
        out.truncate(open.len());
        *out += &space;
        *out += rest;
    } else {
        *out += words;
    }
}

/// Does this run of letters look like that? `name` is what Word calls it.
fn has_look(run: Node, name: &str) -> bool {
    let Some(about) = child(run, "rPr") else {
        return false;
    };
    let off = |v: &str| ["0", "false", "off", "none", "noStrike"].contains(&v);
    // On a slide.
    let on_slide = value(about, name).is_some_and(|v| !off(v));
    on_slide || child(about, name).is_some_and(|look| !value(look, "val").is_some_and(off))
}

impl Writer {
    fn text_of(&self, node: Node) -> String {
        let mut out = String::new();
        self.write(node, 0, &mut out);
        squeezed(&out)
    }

    fn write(&self, node: Node, depth: usize, out: &mut String) {
        if depth > DEEPEST {
            return;
        }
        let inner = |out: &mut String| {
            for c in node.children().filter(|c| c.is_element()) {
                self.write(c, depth + 1, out);
            }
        };
        match node.tag_name().name() {
            "p" => {
                let mut words = String::new();
                inner(&mut words);
                words += &readings(node);
                let (before, words, after) = without_boxes(words);
                *out += &before;
                // A paragraph that is only there to hold a box.
                if !words.trim().is_empty() || before.is_empty() && after.is_empty() {
                    self.paragraph(node, &tabs::ready(node, &words), out);
                }
                if !after.is_empty() && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                *out += &after;
            }
            // It hangs at a paragraph, often in the middle of a sentence.
            "txbxContent" => {
                let mut words = String::new();
                inner(&mut words);
                out.push(BOX);
                *out += &words;
                out.push(BOX_ENDS);
            }
            "tbl" => self.table(node, depth, out),
            "t" if node.first_element_child().is_none() => {
                out.push_str(&signs::text(node));
            }
            "sym" => out.extend(signs::symbol(node)),
            "footnoteReference" | "endnoteReference" => {
                if let Some(n) = note(node).and_then(|n| self.notes.iter().position(|o| *o == n)) {
                    *out += &format!("[{}]", n + 1);
                }
            }
            "tab" => out.push(tabs::TAB),
            "br" | "cr" => out.push('\n'),
            "noBreakHyphen" => out.push('-'),
            "oMath" => out.push_str(&formula(node, 0)),
            "pic" => picture(node, self.places.get(&node.id()), out),
            "contentPart" => {
                if let Some(sheet) = self.places.get(&node.id()) {
                    let sign = format!("[Handwriting: see page {}]", sheet + 2);
                    if !out.ends_with(&sign) {
                        out.push_str(&sign);
                    }
                }
            }
            "chart" => {
                let said = value(node, "id").and_then(|id| self.charts.get(id));
                out.push_str(said.map_or("[Chart]", String::as_str));
            }
            "relIds" => {
                if let Some(said) = diagrams::here(node).and_then(|id| self.diagrams.get(id)) {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str(said);
                }
            }
            // The same thing twice, for new and for old versions of Office.
            "AlternateContent" => {
                if let Some(first) = child(node, "Choice").or_else(|| child(node, "Fallback")) {
                    self.write(first, depth + 1, out);
                }
            }
            // Word doesn't show these.
            "r" if has_look(node, "vanish") => {}
            // What was crossed out is often what was wrong.
            "r" if has_look(node, "strike") || has_look(node, "dstrike") => {
                let mut words = String::new();
                inner(&mut words);
                go_on(out, &crossed_out(&words));
            }
            // How a word is said, in small letters above it. `readings` has it.
            "rt" if node.parent().is_some_and(|r| named(&r, "ruby")) => {}
            // Settings, and text that was moved somewhere else.
            "pPr" | "rPr" | "tblPr" | "moveFrom" => {}
            _ => inner(out),
        }
    }

    fn paragraph(&self, node: Node, words: &str, out: &mut String) {
        let goes_on = ends_without_break(node);
        // It doesn't count in a numbered list either.
        if goes_on && words.trim().is_empty() {
            return;
        }
        let about = child(node, "pPr");
        let style = about
            .and_then(|p| child(p, "pStyle"))
            .and_then(|s| self.styles.get(value(s, "val")?).copied());
        let numbered = about.and_then(|p| self.numbers.next(p));
        if numbered.is_none() && !words.trim().is_empty() {
            self.numbers.end_list();
        }
        let slide = about.and_then(|p| p.attribute("lvl")?.parse::<usize>().ok());
        let level = numbered.as_ref().map(|n| n.0).or(slide);
        let level = level.unwrap_or(0).min(8);
        let is_listed = numbered.is_some();
        let number = numbered
            .and_then(|(_, number)| number)
            .or_else(|| numbers::on_slide(node));
        // A large first letter is a paragraph of its own in front of the one it begins.
        let first = about.and_then(|p| child(p, "framePr"));
        if first.is_some_and(|f| value(f, "dropCap").is_some_and(|d| d != "none"))
            && words.trim().chars().count() <= 2
        {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            *out += words.trim();
            out.push(BEGUN);
            return;
        }
        if out.ends_with(BEGUN) {
            out.pop();
            *out += words.trim_start();
            out.push(if goes_on { JOINED } else { '\n' });
            return;
        }
        if out.ends_with(JOINED) {
            out.pop();
            *out += words;
            out.push(if goes_on { JOINED } else { '\n' });
            return;
        }
        // A text box stands inside a paragraph and has paragraphs of its own.
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        match outline(node).map(Style::Heading).or(style) {
            Some(Style::Contents) => return,
            Some(Style::Heading(n)) if !words.trim().is_empty() => {
                // Its number doesn't make the list below it a part of a list.
                self.numbers.end_list();
                let number = number.map_or_else(String::new, |n| format!("{n} "));
                let sign = "#".repeat(n.min(6));
                let head = if is_in_cell(node) {
                    cells::HEAD_SIGN
                } else {
                    ""
                };
                *out += &format!("\n{head}{sign} {number}{}\n", one_line(words));
                return;
            }
            Some(Style::Heading(_)) => {}
            style => {
                let listed = style.is_some() || is_listed || number.is_some() || level > 0;
                if !listed && is_name_by_hand(node, words, self.usual, &self.looks) {
                    let head = if is_in_cell(node) {
                        cells::HEAD_SIGN
                    } else {
                        ""
                    };
                    *out += &format!("\n{head}**{}**\n", words.trim());
                    return;
                }
                let is_in_text = !listed && node.parent().is_some_and(|p| named(&p, "body"));
                if is_in_text
                    && !goes_on
                    && let Some(words) = with_bold_lines(node, words, &self.looks)
                {
                    if words.starts_with("**") && !out.is_empty() {
                        out.push('\n');
                    }
                    *out += &words;
                    return;
                }
                if is_in_text
                    && let Some(words) =
                        with_name_in_front(words, &bold_in_front(node, &self.looks))
                {
                    *out += &words;
                    out.push('\n');
                    return;
                }
                if !listed && is_above_a_text(node, words) {
                    out.push('\n');
                }
                if listed && !words.trim().is_empty() {
                    let sign = number.as_deref().unwrap_or("-");
                    *out += &format!("{}{sign} ", "  ".repeat(level));
                }
            }
        }
        out.push_str(words);
        out.push(if goes_on { JOINED } else { '\n' });
    }

    fn table(&self, node: Node, depth: usize, out: &mut String) {
        self.numbers.end_list();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        let has_table = |cell: &Node| cell.descendants().any(|n| named(&n, "tbl"));
        let rows = unwrapped(node, "tr").into_iter();
        let all: Vec<Node> = rows.flat_map(|row| unwrapped(row, "tc")).collect();
        // A frame around a part of the page.
        if let [only] = all[..]
            && has_table(&only)
        {
            self.write(only, depth + 1, out);
            return;
        }
        let is_inner = node.ancestors().skip(1).find(|n| named(n, "tc"));
        let is_inner = is_inner.is_some_and(|cell| all.len() > 1 && !is_frame(cell));
        let mut rows: Vec<Vec<String>> = vec![];
        let mut above: Vec<String> = vec![];
        // The same with the lines of each cell.
        let mut lines: Vec<Vec<String>> = vec![];
        for row in unwrapped(node, "tr") {
            let mut cells = vec![];
            let mut in_lines = vec![];
            let mut blank = true;
            for cell in unwrapped(row, "tc") {
                let mut words = String::new();
                self.write(cell, depth + 1, &mut words);
                in_lines.push(words.clone());
                let words = in_cell(&words).replace('|', "\\|");
                blank &= words.is_empty();
                // The table shows the name of a group once, but every row needs it.
                cells.push(match above.get(cells.len()) {
                    Some(above) if words.is_empty() && goes_on(cell) && is_name(above) => {
                        above.clone()
                    }
                    _ => words,
                });
                // A cell over several columns. On a slide, the others are there too.
                let wide = child(cell, "tcPr").and_then(|p| child(p, "gridSpan"));
                let wide = wide.and_then(|w| value(w, "val")?.parse().ok());
                let more = wide.unwrap_or(1usize).clamp(1, WIDEST) - 1;
                cells.extend(std::iter::repeat_n(String::new(), more));
                in_lines.resize(cells.len(), String::new());
            }
            if !blank {
                lines.push(in_lines);
                rows.push(cells.clone());
            }
            above = cells;
        }
        if is_inner {
            // Markdown has no tables inside of others.
            for row in &mut rows {
                row.retain(|words| !words.is_empty());
                *out += &format!("{INNER}{}\n", row.join(", ").replace("\\|", "|"));
            }
            return;
        }
        if let Some(apart) = cells::apart(&lines).or_else(|| cells::parts(&lines)) {
            *out += &apart;
            return;
        }
        drawn_table(rows, out);
    }
}

/// Empty paragraphs are how many people make space. One empty line is enough.
fn squeezed(out: &str) -> String {
    let out = tabs::tables(out);
    let mut text = String::new();
    for line in out
        .lines()
        .map(|l| l.trim_end().trim_end_matches([BEGUN, JOINED]))
        .map(|l| l.trim_start_matches(cells::HEAD))
        .filter(|l| !is_to_write_on(l))
    {
        if !line.is_empty() || !(text.is_empty() || text.ends_with("\n\n")) {
            text += line;
            text.push('\n');
        }
    }
    text.trim_end().to_string()
}

fn drawn_table(mut rows: Vec<Vec<String>>, out: &mut String) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    for (i, cells) in rows.iter_mut().enumerate() {
        cells.resize(columns, String::new());
        *out += &format!("| {} |\n", cells.join(" | "));
        if i == 0 {
            *out += &format!("|{}\n", " --- |".repeat(columns));
        }
    }
    out.push('\n');
}

/// Behind a large first letter, until the rest of its word comes.
const BEGUN: char = '\u{1e}';
/// Behind a paragraph whose break was deleted: the next one goes on right there.
const JOINED: char = '\u{17}';

/// In front of each row of a table inside another one, until it is in its cell.
const INNER: char = '\u{1f}';

/// Is this the only cell of its table?
fn is_frame(cell: Node) -> bool {
    let table = cell.ancestors().find(|n| named(n, "tbl"));
    table.is_some_and(|table| {
        let rows = unwrapped(table, "tr").into_iter();
        rows.flat_map(|row| unwrapped(row, "tc")).count() == 1
    })
}

/// In Word. On a slide, the cells have text boxes.
fn is_in_cell(paragraph: Node) -> bool {
    paragraph.parent().is_some_and(|p| named(&p, "tc"))
}

/// "________________": a line for what someone writes on paper.
fn is_to_write_on(line: &str) -> bool {
    line.len() >= 10 && line.bytes().all(|b| b == b'_' || b == b' ')
}

/// The words of a cell on one line. The points of a list and the rows of an inner table stay apart.
fn in_cell(words: &str) -> String {
    let mut out = String::new();
    for line in words.lines().map(one_line) {
        if line.is_empty() || is_to_write_on(&line) {
            continue;
        }
        let line = cells::plain(&line);
        let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
        let is_point = line.starts_with([INNER, '•'])
            || line.starts_with("- ")
            || number.len() < line.len() && (number.starts_with(". ") || number.starts_with(") "));
        if !out.is_empty() {
            out += if is_point { "<br>" } else { " " };
        }
        out += line.trim_start_matches(INNER);
    }
    out
}

/// Is this cell part of the one above it?
fn goes_on(cell: Node) -> bool {
    let in_word = child(cell, "tcPr").and_then(|p| child(p, "vMerge"));
    match in_word {
        Some(merge) => value(merge, "val") != Some("restart"),
        None => matches!(value(cell, "vMerge"), Some("1" | "true")),
    }
}

/// Short enough to say again. Some students have a page of notes in one such cell.
fn is_name(words: &str) -> bool {
    words.chars().count() <= 80 && !words.contains("[Picture")
}

/// Word's tables have at most 63 columns.
const WIDEST: usize = 63;

/// The rows of a table or the cells of a row, also when they are in a box to fill in (`sdt`).
fn unwrapped<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Vec<Node<'a, 'i>> {
    node.children()
        .flat_map(|c| match child(c, "sdtContent") {
            Some(content) if named(&c, "sdt") => content.children().collect(),
            _ => vec![c],
        })
        .filter(|c| named(c, name))
        .collect()
}

/// Around the words of a text box, until its paragraph is written.
const BOX: char = '\u{1a}';
const BOX_ENDS: char = '\u{1b}';

/// The words of a paragraph without its text boxes: those that come before the words, the words, and the
/// other boxes.
fn without_boxes(words: String) -> (String, String, String) {
    if !words.contains(BOX) {
        return (String::new(), words, String::new());
    }
    let (mut before, mut own, mut after) = (String::new(), String::new(), String::new());
    let mut deep = 0;
    for letter in words.chars() {
        match letter {
            BOX => deep += 1,
            BOX_ENDS => deep -= 1,
            _ if deep == 0 => own.push(letter),
            _ if own.trim().is_empty() => before.push(letter),
            _ => after.push(letter),
        }
    }
    (before, own, after)
}

/// A picture as "[Picture: what its maker wrote about it]".
fn picture(node: Node, sheet: Option<&usize>, out: &mut String) {
    // Word writes the description on the drawing around the picture.
    let around = node.ancestors().find(|n| named(n, "drawing"));
    let about = around
        .and_then(|d| inside(d, "docPr"))
        .or_else(|| inside(node, "cNvPr"))
        .and_then(|n| n.attribute("descr"));
    *out += &picture_of(about.unwrap_or_default(), sheet);
}

fn picture_of(about: &str, sheet: Option<&usize>) -> String {
    let about = one_line(about);
    let about = about
        .trim_end_matches("AI-generated content may be incorrect.")
        .trim();
    // Some programs put the name of the file there.
    let end = about.rsplit('.').next().unwrap_or_default().to_lowercase();
    let is_file = about.contains('\\')
        || [
            "png", "jpg", "jpeg", "gif", "bmp", "wmf", "emf", "svg", "tif", "tiff",
        ]
        .contains(&end.as_str());
    let mut out = "[Picture".to_string();
    if !about.is_empty() && !is_file {
        out += &format!(": {about}");
    }
    if let Some(sheet) = sheet {
        // The text is page 1.
        out += &format!(", see page {}", sheet + 2);
    }
    out.push(']');
    out
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A formula on one line, such as "(-b)/(2a)" and "x^2". Without this, x² would read as "x2".
fn formula(node: Node, depth: usize) -> String {
    if depth > DEEPEST {
        return String::new();
    }
    let all = || -> String {
        let mut out = String::new();
        let mut after_name = false;
        for part in node.children().filter(|c| c.is_element()) {
            let text = formula(part, depth + 1);
            let first = text.split(['_', '^']).next().unwrap_or_default().trim();
            let is_name = FUNCTIONS.contains(&first);
            // "x ln x" and "2 sin x", not "xlnx".
            let apart = is_name && out.ends_with(char::is_alphanumeric)
                || after_name && text.starts_with(|c: char| c.is_alphanumeric() || c == '√');
            if apart {
                out.push(' ');
            }
            out += &text;
            after_name = is_name && !text.ends_with(' ');
        }
        out
    };
    let part = |name: &str| child(node, name).map_or(String::new(), |c| formula(c, depth + 1));
    // "2a" needs brackets under a line, "2" doesn't.
    let group = |name: &str| {
        let text = part(name);
        if text.chars().count() > 1 && !text.chars().all(|c| c.is_ascii_digit()) {
            format!("({text})")
        } else {
            text
        }
    };
    let sign = |name: &str| -> Option<String> {
        let settings = node
            .children()
            .find(|c| c.tag_name().name().ends_with("Pr"))?;
        value(child(settings, name)?, "val").map(str::to_string)
    };
    let with = |before: &str, name: &str| {
        let text = group(name);
        if text.is_empty() {
            text
        } else {
            format!("{before}{text}")
        }
    };
    match node.tag_name().name() {
        "t" => node
            .text()
            .unwrap_or_default()
            .chars()
            // LaTeX leaves this one where there is no limit.
            .filter(|c| *c != '\u{200b}')
            .map(plain_letter)
            .collect(),
        // Without a line, one above the other: how many ways there are to choose k of n.
        "f" if sign("type").as_deref() == Some("noBar") => {
            format!("{} choose {}", group("num"), group("den"))
        }
        "f" => format!("{}/{}", group("num"), group("den")),
        "sSup" => part("e") + &with("^", "sup"),
        "sSub" => part("e") + &with("_", "sub"),
        // ¹⁴₆C
        "sPre" => with("^", "sup") + &with("_", "sub") + &part("e"),
        // x̄, v⃗ and ŷ. The sign goes behind the letter it stands on.
        "acc" => part("e") + &sign("chr").unwrap_or("\u{302}".into()),
        "bar" => {
            let above = sign("pos").as_deref() == Some("top");
            part("e") + if above { "\u{305}" } else { "\u{332}" }
        }
        "sSubSup" => part("e") + &with("_", "sub") + &with("^", "sup"),
        "limLow" => part("e") + &with("_", "lim"),
        "limUpp" => part("e") + &with("^", "lim"),
        "rad" => match part("deg") {
            deg if deg.is_empty() => format!("√({})", part("e")),
            deg => format!("root {deg} of ({})", part("e")),
        },
        // Sums and integrals. Office leaves the sign out when it is an integral.
        "nary" => {
            let sign = sign("chr").unwrap_or("∫".into());
            format!(
                "{sign}{}{} {}",
                with("_", "sub"),
                with("^", "sup"),
                part("e")
            )
        }
        "d" => {
            let (open, close) = (sign("begChr"), sign("endChr"));
            let inner: Vec<String> = node
                .children()
                .filter(|c| named(c, "e"))
                .map(|c| formula(c, depth + 1))
                .collect();
            let (open, close) = (open.unwrap_or("(".into()), close.unwrap_or(")".into()));
            format!("{open}{}{close}", inner.join("|"))
        }
        "func" => format!("{} {}", part("fName"), part("e")),
        // A matrix, or lines under each other.
        "m" | "eqArr" => {
            let rows: Vec<String> = node
                .children()
                .filter(|c| named(c, "mr") || named(c, "e"))
                .map(|row| {
                    let cells: Vec<String> = row
                        .children()
                        .filter(|c| named(c, "e"))
                        .map(|c| formula(c, depth + 1))
                        .collect();
                    if cells.is_empty() {
                        formula(row, depth + 1)
                    } else {
                        in_cells(&cells)
                    }
                })
                .collect();
            let rows = rows.join("; ");
            // A "&" in lines says where they stand under each other.
            if named(&node, "eqArr") {
                // Behind a "#" is the number of the equation.
                rows.replace('&', "").replace('#', " ")
            } else {
                rows
            }
        }
        name if name.ends_with("Pr") => String::new(),
        _ => all(),
    }
}

/// Names of functions, which have a space around them.
const FUNCTIONS: [&str; 31] = [
    "sin", "cos", "tan", "cot", "sec", "csc", "sinh", "cosh", "tanh", "coth", "arcsin", "arccos",
    "arctan", "log", "ln", "lg", "exp", "det", "dim", "ker", "lim", "max", "min", "sup", "inf",
    "arg", "gcd", "mod", "tr", "rank", "span",
];

/// The cells of a row of a matrix. Equations below each other are written as one too, so that their
/// "=" stand under each other: "x" and "= 2" are "x = 2".
fn in_cells(cells: &[String]) -> String {
    let mut out = String::new();
    for (i, cell) in cells.iter().enumerate() {
        let goes_on = cell.trim_start().starts_with([
            '=', '<', '>', '≤', '≥', '≈', '≡', '≅', '∼', '≠', '→', '⇒', '⇔', '∝', '∈', '⊂', '⊆',
        ]);
        // "+ 3" below the right side of the line above.
        let is_rest = i == 1 && out.trim().is_empty() && cell.starts_with(['+', '−', '-']);
        if i > 0 {
            out += if goes_on || is_rest { " " } else { ", " };
        }
        out += cell;
    }
    out.trim().to_string()
}

#[cfg(test)]
pub mod tests {
    use std::io::Write;

    use super::*;

    const LINK: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    pub fn write(path: &Path, parts: &[(&str, impl AsRef<[u8]>)]) -> Result<()> {
        let mut zip = zip::ZipWriter::new(File::create(path)?);
        for (name, xml) in parts {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())?;
            zip.write_all(xml.as_ref())?;
        }
        zip.finish()?;
        Ok(())
    }

    pub fn word(body: &str) -> (&'static str, String) {
        let xml = format!(
            r#"<w:document xmlns:w="w" xmlns:m="m" xmlns:mc="mc" xmlns:wp="wp" xmlns:pic="pic"><w:body>{body}</w:body></w:document>"#
        );
        ("word/document.xml", xml)
    }

    pub fn links(list: &[(&str, &str, &str)]) -> String {
        let list: String = list
            .iter()
            .map(|(id, kind, to)| {
                format!(r#"<Relationship Id="{id}" Type="{LINK}/{kind}" Target="{to}"/>"#)
            })
            .collect();
        format!("<Relationships>{list}</Relationships>")
    }

    fn shape(kind: &str, paragraphs: &str) -> String {
        format!(
            r#"<p:sp><p:nvSpPr><p:nvPr><p:ph type="{kind}"/></p:nvPr></p:nvSpPr><p:txBody>{paragraphs}</p:txBody></p:sp>"#
        )
    }

    pub fn sheet(shapes: &str) -> String {
        format!(
            r#"<p:sld xmlns:p="p" xmlns:a="a" xmlns:m="m" xmlns:mc="mc" xmlns:c="c" xmlns:r="r"><p:cSld><p:spTree>{shapes}</p:spTree></p:cSld></p:sld>"#
        )
    }

    fn read(name: &str, parts: &[(&str, String)]) -> Result<Vec<String>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(name);
        write(&path, parts)?;
        Ok(pages(&path)?.texts)
    }

    #[test]
    fn boxes_of_a_slide_come_from_top_to_bottom() -> Result<()> {
        let place = |x: u32, y: u32| {
            let (x, y) = (x * 12_700, y * 12_700);
            format!(
                r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="3810000" cy="508000"/></a:xfrm></p:spPr>"#
            )
        };
        let sp = |about: &str, place: &str, words: &str| {
            format!(
                r#"<p:sp><p:nvSpPr><p:cNvPr id="4"/><p:nvPr>{about}</p:nvPr></p:nvSpPr>{place}<p:txBody><a:p><a:r><a:t>{words}</a:t></a:r></a:p></p:txBody></p:sp>"#
            )
        };
        // PowerPoint doesn't say where the first one is: its layout does.
        let slide = [
            sp(r#"<p:ph idx="1"/>"#, "<p:spPr/>", "text"),
            sp("", &place(20, 450), "source"),
            sp("", &place(20, 20), "warning"),
        ];
        let layout = sp(r#"<p:ph idx="1"/>"#, &place(20, 200), "Click here");
        let parts = |to: &str| {
            [
                (
                    "ppt/presentation.xml",
                    r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="r1"/></p:sldIdLst></p:presentation>"#.to_string(),
                ),
                ("ppt/_rels/presentation.xml.rels", links(&[("r1", "slide", "slides/slide1.xml")])),
                ("ppt/slides/slide1.xml", sheet(&slide.concat())),
                ("ppt/slides/_rels/slide1.xml.rels", links(&[("r1", "slideLayout", to)])),
                ("ppt/slideLayouts/one.xml", sheet(&layout)),
            ]
        };
        let found = read("a.pptx", &parts("../slideLayouts/one.xml"))?;
        assert_eq!(found, ["warning\n\ntext\n\nsource"]);
        // Without it, the order stays as it is.
        let found = read("a.pptx", &parts("../slideLayouts/gone.xml"))?;
        assert_eq!(found, ["text\n\nsource\n\nwarning"]);
        Ok(())
    }

    #[test]
    fn arrows_between_the_boxes_of_a_slide_are_read() -> Result<()> {
        let shape = |id: u8, words: &str| {
            format!(
                r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}"/></p:nvSpPr><p:txBody><a:p><a:r><a:t>{words}</a:t></a:r></a:p></p:txBody></p:sp>"#
            )
        };
        let arrow = |from: u8, to: u8, ends: &str| {
            format!(
                r#"<p:cxnSp><p:nvCxnSpPr><p:cNvCxnSpPr><a:stCxn id="{from}" idx="3"/><a:endCxn id="{to}" idx="1"/></p:cNvCxnSpPr></p:nvCxnSpPr><p:spPr><a:ln>{ends}</a:ln></p:spPr></p:cxnSp>"#
            )
        };
        let (on, back) = (
            r#"<a:tailEnd type="triangle"/>"#,
            r#"<a:headEnd type="arrow"/>"#,
        );
        let all = [
            shape(2, "Glucose"),
            shape(3, "Pyruvate"),
            shape(4, "Acetyl-CoA"),
            shape(5, "Lactate"),
            shape(6, ""),
            arrow(2, 3, on),
            arrow(3, 4, on),
            arrow(5, 3, back),
            arrow(4, 6, on),
            arrow(5, 2, ""),
        ];
        let doc = format!(r#"<x xmlns:p="p" xmlns:a="a">{}</x>"#, all.concat());
        let writer = Writer::default();
        assert_eq!(
            arrows::between(&Document::parse(&doc)?, |shape| writer.text_of(shape)),
            "Connections:\n- Glucose → Pyruvate → Acetyl-CoA\n- Pyruvate → Lactate – Glucose"
        );
        Ok(())
    }

    #[test]
    fn a_document_keeps_its_headings_lists_and_tables() -> Result<()> {
        let body = r#"
            <w:p><w:pPr><w:pStyle w:val="berschrift1"/></w:pPr><w:r><w:t>Cell </w:t></w:r><w:r><w:t>division</w:t></w:r></w:p>
            <w:p><w:pPr><w:pStyle w:val="Verzeichnis1"/></w:pPr><w:r><w:t>Cell division 1</w:t></w:r></w:p>
            <w:p><w:pPr><w:pStyle w:val="Mine"/></w:pPr><w:r><w:t>Mitosis</w:t></w:r></w:p>
            <w:p/><w:p/><w:p/>
            <w:p><w:r><w:t>One cell</w:t><w:tab/><w:t>becomes</w:t><w:br/><w:t>two.</w:t></w:r>
              <w:del><w:r><w:delText>wrong</w:delText></w:r></w:del>
              <w:moveFrom><w:r><w:t>moved away</w:t></w:r></w:moveFrom></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="3"/></w:numPr></w:pPr><w:r><w:t>Prophase</w:t></w:r></w:p>
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Phase</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>a|b</w:t></w:r></w:p></w:tc></w:tr>
              <w:sdt><w:sdtContent><w:tr><w:tc><w:p><w:r><w:t>Ana</w:t></w:r></w:p><w:p><w:r><w:t>phase</w:t></w:r></w:p></w:tc><w:tc><w:p/></w:tc></w:tr></w:sdtContent></w:sdt></w:tbl>
            <w:p><w:r><mc:AlternateContent><mc:Choice><w:txbxContent><w:p><w:r><w:t>In a box</w:t></w:r></w:p></w:txbxContent></mc:Choice>
              <mc:Fallback><w:p><w:r><w:t>In a box</w:t></w:r></w:p></mc:Fallback></mc:AlternateContent></w:r></w:p>"#;
        let styles = r#"<w:styles xmlns:w="w">
            <w:style w:styleId="berschrift1"><w:name w:val="heading 1"/></w:style>
            <w:style w:styleId="berschrift2"><w:name w:val="heading 2"/></w:style>
            <w:style w:styleId="Verzeichnis1"><w:name w:val="toc 1"/></w:style>
            <w:style w:styleId="Mine"><w:name w:val="My own"/><w:basedOn w:val="berschrift2"/></w:style></w:styles>"#;
        let pages = read(
            "Notes.docx",
            &[word(body), ("word/styles.xml", styles.to_string())],
        )?;
        assert_eq!(
            pages,
            [
                "# Cell division\n\n## Mitosis\n\nOne cell becomes\ntwo.\n  - Prophase\n\n\
              | Phase | a\\|b |\n| --- | --- |\n| Ana phase |  |\n\nIn a box"
            ]
        );
        Ok(())
    }

    #[test]
    fn headings_in_styles_of_their_own_are_found() -> Result<()> {
        let styles = r#"<w:styles xmlns:w="w"><w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>
            <w:style w:type="paragraph" w:styleId="A"><w:name w:val="Heading 2 A"/></w:style>
            <w:style w:type="paragraph" w:styleId="Big"><w:name w:val="Big"/><w:rPr><w:sz w:val="32"/></w:rPr></w:style>
            <w:style w:type="paragraph" w:styleId="Bold"><w:name w:val="Bold"/><w:rPr><w:b/></w:rPr></w:style>
            <w:style w:type="paragraph" w:styleId="Mine"><w:name w:val="Mine"/><w:basedOn w:val="Bold"/></w:style>
            <w:style w:type="paragraph" w:styleId="Caption"><w:name w:val="caption"/><w:rPr><w:b/></w:rPr></w:style>
            <w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:b/></w:rPr></w:style></w:styles>"#;
        let line = |style: &str, letters: &str, words: &str| {
            format!(
                r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:rPr>{letters}</w:rPr><w:t xml:space="preserve">{words}</w:t></w:r>"#
            )
        };
        let strong = r#"<w:rStyle w:val="Strong"/>"#;
        let body = [
            line("A", "", "Cells"),
            line("Big", "", "Membrane"),
            line("", "", "It has two layers."),
            line("Mine", "", "Nucleus"),
            line("Mine", r#"<w:b w:val="0"/>"#, "It holds the DNA"),
            line("", strong, "Ribosomes"),
            line("Caption", "", "Figure 1: A ribosome"),
            line("", strong, "Osmosis.")
                + "<w:r><w:t xml:space=\"preserve\"> Water moves.</w:t></w:r>",
        ];
        let body = body.map(|l| l + "</w:p>").concat();
        assert_eq!(
            read(
                "Own.docx",
                &[word(&body), ("word/styles.xml", styles.to_string())]
            )?,
            [
                "## Cells\n\n**Membrane**\nIt has two layers.\n\n**Nucleus**\nIt holds the DNA\n\n**Ribosomes**\n\
                 Figure 1: A ribosome\n**Osmosis.** Water moves."
            ]
        );
        Ok(())
    }

    #[test]
    fn a_line_in_bold_stays_in_bold() -> Result<()> {
        let bold = |words: &str| format!("<w:r><w:rPr><w:b/></w:rPr><w:t>{words}</w:t></w:r>");
        let plain = |words: &str| {
            format!(r#"<w:r><w:rPr><w:b w:val="0"/></w:rPr><w:t>{words}</w:t></w:r>"#)
        };
        let lines = [
            bold("Causes of ") + &plain(" ") + &bold("the war"),
            plain("Taxes and bread."),
            bold("Who led it?"),
            bold("Robespierre") + &plain(" did."),
            bold("This whole sentence matters."),
            bold(""),
            bold("1914"),
            plain("The end"),
        ];
        let table = format!(
            "<w:tbl><w:tr><w:tc><w:p>{}</w:p></w:tc></w:tr></w:tbl>",
            bold("Year")
        );
        let body = lines.map(|l| format!("<w:p>{l}</w:p>")).concat() + &table;
        assert_eq!(
            read("Bold.docx", &[word(&body)])?,
            [
                "**Causes of  the war**\nTaxes and bread.\n\n**Who led it?**\nRobespierre did.\n\
              This whole sentence matters.\n\n1914\nThe end\n\n| Year |\n| --- |"
            ]
        );
        Ok(())
    }

    #[test]
    fn lines_of_one_paragraph_keep_their_names_in_bold() -> Result<()> {
        let bold = |words: &str| format!("<w:r><w:rPr><w:b/></w:rPr><w:t>{words}</w:t></w:r>");
        let plain = |words: &str| format!("<w:r><w:t>{words}</w:t></w:r>");
        let next = "<w:r><w:br/></w:r>";
        let text = |lines: &[String]| format!("<w:p>{}</w:p>", lines.join(next));
        let body = text(&[
            bold("Ionic bonds"),
            plain("A metal gives electrons."),
            bold("Covalent ") + &bold("bonds"),
            plain("They share electrons."),
            plain(""),
            bold("Metallic bonds"),
            plain("Electrons move freely."),
        ]) + &text(&[
            bold("Salt:") + &plain(" made of ions."),
            bold("Water") + &plain(" is covalent."),
            bold("These lines"),
            bold("are all in bold."),
        ]);
        assert_eq!(
            read("Soft.docx", &[word(&body)])?,
            [
                "**Ionic bonds**\nA metal gives electrons.\n\n**Covalent bonds**\nThey share electrons.\n\n\
                 **Metallic bonds**\nElectrons move freely.\n\n**Salt:** made of ions.\nWater is covalent.\n\
                 These lines\nare all in bold."
            ]
        );
        Ok(())
    }

    #[test]
    fn a_text_box_does_not_cut_a_sentence() -> Result<()> {
        let run = |words: &str| format!("<w:r><w:t xml:space=\"preserve\">{words}</w:t></w:r>");
        let a_box = |words: &str| {
            format!(
                "<w:r><w:txbxContent><w:p>{}</w:p></w:txbxContent></w:r>",
                run(words)
            )
        };
        let body = [
            a_box("WEEK 3"),
            a_box("Look!") + &run("The heart has ") + &a_box("Not three.") + &run("four chambers."),
            run("Valves keep it going."),
        ];
        let body = body.map(|p| format!("<w:p>{p}</w:p>")).concat();
        let wanted =
            "WEEK 3\nLook!\nThe heart has four chambers.\nNot three.\nValves keep it going.";
        assert_eq!(read("Boxes.docx", &[word(&body)])?, [wanted]);
        Ok(())
    }

    #[test]
    fn a_table_of_boxes_reads_like_any_text() -> Result<()> {
        let cell = |bold: &str, text: &str| {
            let p = |look: &str, words: &str| {
                format!("<w:p><w:r><w:rPr>{look}</w:rPr><w:t>{words}</w:t></w:r></w:p>")
            };
            format!("<w:tc>{}{}</w:tc>", p("<w:b/>", bold), p("", text))
        };
        let body = format!(
            "<w:tbl><w:tr>{}{}</w:tr></w:tbl>",
            cell("Mitosis", "Two equal cells."),
            cell("Meiosis", "Four sex cells.")
        );
        let wanted = "**Mitosis**\nTwo equal cells.\n\n**Meiosis**\nFour sex cells.";
        assert_eq!(read("Boxes.docx", &[word(&body)])?, [wanted]);
        let lines = "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Slide 1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>______________</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
        let wanted = "| Slide 1 |  |\n| --- | --- |";
        assert_eq!(read("Lines.docx", &[word(lines)])?, [wanted]);
        Ok(())
    }

    #[test]
    fn a_paragraph_that_begins_with_its_name_keeps_it_in_bold() -> Result<()> {
        let line = |bold: &str, plain: &str| {
            format!(
                r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">{bold}</w:t></w:r><w:r><w:t xml:space="preserve">{plain}</w:t></w:r></w:p>"#
            )
        };
        let body = line("Encoding. ", "Turning what we see into memory.")
            + &line("Storage", ": keeping it.")
            + &line("Retrieval", " – getting it back.")
            + &line("What is it?", " A store.")
            + &line("Three", " words matter here.")
            + &line("1.", " Aim")
            + &line("Theorem 2", " (Ratio test). It converges.")
            + &line("Table 3", " (see below) has all of them.")
            + &line(
                "This is a whole sentence that goes on for longer than any name would.",
                " So.",
            );
        let wanted = "**Encoding.** Turning what we see into memory.\n**Storage:** keeping it.\n\
                      **Retrieval** – getting it back.\n**What is it?** A store.\n\
                      Three words matter here.\n1. Aim\n\
                      **Theorem 2 (Ratio test).** It converges.\n\
                      Table 3 (see below) has all of them.\n\
                      This is a whole sentence that goes on for longer than any name would. So.";
        assert_eq!(read("Names.docx", &[word(&body)])?, [wanted]);
        Ok(())
    }

    #[test]
    fn crossed_out_words_say_so_and_hidden_ones_stay_out() -> Result<()> {
        let run = |look: &str, words: &str| {
            format!(r#"<w:r><w:rPr>{look}</w:rPr><w:t>{words}</w:t></w:r>"#)
        };
        let body = [
            "<w:p>".to_string(),
            run("<w:strike/>", "Plants eat "),
            run("<w:b/><w:strike/>", "soil. "),
            run(r#"<w:strike w:val="0"/>"#, "They eat light."),
            run("<w:vanish/>", "Ask Ms. Lee"),
            "</w:p>".into(),
        ]
        .concat();
        let pages = read("Plants.docx", &[word(&body)])?;
        assert_eq!(pages, ["~~Plants eat soil.~~ They eat light."]);

        let slide = r#"<x xmlns:a="a"><a:p><a:r><a:rPr strike="sngStrike"/><a:t>Old</a:t></a:r><a:r><a:rPr strike="noStrike"/><a:t> new</a:t></a:r></a:p></x>"#;
        let doc = Document::parse(slide)?;
        assert_eq!(Writer::default().text_of(doc.root_element()), "~~Old~~ new");
        Ok(())
    }

    #[test]
    fn what_stands_on_top_of_every_page_is_read_once() -> Result<()> {
        let body = "<w:p><w:r><w:t>In 1962 a war was near.</w:t></w:r></w:p>";
        for (top, wanted) in [
            (
                "HIST 204: The Cold War",
                "\n\nAt the top of each page: HIST 204: The Cold War",
            ),
            ("Meyer 3", ""),
            ("Page 1 of 9", ""),
            ("a war was near", ""),
        ] {
            let header =
                format!(r#"<w:hdr xmlns:w="w"><w:p><w:r><w:t>{top}</w:t></w:r></w:p></w:hdr>"#);
            let list = links(&[
                ("rId1", "header", "header1.xml"),
                ("rId2", "header", "header2.xml"),
            ]);
            let pages = read(
                "Cuba.docx",
                &[
                    word(body),
                    ("word/_rels/document.xml.rels", list),
                    ("word/header1.xml", header.clone()),
                    ("word/header2.xml", header),
                ],
            )?;
            assert_eq!(pages, [format!("In 1962 a war was near.{wanted}")]);
            assert_eq!(without_top(&pages[0]), "In 1962 a war was near.");
        }
        Ok(())
    }

    #[test]
    fn a_paragraph_whose_end_was_deleted_goes_on_with_the_next() -> Result<()> {
        let mark = |kind: &str| format!("<w:pPr><w:rPr><w:{kind}/></w:rPr></w:pPr>");
        let gone = "<w:del><w:r><w:delText>Gone.</w:delText></w:r></w:del>";
        let words = |w: &str| format!("<w:r><w:t>{w}</w:t></w:r>");
        let body = [
            format!("<w:p>{}{}</w:p>", mark("del"), words("The king")),
            format!("<w:p>{}{gone}</w:p>", mark("del")),
            format!("<w:p>{}</w:p>", words(" fled.")),
            format!("<w:p>{}{gone}</w:p>", mark("del")),
            format!("<w:p>{}{}</w:p>", mark("ins"), words("He came back.")),
            format!("<w:p>{}{}</w:p>", mark("del"), words("The end.")),
        ]
        .concat();
        let pages = read("King.docx", &[word(&body)])?;
        assert_eq!(pages, ["The king fled.\nHe came back.\nThe end."]);
        Ok(())
    }

    #[test]
    fn lists_and_tables_in_a_cell_stay_readable() -> Result<()> {
        let line = |words: &str| format!("<w:p><w:r><w:t>{words}</w:t></w:r></w:p>");
        let table = |rows: &[&[String]]| {
            let cells = |row: &&[String]| -> String {
                row.iter().map(|c| format!("<w:tc>{c}</w:tc>")).collect()
            };
            let rows = rows.iter().map(|r| format!("<w:tr>{}</w:tr>", cells(r)));
            format!("<w:tbl>{}</w:tbl>", rows.collect::<String>())
        };
        let inner = table(&[&[line("Gas"), line("fast")], &[line("Solid"), line("slow")]]);
        let list = ["- Root", "- Leaf", "1. First", "3.5 cm"]
            .map(line)
            .concat();
        let both = table(&[&[line("State") + &inner + &line(""), list]]);
        assert_eq!(
            read("States.docx", &[word(&both)])?,
            [
                "| State<br>Gas, fast<br>Solid, slow | - Root<br>- Leaf<br>1. First 3.5 cm |\n| --- | --- |"
            ]
        );
        // A frame around a table isn't a table.
        let framed = table(&[&[line("States") + &inner + &line("")]]);
        assert_eq!(
            read("States.docx", &[word(&framed)])?,
            [
                "States\n\n\n| Gas | fast |\n| --- | --- |\n| Solid | slow |"
                    .replace("\n\n\n", "\n\n")
            ]
        );
        Ok(())
    }

    #[test]
    fn a_large_first_letter_belongs_to_its_word() -> Result<()> {
        let body = r#"<w:p><w:pPr><w:framePr w:dropCap="drop" w:lines="3"/></w:pPr><w:r><w:t>P</w:t></w:r></w:p>
            <w:p><w:r><w:t>lants make sugar.</w:t></w:r></w:p><w:p><w:r><w:t>They need light.</w:t></w:r></w:p>"#;
        assert_eq!(
            read("Plants.docx", &[word(body)])?,
            ["Plants make sugar.\nThey need light."]
        );
        Ok(())
    }

    #[test]
    fn headings_that_are_made_by_hand_stand_apart() -> Result<()> {
        let run = |style: &str, words: &str| {
            format!("<w:p><w:r><w:rPr>{style}</w:rPr><w:t>{words}</w:t></w:r></w:p>")
        };
        let text = "The state was deep in debt after the war, and bread had become so expensive \
            that many people could not pay for it.";
        let small = r#"<w:sz w:val="22"/>"#;
        let body = [
            run(r#"<w:sz w:val="28"/>"#, "Causes"),
            run(small, text),
            run(r#"<w:u w:val="single"/>"#, "Estates General"),
            run(small, text),
            run(r#"<w:u w:val="none"/>"#, "The Terror"),
            run(small, text),
            run(r#"<w:sz w:val="24"/>"#, "Short"),
            run(small, "Nothing."),
        ];
        assert_eq!(
            read("Hand.docx", &[word(&body.concat())])?,
            [format!(
                "**Causes**\n{text}\n\n**Estates General**\n{text}\n\nThe Terror\n{text}\nShort\nNothing."
            )]
        );
        Ok(())
    }

    #[test]
    fn small_letters_above_a_word_stay_out_of_it() -> Result<()> {
        let run = |words: &str| format!("<w:r><w:t>{words}</w:t></w:r>");
        let above = |word: &str, said: &str| {
            format!(
                "<w:r><w:ruby><w:rubyPr/><w:rt>{}</w:rt><w:rubyBase>{}</w:rubyBase></w:ruby></w:r>",
                run(said),
                run(word)
            )
        };
        let line = [
            above("東", "とう"),
            above("京", "きょう"),
            run("で"),
            above("食", "た"),
            run("べる。"),
            above("食", "た"),
            run("べた。"),
        ];
        let body = format!("<w:p>{}</w:p><w:p>{}</w:p>", line.concat(), run("rt"));
        assert_eq!(
            read("Japanese.docx", &[word(&body)])?,
            ["東京で食べる。食べた。 (東京 とうきょう, 食 た)\nrt"]
        );
        Ok(())
    }

    #[test]
    fn a_document_keeps_its_numbers_and_wide_cells() -> Result<()> {
        let line = |level: usize, words: &str| {
            format!(
                r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{words}</w:t></w:r></w:p>"#
            )
        };
        let cell = |wide: usize, words: &str| {
            format!(
                r#"<w:tc><w:tcPr><w:gridSpan w:val="{wide}"/></w:tcPr><w:p><w:r><w:t>{words}</w:t></w:r></w:p></w:tc>"#
            )
        };
        let row = |cells: &[String]| format!("<w:tr>{}</w:tr>", cells.concat());
        let heading = |words: &str| {
            format!(
                r#"<w:p><w:pPr><w:pStyle w:val="H2"/></w:pPr><w:r><w:t>{words}</w:t></w:r></w:p>"#
            )
        };
        let body = [
            heading("Membranes"),
            heading("Transport"),
            line(0, "Name the phases"),
            line(1, "of mitosis"),
            line(1, "of meiosis"),
            line(0, "Draw a cell"),
            "<w:tbl>".into(),
            row(&[cell(2, "Morning")]),
            row(&[cell(1, "Mon"), cell(1, "Bio"), cell(1, "Lab")]),
            "</w:tbl>".into(),
        ]
        .concat();
        let lists = r#"<w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="0">
            <w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
            <w:lvl w:ilvl="1"><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%2)"/></w:lvl></w:abstractNum>
            <w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="1"><w:lvlText w:val="%1.%2"/></w:lvl></w:abstractNum>
            <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
            <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#;
        let styles = r#"<w:styles xmlns:w="w"><w:style w:styleId="H2"><w:name w:val="heading 2"/>
            <w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="2"/></w:numPr></w:pPr></w:style></w:styles>"#;
        let pages = read(
            "Quiz.docx",
            &[
                word(&body),
                ("word/numbering.xml", lists.to_string()),
                ("word/styles.xml", styles.to_string()),
            ],
        )?;
        assert_eq!(
            pages,
            [
                "## 1.1 Membranes\n\n## 1.2 Transport\n1. Name the phases\n  a) of mitosis\n  b) of meiosis\n2. Draw a cell\n\n\
              | Morning |  |  |\n| --- | --- | --- |\n| Mon | Bio | Lab |"
            ]
        );
        Ok(())
    }

    #[test]
    fn a_cell_merged_downwards_is_repeated() -> Result<()> {
        let word_cell = |merge: &str, words: &str| {
            format!("<w:tc><w:tcPr>{merge}</w:tcPr><w:p><w:r><w:t>{words}</w:t></w:r></w:p></w:tc>")
        };
        let (start, more) = (r#"<w:vMerge w:val="restart"/>"#, "<w:vMerge/>");
        let body = [
            "<w:tbl><w:tr>",
            &word_cell("", "Part"),
            &word_cell("", "Bone"),
            "</w:tr><w:tr>",
            &word_cell(start, "Arm"),
            &word_cell("", "Ulna"),
            "</w:tr><w:tr>",
            &word_cell(more, ""),
            &word_cell("", "Radius"),
            // Nothing of its own, so it isn't a row to read.
            "</w:tr><w:tr>",
            &word_cell(more, ""),
            &word_cell("", ""),
            // Empty, but not merged.
            "</w:tr><w:tr>",
            &word_cell("", ""),
            &word_cell("", "Femur"),
            "</w:tr></w:tbl>",
        ]
        .concat();
        let table =
            "| Part | Bone |\n| --- | --- |\n| Arm | Ulna |\n| Arm | Radius |\n|  | Femur |";
        assert_eq!(read("Bones.docx", &[word(&body)])?, [table]);
        let long = "Arm and what is in it. ".repeat(9);
        let pages = read("Long.docx", &[word(&body.replace("Arm", &long))])?;
        assert_eq!(pages[0].matches(long.trim()).count(), 1);

        let cell = |merge: &str, words: &str| {
            format!(
                "<a:tc {merge}><a:txBody><a:p><a:r><a:t>{words}</a:t></a:r></a:p></a:txBody></a:tc>"
            )
        };
        let rows = [
            "<a:tbl><a:tr>",
            &cell(r#"rowSpan="2" gridSpan="2""#, "Arm"),
            &cell(r#"rowSpan="2" hMerge="1""#, ""),
            &cell("", "Ulna"),
            "</a:tr><a:tr>",
            &cell(r#"gridSpan="2" vMerge="1""#, ""),
            &cell(r#"hMerge="1" vMerge="1""#, ""),
            &cell("", "Radius"),
            "</a:tr></a:tbl>",
        ]
        .concat();
        let doc = format!(r#"<x xmlns:a="a">{rows}</x>"#);
        let doc = Document::parse(&doc)?;
        let mut out = String::new();
        Writer::default().write(doc.root_element(), 0, &mut out);
        assert_eq!(
            out.trim(),
            "| Arm |  | Ulna |\n| --- | --- | --- |\n| Arm |  | Radius |"
        );
        Ok(())
    }

    #[test]
    fn slides_come_in_their_order_with_what_the_teacher_said() -> Result<()> {
        let main = r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId1"/></p:sldIdLst></p:presentation>"#;
        let first = shape(
            "body",
            r#"<a:p><a:r><a:t>Light</a:t></a:r></a:p><a:p><a:pPr lvl="1"/><a:r><a:t>Water splits</a:t></a:r></a:p><a:p><a:pPr lvl="1"/></a:p>"#,
        ) + &shape(
            "title",
            "<a:p><a:r><a:t>Photo</a:t></a:r><a:br/><a:r><a:t>synthesis</a:t></a:r></a:p>",
        ) + &shape("sldNum", "<a:p><a:fld><a:t>1</a:t></a:fld></a:p>")
            + r#"<p:pic><p:nvPicPr><p:cNvPr id="3" descr="A leaf&#10;AI-generated content may be incorrect."/></p:nvPicPr></p:pic>"#
            + r#"<p:pic><p:nvPicPr><p:cNvPr id="4" descr="C:\\My files\\leaf 2.jpg"/></p:nvPicPr></p:pic>"#;
        let notes = shape("body", "<a:p><a:r><a:t>On every exam</a:t></a:r></a:p>")
            + &shape("sldNum", "<a:p><a:r><a:t>1</a:t></a:r></a:p>");
        let pages = read(
            "Lecture.pptx",
            &[
                ("ppt/presentation.xml", main.to_string()),
                (
                    "ppt/_rels/presentation.xml.rels",
                    links(&[("rId1", "slide", "slides/slide1.xml"), ("rId2", "slide", "/ppt/slides/slide2.xml")]),
                ),
                ("ppt/slides/slide1.xml", sheet("")),
                ("ppt/slides/slide2.xml", sheet(&first)),
                (
                    "ppt/slides/_rels/slide2.xml.rels",
                    links(&[
                        ("rId1", "notesSlide", "../notesSlides/notesSlide1.xml"),
                        ("rId2", "diagramData", "../diagrams/data1.xml"),
                    ]),
                ),
                ("ppt/notesSlides/notesSlide1.xml", sheet(&notes)),
                (
                    "ppt/diagrams/data1.xml",
                    r#"<d:dataModel xmlns:d="d" xmlns:a="a"><d:t><a:p><a:r><a:t>Sugar</a:t></a:r></a:p></d:t></d:dataModel>"#.to_string(),
                ),
            ],
        )?;
        assert_eq!(
            pages,
            [
                "# Photo synthesis\n\nLight\n  - Water splits\n\n[Picture: A leaf]\n\n[Picture]\n\n\
                 - Sugar\n\nSpeaker notes:\nOn every exam",
                ""
            ]
        );
        Ok(())
    }

    #[test]
    fn arrows_greek_letters_powers_and_footnotes_stay() -> Result<()> {
        let run =
            |style: &str, text: &str| format!("<w:r><w:rPr>{style}</w:rPr><w:t>{text}</w:t></w:r>");
        let raised = r#"<w:vertAlign w:val="superscript"/>"#;
        let lowered = r#"<w:vertAlign w:val="subscript"/>"#;
        let greek = r#"<w:rFonts w:ascii="Symbol" w:hAnsi="Symbol"/>"#;
        let body = [
            "<w:p>".to_string(),
            run("", "Heat "),
            r#"<w:r><w:sym w:font="Wingdings" w:char="F0E0"/></w:r>"#.into(),
            run("", " more "),
            run(greek, "DG"),
            r#"<w:r><w:footnoteReference w:id="2"/></w:r></w:p><w:p>"#.into(),
            run("", "6.02 × 10"),
            run(raised, "2") + &run(raised, "3"),
            run("", " Ca"),
            run(raised, "2+"),
            run("", " on the 1"),
            run(raised, "st"),
            run("", " day, H"),
            run(lowered, "2"),
            run("", "O, x"),
            run(r#"<w:position w:val="8"/>"#, "n"),
            run("", ", 1010"),
            run(lowered, "2"),
            run("", ", log"),
            run(lowered, "2"),
            run("", "8, lim"),
            run(lowered, "x→0"),
            run("", ", 2"),
            run(raised, "n") + &run(raised, "+1"),
            run("", ", 2"),
            run(raised, "2n"),
            run("", ", A"),
            run(raised, "T"),
            run("", ", e"),
            run(raised, "iθ"),
            run("", ", f"),
            run(raised, "(n)"),
            run("", ", F"),
            run(lowered, "n") + &run(lowered, "−1"),
            run("", ", k"),
            run(lowered, "−1"),
            run("", ", H"),
            run(lowered, "2(g)"),
            r#"<w:r><w:endnoteReference w:id="2"/></w:r></w:p>"#.into(),
        ];
        let notes = |list: &str, text: &str| {
            format!(
                r#"<w:{list}s xmlns:w="w"><w:{list} w:id="0"><w:p/></w:{list}><w:{list} w:id="2"><w:p><w:r><w:{list}Ref/></w:r>{}</w:p></w:{list}></w:{list}s>"#,
                run("", text)
            )
        };
        let pages = read(
            "Energy.docx",
            &[
                word(&body.concat()),
                ("word/footnotes.xml", notes("footnote", " At 298 K")),
                ("word/endnotes.xml", notes("endnote", "Atkins, p. 12")),
            ],
        )?;
        assert_eq!(
            pages,
            [
                "Heat → more ΔΓ[1]\n6.02 × 10^23 Ca^2+ on the 1st day, H2O, x^n, 1010_2, log_2 8, lim_(x→0), 2^(n+1), 2^(2n), A^T, e^iθ, f^(n), F_(n−1), k_−1, H2(g)[2]\n\n\
              Footnotes:\n[1] At 298 K\n[2] Atkins, p. 12"
            ]
        );

        let arrow = r#"<a:sym typeface="Wingdings"/>"#;
        let slide = shape(
            "body",
            &format!(
                r#"<a:p><a:r><a:t>Glucose </a:t></a:r><a:r><a:rPr>{arrow}</a:rPr><a:t>à 2 pyruvate, déjà vu</a:t></a:r><a:r><a:rPr baseline="30000"/><a:t>-1</a:t></a:r></a:p>"#
            ),
        );
        let main = r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#;
        let pages = read(
            "Glycolysis.pptx",
            &[
                ("ppt/presentation.xml", main.to_string()),
                (
                    "ppt/_rels/presentation.xml.rels",
                    links(&[("rId1", "slide", "slides/slide1.xml")]),
                ),
                ("ppt/slides/slide1.xml", sheet(&slide)),
            ],
        )?;
        assert_eq!(pages, ["Glucose → 2 pyruvate, déjà vu^-1"]);
        Ok(())
    }

    #[test]
    fn formulas_keep_their_meaning() -> Result<()> {
        let r = |t: &str| format!("<m:r><m:t>{t}</m:t></m:r>");
        let squared = format!(
            "<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup>",
            r("𝑏"),
            r("2")
        );
        let body = format!(
            r#"<w:p><w:r><w:t>So </w:t></w:r><m:oMath><m:f><m:num>{}<m:rad><m:radPr/><m:deg/><m:e>{squared}{}</m:e></m:rad></m:num><m:den>{}</m:den></m:f></m:oMath></w:p>
            <w:p><m:oMath><m:nary><m:naryPr><m:chr m:val="∑"/></m:naryPr><m:sub>{}</m:sub><m:sup>{}</m:sup><m:e>{}</m:e></m:nary></m:oMath></w:p>"#,
            r("-b±"),
            r("-4ac"),
            r("2a"),
            r("i=1"),
            r("𝟗"),
            r("𝛼"),
        );
        assert_eq!(
            read("Maths.docx", &[word(&body)])?,
            ["So (-b±√(b^2-4ac))/(2a)\n∑_(i=1)^9 α"]
        );
        Ok(())
    }

    #[test]
    fn signs_around_a_letter_stay_in_a_formula() -> Result<()> {
        let e = |t: &str| format!("<m:e><m:r><m:t>{t}</m:t></m:r></m:e>");
        for (formula, says) in [
            (
                format!(
                    r#"<m:acc><m:accPr><m:chr m:val="&#x20D7;"/></m:accPr>{}</m:acc>"#,
                    e("F")
                ),
                "F\u{20d7}",
            ),
            (format!("<m:acc><m:accPr/>{}</m:acc>", e("y")), "y\u{302}"),
            (
                format!(
                    r#"<m:bar><m:barPr><m:pos m:val="top"/></m:barPr>{}</m:bar>"#,
                    e("x")
                ),
                "x\u{305}",
            ),
            (
                r#"<m:d><m:dPr/><m:e><m:f><m:fPr><m:type m:val="noBar"/></m:fPr><m:num><m:r><m:t>n</m:t></m:r></m:num><m:den><m:r><m:t>k</m:t></m:r></m:den></m:f></m:e></m:d>"#.into(),
                "(n choose k)",
            ),
            (
                format!(
                    "<m:sPre><m:sPrePr/><m:sub><m:r><m:t>6</m:t></m:r></m:sub><m:sup><m:r><m:t>14</m:t></m:r></m:sup>{}</m:sPre>",
                    e("C")
                ),
                "^14_6C",
            ),
            (
                format!("<m:eqArr>{}{}</m:eqArr>", e("x&amp;=2"), e("y&amp;=3")),
                "x=2; y=3",
            ),
            (format!("<m:eqArr>{}</m:eqArr>", e("E=mc#(1)")), "E=mc (1)"),
            // As LaTeX does it.
            (
                format!(
                    "<m:m><m:mr>{}{}</m:mr><m:mr>{}{}</m:mr></m:m>",
                    e("x"), e("=2y+1"), e(""), e("+3")
                ),
                "x =2y+1; +3",
            ),
            (format!("<m:m><m:mr>{}{}</m:mr></m:m>", e("1"), e("−2")), "1, −2"),
            (
                "<m:r><m:t>2x</m:t></m:r><m:r><m:t>ln</m:t></m:r><m:r><m:t>x</m:t></m:r><m:r><m:t>+</m:t></m:r><m:r><m:t>\u{200b}</m:t></m:r><m:r><m:t>dx</m:t></m:r>".into(),
                "2x ln x+dx",
            ),
        ] {
            let body = format!("<w:p><m:oMath>{formula}</m:oMath></w:p>");
            assert_eq!(read("Maths.docx", &[word(&body)])?, [says]);
        }
        Ok(())
    }

    #[test]
    fn comments_in_the_margin_are_read() -> Result<()> {
        let links = |target: &str, id: &str| {
            format!(
                r#"<Relationships><Relationship Id="{id}" Type="http://x/relationships/comments" Target="{target}"/></Relationships>"#
            )
        };
        let long = "Osmosis ".repeat(20);
        let body = format!(
            r#"<w:p><w:r><w:t>The </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>cell </w:t></w:r><w:r><w:t>wall</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>
            <w:commentRangeStart w:id="1"/><w:p><w:r><w:t>{long}</w:t></w:r></w:p><w:commentRangeEnd w:id="1"/>"#
        );
        let said = r#"<w:comments xmlns:w="w"><w:comment w:id="0" w:author="Ms Lee"><w:p><w:r><w:t>Animal cells have none.</w:t></w:r></w:p><w:p><w:r><w:t>Look again</w:t></w:r></w:p></w:comment><w:comment w:id="1"><w:p><w:r><w:t>Too long</w:t></w:r></w:p></w:comment><w:comment w:id="7"><w:p><w:r><w:t>Good work</w:t></w:r></w:p></w:comment><w:comment w:id="8"><w:p/></w:comment></w:comments>"#;
        let pages = read(
            "Essay.docx",
            &[
                word(&body),
                (
                    "word/_rels/document.xml.rels",
                    links("comments.xml", "rId1"),
                ),
                ("word/comments.xml", said.into()),
            ],
        )?;
        let start = "Osmosis ".repeat(8)[..60].to_string();
        assert_eq!(
            pages,
            [format!(
                "The cell wall\n{}\n\nComment on \"cell wall\": Animal cells have none. Look again\n\
                 Comment on \"{start}…\": Too long\nComment: Good work",
                long.trim_end()
            )]
        );

        let main = r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#;
        for said in [
            r#"<p:cmLst xmlns:p="p"><p:cm authorId="0"><p:pos x="1" y="1"/><p:text>Which cell?</p:text></p:cm><p:cm><p:text>A plant's</p:text></p:cm></p:cmLst>"#,
            r#"<c:cmLst xmlns:c="c" xmlns:a="a"><c:cm id="{1}"><c:replyLst><c:reply id="{2}"><c:txBody><a:p><a:r><a:t>A plant's</a:t></a:r></a:p></c:txBody></c:reply></c:replyLst><c:txBody><a:p><a:r><a:t>Which cell?</a:t></a:r></a:p></c:txBody></c:cm></c:cmLst>"#,
        ] {
            let pages = read(
                "Cells.pptx",
                &[
                    ("ppt/presentation.xml", main.to_string()),
                    (
                        "ppt/_rels/presentation.xml.rels",
                        r#"<Relationships><Relationship Id="rId1" Type="x/slide" Target="slides/slide1.xml"/></Relationships>"#.into(),
                    ),
                    ("ppt/slides/slide1.xml", sheet(&shape("title", "<a:p><a:r><a:t>Cells</a:t></a:r></a:p>"))),
                    ("ppt/slides/_rels/slide1.xml.rels", links("../comments/comment1.xml", "rId2")),
                    ("ppt/comments/comment1.xml", said.into()),
                ],
            )?;
            assert_eq!(
                pages,
                ["# Cells\n\nComment: Which cell?\nComment: A plant's"]
            );
        }
        Ok(())
    }

    #[test]
    fn strange_files_are_refused_and_do_not_stop_eru() -> Result<()> {
        let deep = "<w:a>".repeat(900) + "<w:t>far down</w:t>" + &"</w:a>".repeat(900);
        assert_eq!(read("deep.docx", &[word(&deep)])?, [""]);
        // Two gigabytes of nothing fit in a small zip file. This one stops far before that.
        let huge = word(&" ".repeat(MOST_IN_A_PART as usize));
        assert!(read("huge.docx", &[huge]).is_err());
        assert!(read("empty.docx", &[]).is_err());

        let dir = tempfile::tempdir()?;
        let path = dir.path().join("half.pptx");
        std::fs::write(&path, b"PK\x03\x04 and no more")?;
        assert!(pages(&path).is_err());
        Ok(())
    }

    #[test]
    fn what_is_read_in_pictures_comes_behind_the_slide() {
        let own = format!("# Cells\n\n{IN_PICTURES}\n{NOT_YET}");
        assert_eq!(own_words(&own), "# Cells");
        let read = beside(&own, "nucleus").unwrap();
        assert_eq!(read, "# Cells\n\nIn the pictures:\nnucleus");
        assert_eq!(own_words(&read), read);
        // Read again, or the slide got other text.
        let newer = format!("# Plant cells\n\n{IN_PICTURES}\n{NOT_YET}");
        assert_eq!(
            beside(&newer, &read).unwrap(),
            "# Plant cells\n\nIn the pictures:\nnucleus"
        );
        assert_eq!(beside(&own, "").unwrap(), "# Cells");
        assert_eq!(beside("# Cells", "nucleus"), None);
        // Little text, much text, and much text with something written on it.
        assert!(matters(&own));
        let long = "Words ".repeat(50);
        assert!(!matters(&format!("{long}\n\n{IN_PICTURES}\n{NOT_YET}")));
        assert!(matters(&format!("{long}\n\n{BY_HAND}\n{NOT_YET}")));
    }

    #[test]
    fn only_the_words_in_a_picture_are_kept() {
        let photo = "Bus stop\n<figure>\n### Bus\n*Type: photo*\n\nL'image montre un bus.\n</figure>\n![image](image_1.png)";
        assert_eq!(only_words(photo), "Bus stop");
        let diagram = "<figure>\n### Figure – Cell\n*Type: diagram*\n\nIt shows a cell. The labels are \"wall,\" \"nucleus\" and \"wall\".\n</figure>";
        assert_eq!(only_words(diagram), "wall\nnucleus");
        assert_eq!(only_words("<figure>Time (s)</figure>"), "Time (s)");
    }
}
