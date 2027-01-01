//! Documents and slides of LibreOffice and OpenOffice (`.odt` and `.odp`), written down the way
//! Word's and PowerPoint's are. A file is a zip with one long XML in it, `content.xml`.

mod pictures;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use anyhow::Result;
use roxmltree::{Document, Node, NodeId};

use super::numbers::written;
use super::{
    COMMENT, DEEPEST, IN_PICTURES, NOT_YET, Parts, Sheet, WIDEST, cells, child, crossed_out,
    drawn_table, go_on, in_cell, inside, is_name, mathml, named, on_top, one_line, order,
    picture_of, signs, squeezed, tabs, value,
};

/// Lists have at most ten levels.
const LEVELS: usize = 10;

/// The text of a document with its pictures behind it, or of each slide with what is drawn on it.
pub fn pages(file: &mut Parts) -> Result<(Vec<String>, Vec<Sheet>)> {
    let xml = file.read("content.xml")?;
    let doc = Document::parse(&xml)?;
    let named_styles = if file.has("styles.xml") {
        file.read("styles.xml")?
    } else {
        "<none/>".into()
    };
    let mut writer = Writer {
        objects: objects(file, &doc)?,
        ..Default::default()
    };
    let named_styles = Document::parse(&named_styles)?;
    writer.read_styles(&named_styles);
    writer.read_styles(&doc);
    let body = inside(doc.root_element(), "body").unwrap_or(doc.root_element());
    let Some(slides) = child(body, "presentation") else {
        let (mut sheets, places) = pictures::in_document(file, body);
        writer.places = places;
        let mut text = writer.finish(vec![writer.text_of(body)]);
        let tops = named_styles.descendants().filter(|n| named(n, "header"));
        let tops = tops.filter(|n| n.parent().is_some_and(|p| named(&p, "master-page")));
        text += &on_top(&text, tops.map(|n| writer.text_of(n)).collect());
        let mut texts = vec![text];
        texts.resize(sheets.len() + 1, String::new());
        // The text itself has nothing drawn.
        sheets.insert(0, Sheet::empty());
        return Ok((texts, sheets));
    };
    let slides: Vec<Node> = slides.children().filter(|n| named(n, "page")).collect();
    let used = pictures::count(&slides);
    let (mut texts, mut sheets) = (vec![], vec![]);
    for slide in slides {
        let size = pictures::size_of(slide, &named_styles);
        let sheet = pictures::on_slide(file, slide, size, &used);
        let mut text = writer.slide(slide);
        if sheet.is_some() {
            let line = format!("{IN_PICTURES}\n{NOT_YET}");
            text = [text, line].join("\n\n").trim_start().to_string();
        }
        texts.push(text);
        sheets.push(sheet.unwrap_or_else(Sheet::empty));
    }
    Ok((texts, sheets))
}

/// Formulas and charts are files of their own in the zip.
fn objects(file: &mut Parts, doc: &Document) -> Result<HashMap<String, String>> {
    let mut found = HashMap::new();
    for object in doc.descendants().filter(|n| named(n, "object")) {
        let Some(link) = value(object, "href") else {
            continue;
        };
        let folder = link.trim_start_matches("./").trim_end_matches('/');
        let part = format!("{folder}/content.xml");
        if found.contains_key(link) || !file.has(&part) {
            continue;
        }
        let xml = file.read(&part)?;
        // One that is broken doesn't take the text of the others away.
        let Ok(doc) = Document::parse(&xml) else {
            continue;
        };
        let root = doc.root_element();
        let said = if named(&root, "math") {
            mathml::text(root)
        } else if let Some(chart) = inside(root, "chart").and_then(|c| inside(c, "chart")) {
            let title = child(chart, "title").map(|t| Writer::default().text_of(t));
            match title.map(|t| one_line(&t)).filter(|t| !t.is_empty()) {
                Some(title) => format!("[Chart: {title}]"),
                None => "[Chart]".into(),
            }
        } else {
            continue;
        };
        found.insert(link.to_string(), said);
    }
    Ok(found)
}

/// How the points of one level of a list are counted. Without a format they have a dot.
#[derive(Clone, Default)]
struct Level {
    format: Option<&'static str>,
    before: String,
    after: String,
    start: usize,
    /// "2.1" shows two levels.
    shown: usize,
}

/// A list the writer is in.
#[derive(Clone, Default)]
struct List {
    style: String,
    /// How many points each level has had.
    counts: Vec<usize>,
}

#[derive(Default)]
struct Writer {
    objects: HashMap<String, String>,
    /// The pictures that are on a sheet behind the text, counted from 0.
    places: HashMap<NodeId, usize>,
    /// What each style is based on.
    based_on: HashMap<String, String>,
    /// Is text with this style above the line (or below it)?
    raised: HashMap<String, bool>,
    /// Is text with this style in bold? Only the styles that say so.
    bold: HashMap<String, bool>,
    /// The styles whose text is crossed out.
    struck: HashSet<String>,
    lists: HashMap<String, Vec<Level>>,
    /// The lists so far, because one can go on after a paragraph.
    before: RefCell<Before>,
    notes: RefCell<Vec<String>>,
    comments: RefCell<Vec<String>>,
}

