//! Word documents and PowerPoint slides as text. Both are zip files with XML inside, so Office
//! isn't needed. Pictures and drawings are left out, with a sign where they were.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use anyhow::{Context, Result, bail};
use roxmltree::{Document, Node};
use zip::ZipArchive;

/// More XML than this isn't text someone wrote. A long textbook has about 10 MB.
const MOST_IN_A_PART: u64 = 40_000_000;
const MOST_IN_A_FILE: u64 = 200_000_000;
/// Text inside more boxes than this is left out, because each one takes room on the stack.
const DEEPEST: usize = 200;

/// The pages of a file: a slide is a page, and a document is one long page, like a Markdown note.
pub fn pages(path: &Path) -> Result<Vec<String>> {
    let mut file = Parts::open(path)?;
    if is_slides(path) {
        slides(&mut file)
    } else {
        Ok(vec![document(&mut file)?])
    }
}

pub fn is_office(path: &Path) -> bool {
    is_slides(path) || has_extension(path, "docx")
}

fn is_slides(path: &Path) -> bool {
    has_extension(path, "pptx")
}

fn has_extension(path: &Path, wanted: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(wanted))
}

struct Parts {
    zip: ZipArchive<BufReader<File>>,
    left: u64,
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

    /// The words in the diagrams (SmartArt) of a part. They are kept outside of it.
    fn diagrams(&mut self, links: &HashMap<String, Link>) -> Result<Vec<String>> {
        let mut names: Vec<&str> = links
            .values()
            .filter(|l| l.kind == "diagramData" && self.has(&l.to))
            .map(|l| l.to.as_str())
            .collect();
        names.sort();
        let mut out = vec![];
        for name in names {
            let xml = self.read(name)?;
            let words = Writer::default().text_of(Document::parse(&xml)?.root_element());
            let lines = words.lines().map(str::trim).filter(|l| !l.is_empty());
            out.extend(lines.map(|l| format!("- {}", l.trim_start_matches("- "))));
        }
        Ok(out)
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

fn document(file: &mut Parts) -> Result<String> {
    let main = "word/document.xml";
    let xml = file.read(main)?;
    let doc = Document::parse(&xml)?;
    let styles = if file.has("word/styles.xml") {
        styles(&file.read("word/styles.xml")?)?
    } else {
        HashMap::new()
    };
    let links = file.links(main)?;
    let mut text = Writer { styles }.text_of(doc.root_element());
    for line in file.diagrams(&links)? {
        text += &format!("\n{line}");
    }
    Ok(text)
}

fn slides(file: &mut Parts) -> Result<Vec<String>> {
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
    order.into_iter().map(|name| slide(file, name)).collect()
}

fn slide(file: &mut Parts, name: &str) -> Result<String> {
    let xml = file.read(name)?;
    let links = file.links(name)?;
    let doc = Document::parse(&xml)?;
    let (titles, rest): (Vec<_>, Vec<_>) = shapes(&doc)
        .into_iter()
        .partition(|s| matches!(placeholder(*s), Some("title" | "ctrTitle")));
    let writer = Writer::default();
    let mut parts = vec![];
    for title in titles {
        let words = one_line(&writer.text_of(title));
        if !words.is_empty() {
            parts.push(format!("# {words}"));
        }
    }
    parts.extend(rest.into_iter().map(|s| writer.text_of(s)));
    parts.push(file.diagrams(&links)?.join("\n"));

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
    parts.retain(|p| !p.is_empty());
    Ok(parts.join("\n\n"))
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
    styles: HashMap<String, Style>,
}

impl Writer {
    fn text_of(&self, node: Node) -> String {
        let mut out = String::new();
        self.write(node, 0, &mut out);
        let mut text = String::new();
        // Empty paragraphs are how many people make space. One empty line is enough.
        for line in out.lines().map(str::trim_end) {
            if !line.is_empty() || !(text.is_empty() || text.ends_with("\n\n")) {
                text += line;
                text.push('\n');
            }
        }
        text.trim_end().to_string()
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
                self.paragraph(node, &words, out);
            }
            "tbl" => self.table(node, depth, out),
            "t" if node.first_element_child().is_none() => {
                out.push_str(node.text().unwrap_or_default());
            }
            "tab" => out.push(' '),
            "br" | "cr" => out.push('\n'),
            "noBreakHyphen" => out.push('-'),
            "oMath" => out.push_str(&formula(node, 0)),
            "pic" => picture(node, out),
            "chart" => out.push_str("[Chart]"),
            // The same thing twice, for new and for old versions of Office.
            "AlternateContent" => {
                if let Some(first) = child(node, "Choice").or_else(|| child(node, "Fallback")) {
                    self.write(first, depth + 1, out);
                }
            }
            // Settings, and text that was moved somewhere else.
            "pPr" | "rPr" | "tblPr" | "moveFrom" => {}
            _ => inner(out),
        }
    }