#[derive(Default)]
struct Before {
    by_id: HashMap<String, List>,
    by_style: HashMap<String, List>,
}

/// A piece of a paragraph.
struct Piece {
    text: String,
    /// `None` on the line, `Some(true)` above it.
    raised: Option<bool>,
}

/// Where a paragraph stands: in which level of a list, with which sign before it.
#[derive(Clone, Default)]
struct Place {
    level: usize,
    sign: Option<String>,
}

impl Writer {
    fn read_styles(&mut self, doc: &Document) {
        for node in doc.descendants().filter(|n| n.is_element()) {
            let Some(name) = value(node, "name") else {
                continue;
            };
            match node.tag_name().name() {
                "style" => {
                    if let Some(parent) = value(node, "parent-style-name") {
                        self.based_on.insert(name.into(), parent.into());
                    }
                    let about = child(node, "text-properties");
                    if let Some(weight) = about.and_then(|a| value(a, "font-weight")) {
                        let is_bold = weight == "bold"
                            || weight.parse::<u32>().is_ok_and(|weight| weight >= 600);
                        self.bold.insert(name.into(), is_bold);
                    }
                    let line = about.and_then(|a| value(a, "text-line-through-style"));
                    if line.is_some_and(|l| l != "none") {
                        self.struck.insert(name.into());
                    }
                    // "super 58%", "-8% 80%", and "0% 100%" for the line itself.
                    let at = about.and_then(|a| value(a, "text-position"));
                    let at = at.and_then(|a| a.split_whitespace().next());
                    let up = match at {
                        Some("super") => Some(true),
                        Some("sub") => Some(false),
                        Some(a) if a.starts_with('-') => Some(false),
                        Some(a) if a.trim_start_matches(['0', '.', '%']).is_empty() => None,
                        Some(_) => Some(true),
                        None => None,
                    };
                    if let Some(up) = up {
                        self.raised.insert(name.into(), up);
                    }
                }
                "list-style" => {
                    self.lists.insert(name.into(), levels(node));
                }
                _ => {}
            }
        }
    }

    /// LibreOffice makes a style for every change by hand, based on the one with a name. The names of
    /// its own styles are English in every language.
    fn heading(&self, node: Node) -> Option<usize> {
        let level = value(node, "outline-level").and_then(|l| l.parse::<usize>().ok());
        if let Some(level) = level.filter(|_| named(&node, "h")) {
            return Some(level.clamp(1, 6));
        }
        let mut name = value(node, "style-name")?;
        for _ in 0..5 {
            if name == "Title" {
                return Some(1);
            }
            if let Some(level) = name.strip_prefix("Heading_20_") {
                return level.parse::<usize>().ok().map(|l| l.clamp(1, 6));
            }
            name = self.based_on.get(name)?;
        }
        None
    }

    /// Is this a line of its own with all of it in bold? Many people make a heading that way.
    fn is_name_in_bold(&self, paragraph: Node, words: &str) -> bool {
        // In a cell, only what it begins with.
        let is_first = !paragraph.prev_siblings().skip(1).any(|n| n.is_element());
        let is_alone = |p: Node| {
            named(&p, "text") || named(&p, "section") || is_first && named(&p, "table-cell")
        };
        if !super::is_like_a_name(words) || !paragraph.parent().is_some_and(is_alone) {
            return false;
        }
        let said = paragraph.descendants().filter(|n| n.is_text());
        let mut said = said
            .filter(|t| t.text().is_some_and(|t| !t.trim().is_empty()))
            .peekable();
        // A formula on a line of its own has no text.
        said.peek().is_some() && said.all(|text| self.is_bold(text, paragraph))
    }

    fn is_bold(&self, text: Node, paragraph: Node) -> bool {
        let around = text.ancestors().filter(|n| n.is_element());
        let mut around = around.take_while(|n| Some(*n) != paragraph.parent());
        around.find_map(|n| self.weight(n)).unwrap_or(false)
    }

    /// The words of a paragraph, with the name it begins with in bold.
    fn with_name(&self, paragraph: Node, words: &str) -> Option<String> {
        let is_alone = |p: Node| named(&p, "text") || named(&p, "section");
        paragraph.parent().filter(|p| is_alone(*p))?;
        let said = paragraph.descendants().filter(|n| n.is_text());
        let bold = said.take_while(|t| {
            t.text().is_none_or(|t| t.trim().is_empty()) || self.is_bold(*t, paragraph)
        });
        let bold: String = bold.filter_map(|t| t.text()).collect();
        super::with_name_in_front(words, &bold)
    }

    /// Whether the style of this node says that text is bold or that it isn't.
    fn weight(&self, node: Node) -> Option<bool> {
        let mut name = value(node, "style-name")?;
        for _ in 0..5 {
            if let Some(bold) = self.bold.get(name) {
                return Some(*bold);
            }
            name = self.based_on.get(name)?;
        }
        None
    }

    fn slide(&self, slide: Node) -> String {
        let (mut titles, mut parts, mut notes) = (vec![], vec![], String::new());
        for shape in slide.children().filter(|n| n.is_element()) {
            match (shape.tag_name().name(), value(shape, "class")) {
                ("notes", _) => {
                    let said = shape
                        .children()
                        .filter(|n| value(*n, "class") == Some("notes"));
                    let said: Vec<String> = said.map(|n| self.text_of(n)).collect();
                    notes = said.join("\n").trim().to_string();
                }
                (_, Some("date-time" | "footer" | "header" | "page-number")) => {}
                (_, Some("title")) => {
                    let words = one_line(&self.text_of(shape));
                    if !words.is_empty() {
                        titles.push(format!("# {words}"));
                    }
                }
                _ => parts.push((pictures::frame_of(shape), self.text_of(shape))),
            }
        }
        titles.extend(order::read(parts));
        if !notes.is_empty() {
            titles.push(format!("Speaker notes:\n{notes}"));
        }
        self.finish(titles)
    }

    /// The text with the comments and footnotes that came up in it.
    fn finish(&self, mut parts: Vec<String>) -> String {
        let notes = self.notes.take();
        let lines = (1..).zip(&notes).filter(|(_, words)| !words.is_empty());
        let lines: String = lines.map(|(n, words)| format!("\n[{n}] {words}")).collect();
        if !lines.is_empty() {
            parts.push(format!("Footnotes:{lines}"));
        }
        parts.push(self.comments.take().join("\n"));
        parts.retain(|p| !p.is_empty());
        parts.join("\n\n")
    }

    fn text_of(&self, node: Node) -> String {
        let mut out = String::new();
        self.write(node, 0, &mut Place::default(), &mut out);
        squeezed(&out)
    }

    /// Everything that isn't inside a paragraph.
    fn write(&self, node: Node, depth: usize, place: &mut Place, out: &mut String) {
        if depth > DEEPEST {
            return;
        }
        match node.tag_name().name() {
            "p" | "h" => self.paragraph(node, depth, place, out),
            "list" => self.list(node, depth, None, out),
            "table" => self.table(node, depth, out),
            "frame" => {
                let mut sign = String::new();
                self.frame(node, depth, &mut sign, out);
                if !sign.is_empty() {
                    *out += &format!("\n{sign}\n");
                }
            }
            "annotation" => self.comment(node),
            // Lists of what is in the document, text that was deleted, and settings.
            "table-of-content" | "illustration-index" | "table-index" | "object-index"
            | "user-index" | "alphabetical-index" | "tracked-changes" | "forms" | "title"
            | "desc" | "notes" | "event-listeners" => {}
            _ => {
                for c in node.children().filter(|c| c.is_element()) {
                    self.write(c, depth + 1, place, out);
                }
            }
        }
    }

    fn comment(&self, node: Node) {
        let mut words = String::new();
        for c in node.children().filter(|c| c.is_element()) {
            // Who wrote it, and when, isn't in a paragraph.
            if matches!(c.tag_name().name(), "p" | "list") {
                self.write(c, 1, &mut Place::default(), &mut words);
            }
        }
        let words = one_line(&words);
        if !words.is_empty() {
            self.comments.borrow_mut().push(format!("{COMMENT}{words}"));
        }
    }

    /// A box with text, a picture, a formula or a table. What belongs in a line goes to `line`.
    fn frame(&self, node: Node, depth: usize, line: &mut String, out: &mut String) {
        let object = node.children().filter(|c| named(c, "object"));
        let said = object.filter_map(|o| self.objects.get(value(o, "href")?));
        if let Some(said) = said.last() {
            line.push_str(said);
            return;
        }
        let is_box = |c: &Node| named(c, "text-box") || named(c, "table");
        if let Some(inner) = node.children().find(is_box) {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            self.write(inner, depth + 1, &mut Place::default(), out);
        } else if node.children().any(|c| named(&c, "image")) {
            let about = child(node, "desc").or_else(|| child(node, "title"));
            line.push_str(&picture_of(
                about.and_then(|a| a.text()).unwrap_or(""),
                self.places.get(&node.id()),
            ));
        }
    }