    fn paragraph(&self, node: Node, words: &str, out: &mut String) {
        let about = child(node, "pPr");
        let style = about
            .and_then(|p| child(p, "pStyle"))
            .and_then(|s| self.styles.get(value(s, "val")?).copied());
        let numbered = about.and_then(|p| child(p, "numPr"));
        let level = match (numbered, about) {
            (Some(n), _) => child(n, "ilvl").and_then(|l| value(l, "val")),
            (None, Some(p)) => p.attribute("lvl"),
            _ => None,
        };
        let level: usize = level.and_then(|l| l.parse().ok()).unwrap_or(0).min(8);
        // A text box stands inside a paragraph and has paragraphs of its own.
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        match outline(node).map(Style::Heading).or(style) {
            Some(Style::Contents) => return,
            Some(Style::Heading(n)) if !words.trim().is_empty() => {
                *out += &format!("\n{} {}\n", "#".repeat(n.min(6)), one_line(words));
                return;
            }
            Some(Style::Heading(_)) => {}
            style => {
                let listed = style.is_some() || numbered.is_some() || level > 0;
                if listed && !words.trim().is_empty() {
                    *out += &format!("{}- ", "  ".repeat(level));
                }
            }
        }
        out.push_str(words);
        out.push('\n');
    }

    fn table(&self, node: Node, depth: usize, out: &mut String) {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        let mut first = true;
        for row in unwrapped(node, "tr") {
            let cells: Vec<String> = unwrapped(row, "tc")
                .into_iter()
                .map(|cell| {
                    let mut words = String::new();
                    self.write(cell, depth + 1, &mut words);
                    one_line(&words).replace('|', "\\|")
                })
                .collect();
            if cells.iter().all(String::is_empty) {
                continue;
            }
            *out += &format!("| {} |\n", cells.join(" | "));
            if first {
                *out += &format!("|{}\n", " --- |".repeat(cells.len()));
                first = false;
            }
        }
        out.push('\n');
    }
}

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

/// A picture as "[Picture: what its maker wrote about it]".
fn picture(node: Node, out: &mut String) {
    // Word writes the description on the drawing around the picture.
    let around = node.ancestors().find(|n| named(n, "drawing"));
    let about = around
        .and_then(|d| inside(d, "docPr"))
        .or_else(|| inside(node, "cNvPr"))
        .and_then(|n| n.attribute("descr"))
        .map(one_line)
        .unwrap_or_default();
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
    if about.is_empty() || is_file {
        out.push_str("[Picture]");
    } else {
        *out += &format!("[Picture: {about}]");
    }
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
        node.children()
            .filter(|c| c.is_element())
            .map(|c| formula(c, depth + 1))
            .collect()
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
        "t" => node.text().unwrap_or_default().chars().map(plain).collect(),
        "f" => format!("{}/{}", group("num"), group("den")),
        "sSup" => part("e") + &with("^", "sup"),
        "sSub" => part("e") + &with("_", "sub"),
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
                        cells.join(", ")
                    }
                })
                .collect();
            rows.join("; ")
        }
        name if name.ends_with("Pr") => String::new(),
        _ => all(),
    }
}

/// PowerPoint writes the x in a formula as "𝑥", a letter that a search for "x" doesn't find.
fn plain(letter: char) -> char {
    const GREEK: &str = "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΘΣΤΥΦΧΨΩ∇αβγδεζηθικλμνξοπρςστυφχψω∂ϵϑϰϕϱϖ";
    let code = letter as u32;
    let from = |first: char, place: u32| char::from_u32(first as u32 + place);
    let found = match code {
        0x210E => Some('h'),
        0x1D400..=0x1D6A3 => match (code - 0x1D400) % 52 {
            place @ 0..26 => from('A', place),
            place => from('a', place - 26),
        },
        0x1D6A8..=0x1D7C9 => GREEK.chars().nth(((code - 0x1D6A8) % 58) as usize),
        0x1D7CE..=0x1D7FF => from('0', (code - 0x1D7CE) % 10),
        _ => None,
    };
    found.unwrap_or(letter)
}

#[cfg(test)]
pub mod tests {
    use std::io::Write;

    use super::*;

    const LINK: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    pub fn write(path: &Path, parts: &[(&str, String)]) -> Result<()> {
        let mut zip = zip::ZipWriter::new(File::create(path)?);
        for (name, xml) in parts {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())?;
            zip.write_all(xml.as_bytes())?;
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

    fn links(list: &[(&str, &str, &str)]) -> String {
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

    fn sheet(shapes: &str) -> String {
        format!(
            r#"<p:sld xmlns:p="p" xmlns:a="a" xmlns:m="m" xmlns:mc="mc" xmlns:c="c"><p:cSld><p:spTree>{shapes}</p:spTree></p:cSld></p:sld>"#
        )
    }

    fn read(name: &str, parts: &[(&str, String)]) -> Result<Vec<String>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(name);
        write(&path, parts)?;
        pages(&path)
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
}