    fn paragraph(&self, node: Node, depth: usize, place: &mut Place, out: &mut String) {
        let (mut pieces, mut boxes) = (vec![], String::new());
        self.pieces(node, depth + 1, None, &mut pieces, &mut boxes);
        let words = tabs::ready(node, &joined(&pieces));
        let words = words.trim_matches(' ');
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        let sign = place.sign.take();
        if words.trim().is_empty() {
            out.push('\n');
        } else if let Some(level) = self.heading(node) {
            let number = sign.filter(|s| s != "-");
            let number = number.map_or(String::new(), |n| format!("{n} "));
            let head = if is_in_cell(node) {
                cells::HEAD_SIGN
            } else {
                ""
            };
            let signs = "#".repeat(level);
            *out += &format!("\n{head}{signs} {number}{}\n", one_line(words));
        } else if sign.is_none() && self.is_name_in_bold(node, words) {
            let head = if is_in_cell(node) {
                cells::HEAD_SIGN
            } else {
                ""
            };
            *out += &format!("\n{head}**{words}**\n");
        } else if sign.is_none()
            && let Some(words) = self.with_name(node, words)
        {
            *out += &words;
            out.push('\n');
        } else {
            if let Some(sign) = sign {
                *out += &format!("{}{sign} ", "  ".repeat(place.level));
            }
            *out += words;
            out.push('\n');
        }
        *out += &boxes;
    }

    fn pieces(
        &self,
        node: Node,
        depth: usize,
        raised: Option<bool>,
        pieces: &mut Vec<Piece>,
        boxes: &mut String,
    ) {
        if depth > DEEPEST {
            return;
        }
        let mut add = |text: String, raised: Option<bool>| match pieces.last_mut() {
            Some(last) if last.raised == raised => go_on(&mut last.text, &text),
            _ => pieces.push(Piece { text, raised }),
        };
        for c in node.children() {
            if let Some(text) = c.text().filter(|_| c.is_text()) {
                // Lines in the file are no lines in the document.
                let mut words = String::with_capacity(text.len());
                for letter in text.chars() {
                    let space = matches!(letter, ' ' | '\t' | '\n' | '\r');
                    if !space {
                        words.push(letter);
                    } else if !words.ends_with(' ') {
                        words.push(' ');
                    }
                }
                add(words, raised);
                continue;
            }
            match c.tag_name().name() {
                "s" => {
                    let many = value(c, "c").and_then(|n| n.parse().ok()).unwrap_or(1);
                    add(" ".repeat(many.min(80)), raised);
                }
                "tab" => add(tabs::TAB.into(), raised),
                "line-break" => add("\n".into(), None),
                "note" => {
                    let body = child(c, "note-body").map(|b| {
                        let mut words = String::new();
                        self.write(b, depth + 1, &mut Place::default(), &mut words);
                        one_line(&words)
                    });
                    let mut notes = self.notes.borrow_mut();
                    notes.push(body.unwrap_or_default());
                    add(format!("[{}]", notes.len()), None);
                }
                "ruby" => {
                    // How a word is said, in small letters above it. It goes behind the word.
                    let said = |name| {
                        let part = child(c, name);
                        let texts = part.into_iter().flat_map(|p| p.descendants());
                        let texts = texts.filter(|t| t.is_text()).filter_map(|t| t.text());
                        one_line(&texts.collect::<String>())
                    };
                    let (word, above) = (said("ruby-base"), said("ruby-text"));
                    add(word, raised);
                    if !above.is_empty() {
                        add(format!(" ({above})"), raised);
                    }
                }
                "frame" => {
                    let mut line = String::new();
                    self.frame(c, depth + 1, &mut line, boxes);
                    add(line, None);
                }
                "annotation" => self.comment(c),
                "tracked-changes" | "title" | "desc" | "event-listeners" => {}
                // Drawn shapes with words in them.
                "custom-shape" | "rect" | "ellipse" | "circle" | "g" | "line" | "polygon"
                | "path" | "connector" | "text-box" | "caption" => {
                    self.write(c, depth + 1, &mut Place::default(), boxes);
                }
                _ => {
                    let own = value(c, "style-name").and_then(|s| self.raised.get(s));
                    let raised = own.copied().or(raised);
                    // `add` holds on to the pieces until here.
                    let mut inner = vec![];
                    self.pieces(c, depth + 1, raised, &mut inner, boxes);
                    let is_struck = value(c, "style-name").is_some_and(|s| self.struck.contains(s));
                    if let [only] = &mut inner[..]
                        && is_struck
                    {
                        only.text = crossed_out(&only.text);
                    }
                    for piece in inner {
                        add(piece.text, piece.raised);
                    }
                }
            }
        }
    }

    fn list(&self, node: Node, depth: usize, around: Option<(&mut List, usize)>, out: &mut String) {
        if depth > DEEPEST {
            return;
        }
        let style = value(node, "style-name");
        let mut own;
        let (list, level) = match around {
            Some((list, level)) => {
                if let Some(style) = style {
                    list.style = style.into();
                }
                (list, level)
            }
            None => {
                own = List {
                    style: style.unwrap_or_default().into(),
                    counts: vec![],
                };
                let before = self.before.borrow();
                let goes_on = value(node, "continue-numbering") == Some("true");
                let of = value(node, "continue-list").and_then(|id| before.by_id.get(id));
                let of = of.or_else(|| before.by_style.get(&own.style).filter(|_| goes_on));
                // Another kind of list has its own numbers.
                if let Some(of) = of.filter(|of| of.style == own.style) {
                    own.counts = of.counts.clone();
                }
                (&mut own, 0)
            }
        };
        let level = level.min(LEVELS - 1);
        for item in node.children().filter(|n| n.is_element()) {
            let mut place = Place { level, sign: None };
            let first = item.first_element_child();
            let is_point = named(&item, "list-item")
                && first.is_some_and(|f| !named(&f, "list") && !is_empty(item));
            if is_point {
                let start = value(item, "start-value").and_then(|s| s.parse().ok());
                place.sign = Some(self.count(list, level, start));
            }
            for c in item.children().filter(|c| c.is_element()) {
                if named(&c, "list") {
                    let style = list.style.clone();
                    self.list(c, depth + 2, Some((&mut *list, level + 1)), out);
                    list.style = style;
                } else {
                    self.write(c, depth + 2, &mut place, out);
                }
            }
        }
        if level == 0 {
            let mut before = self.before.borrow_mut();
            before.by_style.insert(list.style.clone(), list.clone());
            if let Some(id) = value(node, "id") {
                before.by_id.insert(id.into(), list.clone());
            }
        }
    }

    /// The sign of the next point.
    fn count(&self, list: &mut List, level: usize, start: Option<usize>) -> String {
        let levels = self.lists.get(&list.style);
        let of = |level: usize| levels.and_then(|l| l.get(level)).cloned();
        list.counts.truncate(level + 1);
        while list.counts.len() <= level {
            let start = of(list.counts.len()).map_or(1, |l| l.start);
            list.counts.push(start.saturating_sub(1));
        }
        let next = start.unwrap_or(list.counts[level].saturating_add(1));
        list.counts[level] = next.min(1_000_000);
        let Some(own) = of(level).filter(|l| l.format.is_some()) else {
            return "-".into();
        };
        let from = (level + 1).saturating_sub(own.shown.max(1));
        let numbers = (from..=level).filter_map(|l| {
            let format = of(l)?.format?;
            Some(written(list.counts[l].max(1), format))
        });
        let numbers = numbers.collect::<Vec<_>>().join(".");
        format!("{}{numbers}{}", own.before, own.after)
    }

    fn table(&self, node: Node, depth: usize, out: &mut String) {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        let mut rows: Vec<Vec<String>> = vec![];
        // The same with the lines of each cell.
        let mut lines: Vec<Vec<String>> = vec![];
        // A cell over several rows: how many are left, and what it says.
        let mut above: Vec<(usize, String)> = vec![];
        for row in rows_of(node, 0) {
            let mut cells: Vec<String> = vec![];
            let mut in_lines: Vec<String> = vec![];
            let mut blank = true;
            for cell in row.children().filter(|c| c.is_element()) {
                let is_covered = named(&cell, "covered-table-cell");
                if !is_covered && !named(&cell, "table-cell") {
                    continue;
                }
                let number = |name| value(cell, name).and_then(|n| n.parse::<usize>().ok());
                let mut words = String::new();
                self.write_cell(cell, depth + 1, &mut words);
                in_lines.push(words.clone());
                let words = in_cell(&words).replace('|', "\\|");
                blank &= words.is_empty();
                for _ in 0..number("number-columns-repeated").unwrap_or(1) {
                    if cells.len() >= WIDEST {
                        break;
                    }
                    let at = cells.len();
                    above.resize(above.len().max(at + 1), (0, String::new()));
                    let (left, name) = &mut above[at];
                    if is_covered {
                        // The table shows the name of a group once, but every row needs it.
                        let again = *left > 0 && is_name(name);
                        *left = left.saturating_sub(1);
                        cells.push(if again { name.clone() } else { String::new() });
                    } else {
                        let rows = number("number-rows-spanned").unwrap_or(1);
                        (*left, *name) = (rows.max(1) - 1, words.clone());
                        cells.push(words.clone());
                    }
                }
            }
            if !blank {
                rows.push(cells);
                lines.push(in_lines);
            }
        }
        let is_inner = node.ancestors().skip(1).any(is_cell);
        let apart = || cells::apart(&lines).or_else(|| cells::parts(&lines));
        if let Some(apart) = Some(()).filter(|()| !is_inner).and_then(|()| apart()) {
            *out += &apart;
            return;
        }
        drawn_table(rows, out);
    }

    fn write_cell(&self, cell: Node, depth: usize, out: &mut String) {
        for c in cell.children().filter(|c| c.is_element()) {
            self.write(c, depth, &mut Place::default(), out);
        }
    }
}

fn is_in_cell(paragraph: Node) -> bool {
    paragraph.parent().is_some_and(is_cell)
}

fn is_cell(node: Node) -> bool {
    named(&node, "table-cell")
}

/// The rows of a table, also those of its head and in groups, but not of a table in a cell.
fn rows_of<'a, 'i>(node: Node<'a, 'i>, depth: usize) -> Vec<Node<'a, 'i>> {
    if depth > DEEPEST {
        return vec![];
    }
    let mut out = vec![];
    for c in node.children() {
        match c.tag_name().name() {
            "table-row" => out.push(c),
            "table-header-rows" | "table-rows" | "table-row-group" => {
                out.extend(rows_of(c, depth + 1));
            }
            _ => {}
        }
    }
    out
}

/// A point with nothing in it has no number to show.
fn is_empty(item: Node) -> bool {
    let says = |n: Node| {
        n.is_text() && n.text().is_some_and(|t| !t.trim().is_empty())
            || matches!(n.tag_name().name(), "image" | "object")
    };
    !item.descendants().any(says)
}

fn levels(style: Node) -> Vec<Level> {
    let mut out = vec![Level::default(); LEVELS];
    for node in style.children().filter(|n| n.is_element()) {
        let number = |name| value(node, name).and_then(|n| n.parse::<usize>().ok());
        let Some(level) = number("level").filter(|l| (1..=LEVELS).contains(l)) else {
            continue;
        };
        let text = |name| value(node, name).unwrap_or_default().trim().to_string();
        let is_number = named(&node, "list-level-style-number");
        out[level - 1] = Level {
            format: match value(node, "num-format").filter(|_| is_number) {
                Some("a") => Some("lowerLetter"),
                Some("A") => Some("upperLetter"),
                Some("i") => Some("lowerRoman"),
                Some("I") => Some("upperRoman"),
                Some("") | None => None,
                Some(_) => Some("decimal"),
            },
            before: text("num-prefix"),
            after: text("num-suffix"),
            start: number("start-value").unwrap_or(1),
            shown: number("display-levels").unwrap_or(1),
        };
    }
    out
}

/// The pieces of a paragraph as one text, with "^" and "_" where it would be read wrong without.
fn joined(pieces: &[Piece]) -> String {
    let mut out = String::new();
    for (i, piece) in pieces.iter().enumerate() {
        let text = piece.text.as_str();
        match piece.raised {
            None => out += text,
            Some(up) => {
                let next = pieces.get(i + 1).map_or("", |p| p.text.as_str());
                out += &signs::raised(&out, text, next, up);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use anyhow::Result;

    use crate::office::{pages, tests::write};

    const NAMES: &str = r#"xmlns:office="office" xmlns:text="text" xmlns:style="style" xmlns:table="table" xmlns:draw="draw" xmlns:presentation="presentation" xmlns:xlink="xlink" xmlns:svg="svg" xmlns:dc="dc" xmlns:fo="fo""#;

    fn read(name: &str, styles: &str, body: &str, more: &[(&str, String)]) -> Result<Vec<String>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(name);
        let xml = format!(
            "<office:document-content {NAMES}><office:automatic-styles>{styles}</office:automatic-styles>\
             <office:body>{body}</office:body></office:document-content>"
        );
        let mut parts = vec![("content.xml", xml)];
        parts.extend(more.iter().cloned());
        write(&path, &parts)?;
        Ok(pages(&path)?.texts)
    }

    const STYLES: &str = r#"
        <style:style style:name="P1" style:parent-style-name="Title"/>
        <style:style style:name="P2" style:parent-style-name="Heading_20_2"/>
        <style:style style:name="Up"><style:text-properties style:text-position="super 58%"/></style:style>
        <style:style style:name="Down"><style:text-properties style:text-position="-8% 80%"/></style:style>
        <text:list-style style:name="L1">
          <text:list-level-style-number text:level="1" style:num-suffix="." style:num-format="1"/>
          <text:list-level-style-number text:level="2" style:num-suffix=")" style:num-format="a" text:display-levels="2"/>
        </text:list-style>
        <text:list-style style:name="L2"><text:list-level-style-bullet text:level="1"/></text:list-style>"#;

    #[test]
    fn a_document_keeps_its_headings_lists_and_tables() -> Result<()> {
        let body = r##"<office:text>
          <text:tracked-changes><text:p>deleted</text:p></text:tracked-changes>
          <text:table-of-content><text:index-body><text:p>Cells 1</text:p></text:index-body></text:table-of-content>
          <text:p text:style-name="P1">Cells</text:p>
          <text:h text:outline-level="1">Cell <text:span>division</text:span></text:h>
          <text:p text:style-name="P2">Mitosis</text:p>
          <text:p/><text:p/><text:p/>
          <text:p>One
             cell<text:s text:c="2"/>becomes<text:line-break/>two.<text:note><text:note-citation>7</text:note-citation><text:note-body><text:p>See page 9</text:p></text:note-body></text:note>
             10<text:span text:style-name="Up">23</text:span> H<text:span text:style-name="Down">2</text:span>O
             log<text:span text:style-name="Down">2</text:span>8<office:annotation><dc:creator>Teacher</dc:creator><text:p>Why</text:p><text:p>two?</text:p></office:annotation></text:p>
          <text:list xml:id="one" text:style-name="L1">
            <text:list-item><text:p>Prophase</text:p><text:list><text:list-item><text:p>DNA folds</text:p></text:list-item><text:list-item><text:p>Spindle</text:p></text:list-item></text:list></text:list-item>
            <text:list-item><text:p/></text:list-item>
          </text:list>
          <text:list text:style-name="L2"><text:list-item><text:p>a dot</text:p><text:p>and more</text:p></text:list-item></text:list>
          <text:list text:continue-list="one" text:style-name="L1"><text:list-item><text:p>Metaphase</text:p></text:list-item></text:list>
          <text:list text:style-name="L1"><text:list-item text:start-value="5"><text:p>Five</text:p></text:list-item></text:list>
          <table:table><table:table-header-rows><table:table-row>
              <table:table-cell table:number-rows-spanned="2"><text:p>Group</text:p></table:table-cell>
              <table:table-cell table:number-columns-spanned="2"><text:p>a|b</text:p></table:table-cell><table:covered-table-cell/></table:table-row></table:table-header-rows>
            <table:table-row><table:covered-table-cell/><table:table-cell><text:p>x</text:p><text:p>y</text:p></table:table-cell><table:table-cell/></table:table-row>
            <table:table-row><table:table-cell table:number-columns-repeated="900000"/></table:table-row></table:table>
          <text:p>Look:<draw:frame><draw:text-box><text:p>In a box</text:p></draw:text-box></draw:frame>
            <draw:frame><draw:image xlink:href="Pictures/1.png"/><svg:desc>A leaf</svg:desc></draw:frame></text:p>
        </office:text>"##;
        let text = "# Cells\n\n# Cell division\n\n## Mitosis\n\nOne cell  becomes\ntwo.[1] 10^23 H2O log_2 8\n\
            1. Prophase\n  1.a) DNA folds\n  1.b) Spindle\n\n- a dot\nand more\n2. Metaphase\n5. Five\n\n\
            | Group | a\\|b |  |\n| --- | --- | --- |\n| Group | x y |  |\n\n\
            Look: [Picture: A leaf]\nIn a box\n\nFootnotes:\n[1] See page 9\n\nComment: Why two?";
        assert_eq!(read("Notes.odt", STYLES, body, &[])?, [text]);
        Ok(())
    }

    #[test]
    fn a_line_in_bold_stays_in_bold() -> Result<()> {
        let styles = r#"
          <style:style style:name="B"><style:text-properties fo:font-weight="bold"/></style:style>
          <style:style style:name="B2" style:parent-style-name="B"/>
          <style:style style:name="N"><style:text-properties fo:font-weight="normal"/></style:style>
          <text:list-style style:name="L"><text:list-level-style-bullet text:level="1"/></text:list-style>"#;
        let body = r#"<office:text>
          <text:p text:style-name="B">Causes</text:p><text:p>Bread was dear.</text:p>
          <text:p><text:span text:style-name="B2">The </text:span><text:span text:style-name="B">Terror</text:span></text:p>
          <text:p text:style-name="B">Robespierre <text:span text:style-name="N">did</text:span></text:p>
          <text:p text:style-name="B">All of this matters.</text:p>
          <text:p><text:span text:style-name="B">Terror.</text:span> A year of fear.</text:p>
          <text:p text:style-name="B"><draw:frame><draw:image/></draw:frame></text:p>
          <text:list text:style-name="L"><text:list-item><text:p text:style-name="B">A point</text:p></text:list-item></text:list>
          <table:table><table:table-row><table:table-cell><text:p text:style-name="B">Year</text:p></table:table-cell></table:table-row></table:table>
        </office:text>"#;
        let read = read("Notes.odt", styles, body, &[])?.remove(0);
        let start = "**Causes**\nBread was dear.\n\n**The Terror**\nRobespierre did\nAll of this matters.\n**Terror.** A year of fear.\n";
        assert!(read.starts_with(start), "{read}");
        assert!(
            read.contains("- A point") && read.contains("| Year |"),
            "{read}"
        );
        assert_eq!(read.matches("**").count(), 6, "{read}");
        Ok(())
    }

    #[test]
    fn crossed_out_words_and_lists_in_cells_say_so() -> Result<()> {
        let styles = r#"
          <style:style style:name="X"><style:text-properties style:text-line-through-style="solid"/></style:style>
          <style:style style:name="Y"><style:text-properties style:text-line-through-style="none"/></style:style>
          <text:list-style style:name="L"><text:list-level-style-bullet text:level="1"/></text:list-style>"#;
        let point =
            |words: &str| format!("<text:list-item><text:p>{words}</text:p></text:list-item>");
        let body = format!(
            r#"<office:text>
          <text:p><text:span text:style-name="X">Plants eat </text:span><text:span text:style-name="X">soil.</text:span> <text:span text:style-name="Y">They eat light.</text:span></text:p>
          <table:table><table:table-row><table:table-cell><text:list text:style-name="L">{}{}</text:list></table:table-cell></table:table-row></table:table>
        </office:text>"#,
            point("Root"),
            point("Leaf")
        );
        let read = read("Notes.odt", styles, &body, &[])?.remove(0);
        assert!(
            read.starts_with("~~Plants eat soil.~~ They eat light.\n"),
            "{read}"
        );
        assert!(read.contains("| - Root<br>- Leaf |"), "{read}");
        Ok(())
    }

    #[test]
    fn slides_come_with_what_the_teacher_said() -> Result<()> {
        let body = r#"<office:presentation>
          <draw:page><draw:frame presentation:class="page-number"><draw:text-box><text:p>1</text:p></draw:text-box></draw:frame>
            <draw:frame presentation:class="outline"><draw:text-box><text:p>Light</text:p></draw:text-box></draw:frame>
            <draw:frame presentation:class="title"><draw:text-box><text:p>Photo</text:p><text:p>synthesis</text:p></draw:text-box></draw:frame>
            <draw:g><draw:custom-shape><text:p>Sugar</text:p></draw:custom-shape></draw:g>
            <draw:frame><table:table><table:table-row><table:table-cell><text:p>ATP</text:p></table:table-cell></table:table-row></table:table><draw:image/></draw:frame>
            <presentation:notes><draw:page-thumbnail/><draw:frame presentation:class="notes"><draw:text-box><text:p>On every exam</text:p></draw:text-box></draw:frame></presentation:notes></draw:page>
          <draw:page/></office:presentation>"#;
        let first = "# Photo synthesis\n\nLight\n\nSugar\n\n| ATP |\n| --- |\n\nSpeaker notes:\nOn every exam";
        assert_eq!(read("Lecture.ODP", "", body, &[])?, [first, ""]);
        Ok(())
    }

    #[test]
    fn boxes_of_a_slide_come_from_top_to_bottom() -> Result<()> {
        let text = |y: u8, words: &str| {
            let place = format!(r#"svg:x="2cm" svg:y="{y}cm" svg:width="9cm" svg:height="2cm""#);
            format!(
                "<draw:frame {place}><draw:text-box><text:p>{words}</text:p></draw:text-box></draw:frame>"
            )
        };
        let (last, first, group) = (text(9, "last"), text(3, "first"), text(6, "second"));
        let body = format!(
            "<office:presentation><draw:page>{last}{first}<draw:g>{group}</draw:g></draw:page></office:presentation>"
        );
        assert_eq!(
            read("Lecture.odp", "", &body, &[])?,
            ["first\n\nsecond\n\nlast"]
        );
        Ok(())
    }

    #[test]
    fn formulas_keep_their_meaning() -> Result<()> {
        let rows = [
            (
                "<mi>x</mi><mo>=</mo><mfrac><mrow><mo>−</mo><mi>b</mi></mrow><mn>2</mn></mfrac>",
                "x=(−b)/2",
            ),
            (
                "<munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><msub><mi>x</mi><mi>i</mi></msub>",
                "∑_(i=1)^n x_i",
            ),
            (
                "<mi>sin</mi><mi>x</mi><mo>+</mo><mn>2</mn><mo>\u{2062}</mo><mi>a</mi>",
                "sin x+2a",
            ),
            ("<mi>x</mi><mo>ln</mo><mo>\u{2061}</mo><mi>x</mi>", "x ln x"),
            (
                "<mroot><mn>8</mn><mn>3</mn></mroot><mo>=</mo><msqrt><mn>4</mn></msqrt>",
                "root 3 of (8)=√(4)",
            ),
            ("<mover><mi>v</mi><mo>→</mo></mover>", "v\u{20d7}"),
            (
                "<msup><mrow><mo>(</mo><mi>a</mi><mo>+</mo><mi>b</mi><mo>)</mo></mrow><mrow><mi>n</mi><mo>−</mo><mn>1</mn></mrow></msup>",
                "(a+b)^(n−1)",
            ),
        ];
        for (formula, text) in rows {
            let math = format!(
                "<math><semantics><mrow>{formula}</mrow><annotation>%x over 2</annotation></semantics></math>"
            );
            let body = r#"<office:text><text:p>So <draw:frame><draw:object xlink:href="./Object 1"/><draw:image/></draw:frame>.</text:p></office:text>"#;
            let pages = read("a.odt", "", body, &[("Object 1/content.xml", math)])?;
            assert_eq!(pages, [format!("So {text}.")]);
        }
        Ok(())
    }

    #[test]
    fn strange_files_do_not_stop_eru() -> Result<()> {
        let deep = format!(
            "<office:text>{}<text:p>far down</text:p>{}</office:text>",
            "<text:section>".repeat(900),
            "</text:section>".repeat(900)
        );
        assert_eq!(read("deep.odt", "", &deep, &[])?, [""]);
        let lists = format!(
            "<office:text>{}<text:p>far down</text:p>{}</office:text>",
            "<text:list><text:list-item>".repeat(60),
            "</text:list-item></text:list>".repeat(60)
        );
        assert!(read("lists.odt", "", &lists, &[])?[0].ends_with("- far down"));
        assert!(read("half.odt", "", "<office:text>", &[]).is_err());
        Ok(())
    }
}
