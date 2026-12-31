//! The pictures in LibreOffice's documents and slides, drawn on sheets for the handwriting reader
//! like those of Word and PowerPoint (`office/pictures.rs`).

use std::collections::{HashMap, HashSet};

use roxmltree::{Document, Node, NodeId};

use super::super::pictures::{
    DESIGN, Frame, LEAST_PART, MOST, alone, drawn, is_label, is_worth_a_sheet, label,
};
use super::{DEEPEST, Parts, Sheet, Writer, child, named, one_line, value};

/// A length such as "2.5cm" in points.
fn points(length: &str) -> Option<f32> {
    let unit = length.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = length.split_at(unit);
    let one = match unit {
        "cm" => 72.0 / 2.54,
        "mm" => 72.0 / 25.4,
        "in" => 72.0,
        "pt" => 1.0,
        "pc" => 12.0,
        "px" => 0.75,
        _ => return None,
    };
    let length = number.parse::<f32>().ok()? * one;
    length.is_finite().then_some(length)
}

fn long(node: Node, name: &str) -> Option<f32> {
    points(value(node, name)?)
}

/// Where a box is on its slide.
fn frame(node: Node) -> Option<Frame> {
    let (width, height) = (long(node, "width")?, long(node, "height")?);
    let (x, y) = (long(node, "x"), long(node, "y"));
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let mut frame = Frame {
        x: x.unwrap_or(0.0),
        y: y.unwrap_or(0.0),
        width,
        height,
        turn: 0.0,
    };
    let Some(moves) = value(node, "transform") else {
        return Some(frame);
    };
    // "rotate (0.52) translate (3cm 2cm)": turned to the left around its corner, then moved.
    let inside = |name: &str| {
        let (_, after) = moves.split_once(name)?;
        let (inside, _) = after.trim_start().strip_prefix('(')?.split_once(')')?;
        Some(inside.trim())
    };
    let left = inside("rotate").and_then(|a| a.parse::<f32>().ok());
    let left = left.filter(|a| a.is_finite()).unwrap_or(0.0);
    let to = inside("translate").map(|t| {
        let mut both = t.split_whitespace().filter_map(points);
        (both.next().unwrap_or(0.0), both.next().unwrap_or(0.0))
    });
    let to = to.unwrap_or((frame.x, frame.y));
    let (across, down) = (width / 2.0, height / 2.0);
    let middle = (
        to.0 + across * left.cos() + down * left.sin(),
        to.1 - across * left.sin() + down * left.cos(),
    );
    (frame.x, frame.y) = (middle.0 - across, middle.1 - down);
    frame.turn = -left.to_degrees();
    Some(frame)
}

/// The file of the picture in a box. A drawing can be there as a picture too.
fn target<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    let shows_more = |c: Node| named(&c, "object") || named(&c, "table") || named(&c, "plugin");
    if !named(&node, "frame") || node.children().any(shows_more) {
        return None;
    }
    let images = node.children().filter(|c| named(c, "image"));
    let mut names = images.filter_map(|i| value(i, "href"));
    names.find(|n| {
        let ending = n.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        ["png", "jpg", "jpeg"].contains(&ending.as_str())
    })
}

fn name(link: &str) -> &str {
    link.trim_start_matches("./")
}

/// On how many slides each picture is.
pub fn count(slides: &[Node]) -> HashMap<String, usize> {
    let mut used = HashMap::new();
    for slide in slides {
        let names: HashSet<&str> = slide.descendants().filter_map(target).collect();
        for name in names {
            *used.entry(name.to_string()).or_default() += 1;
        }
    }
    used
}

/// How big a slide is. That is in the styles, two steps away.
pub fn size_of(slide: Node, styles: &Document) -> (f32, f32) {
    let find = |kind: &str, name: Option<&str>| {
        let name = name?;
        let mut all = styles.descendants().filter(|n| named(n, kind));
        all.find(|n| value(*n, "name") == Some(name))
    };
    let master = find("master-page", value(slide, "master-page-name"));
    let layout = find(
        "page-layout",
        master.and_then(|m| value(m, "page-layout-name")),
    );
    layout
        .and_then(|l| child(l, "page-layout-properties"))
        .and_then(|p| Some((long(p, "page-width")?, long(p, "page-height")?)))
        .filter(|(w, h)| (100.0..10_000.0).contains(w) && (100.0..10_000.0).contains(h))
        .unwrap_or((960.0, 540.0))
}

/// The pictures on a slide of this size.
pub fn on_slide(
    file: &mut Parts,
    slide: Node,
    size: (f32, f32),
    used: &HashMap<String, usize>,
) -> Option<Sheet> {
    let mut boxes = vec![];
    find_boxes(slide, 0, &mut boxes);
    let (mut marks, mut frames) = (vec![], vec![]);
    for (node, f) in &boxes {
        let Some(link) = target(*node) else {
            continue;
        };
        let part = f.width * f.height / (size.0 * size.1);
        if part >= LEAST_PART
            && used.get(link).is_none_or(|n| *n <= DESIGN)
            && let Some(mark) = drawn(file, name(link), *f, [0.0; 4])
        {
            marks.push(mark);
            frames.push(*f);
        }
    }
    if marks.is_empty() {
        return None;
    }
    // Words that were put on a picture belong to it.
    for (node, f) in boxes {
        let middle = (f.x + f.width / 2.0, f.y + f.height / 2.0);
        let on_it = frames.iter().any(|p| p.holds(middle.0, middle.1));
        if !on_it || target(node).is_some() {
            continue;
        }
        let text = one_line(&Writer::default().text_of(node));
        if is_label(&text) {
            marks.push(label(f, 18.0, text));
        }
    }
    Some(Sheet {
        width: size.0,
        height: size.1,
        marks,
    })
}

/// Everything with a place on the slide, also in groups, but not what is on the page with notes.
fn find_boxes<'a, 'i>(node: Node<'a, 'i>, depth: usize, out: &mut Vec<(Node<'a, 'i>, Frame)>) {
    if depth > DEEPEST {
        return;
    }
    for n in node.children().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "notes" => {}
            "g" => find_boxes(n, depth + 1, out),
            _ => out.extend(frame(n).map(|f| (n, f))),
        }
    }
}

/// Where something on a slide is, with everything in it.
pub fn frame_of(node: Node) -> Option<Frame> {
    if !named(&node, "g") {
        return frame(node);
    }
    let mut boxes = vec![];
    find_boxes(node, 0, &mut boxes);
    let mut frames = boxes.into_iter().map(|(_, f)| f);
    let first = frames.next()?;
    Some(frames.fold(first, |a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Frame {
            x,
            y,
            width: (a.x + a.width).max(b.x + b.width) - x,
            height: (a.y + a.height).max(b.y + b.height) - y,
            turn: 0.0,
        }
    }))
}

/// The pictures of a document, each on a sheet of its own, and on which sheet (from 0) each is.
pub fn in_document(file: &mut Parts, body: Node) -> (Vec<Sheet>, HashMap<NodeId, usize>) {
    let mut sheets = vec![];
    let mut places = HashMap::new();
    let mut known: HashMap<&str, usize> = HashMap::new();
    for node in body.descendants() {
        // What was deleted is still in the file.
        let is_deleted = || node.ancestors().any(|a| named(&a, "tracked-changes"));
        let Some(link) = target(node).filter(|_| !is_deleted()) else {
            continue;
        };
        if let Some(sheet) = known.get(link) {
            places.insert(node.id(), *sheet);
            continue;
        }
        let Some(f) = frame(node).filter(|f| is_worth_a_sheet(f.width, f.height)) else {
            continue;
        };
        if sheets.len() < MOST
            && let Some(sheet) = alone(file, name(link), (f.width, f.height), f.turn, [0.0; 4])
        {
            known.insert(link, sheets.len());
            places.insert(node.id(), sheets.len());
            sheets.push(sheet);
        }
    }
    (sheets, places)
}

#[cfg(test)]
mod tests {
    use anyhow::Result;

    use super::*;
    use crate::office::pictures::tests::png;
    use crate::office::{Pages, pages, tests::write};

    fn read(name: &str, body: &str, styles: &str) -> Result<Pages> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(name);
        let around = |inner: &str| {
            format!(
                r#"<office:document xmlns:office="office" xmlns:text="text" xmlns:style="style" xmlns:draw="draw" xmlns:presentation="presentation" xmlns:xlink="xlink" xmlns:svg="svg" xmlns:fo="fo">{inner}</office:document>"#
            )
        };
        let content = around(&format!("<office:body>{body}</office:body>"));
        write(
            &path,
            &[
                ("content.xml", content.into_bytes()),
                ("styles.xml", around(styles).into_bytes()),
                ("Pictures/big.png", png(400, 300)),
                ("Pictures/small.png", png(20, 20)),
                ("Pictures/logo.png", png(400, 300)),
            ],
        )?;
        pages(&path)
    }

    fn image(name: &str, place: &str) -> String {
        format!(
            r#"<draw:frame {place}><draw:image xlink:href="Pictures/{name}.png"/></draw:frame>"#
        )
    }

    #[test]
    fn pictures_of_a_document_get_their_own_pages() -> Result<()> {
        let big = r#"svg:width="10cm" svg:height="8cm""#;
        let body = [
            "<office:text><text:p>Look: ".into(),
            image("big", big),
            image("big", big),
            image("small", big),
            image("logo", r#"svg:width="1cm" svg:height="8mm""#),
            "</text:p></office:text>".into(),
        ];
        let found = read("Lab.odt", &body.concat(), "")?;
        let text = "Look: [Picture, see page 2][Picture, see page 2][Picture][Picture]";
        assert_eq!(found.texts, [text, ""]);
        assert_eq!(found.drawn.unwrap().1, [1]);
        Ok(())
    }

    #[test]
    fn pictures_on_a_slide_are_read_with_the_words_on_them() -> Result<()> {
        let logo = image(
            "logo",
            r#"svg:x="0cm" svg:y="0cm" svg:width="9cm" svg:height="9cm""#,
        );
        let big = image(
            "big",
            r#"svg:x="5cm" svg:y="2cm" svg:width="10cm" svg:height="8cm""#,
        );
        let page = |inner: &str| {
            format!(
                r#"<draw:page draw:master-page-name="M"><text:p>Cell</text:p>{inner}{logo}</draw:page>"#
            )
        };
        let word = r#"<draw:custom-shape svg:x="6cm" svg:y="3cm" svg:width="2cm" svg:height="1cm"><text:p>Wall</text:p></draw:custom-shape>"#;
        let slides = [
            page(&format!("<draw:g>{big}{word}</draw:g>")),
            page(""),
            page(""),
        ];
        let body = format!(
            "<office:presentation>{}</office:presentation>",
            slides.concat()
        );
        let styles = r#"<style:page-layout style:name="L"><style:page-layout-properties fo:page-width="28cm" fo:page-height="21cm"/></style:page-layout><style:master-page style:name="M" style:page-layout-name="L"/>"#;
        let found = read("Cells.odp", &body, styles)?;
        let first =
            "Cell\n\n[Picture]\nWall\n\n[Picture]\n\nIn the pictures:\n(eru hasn't read this yet)";
        assert_eq!(
            found.texts,
            [first, "Cell\n\n[Picture]", "Cell\n\n[Picture]"]
        );
        // The logo is on every slide, so it isn't read.
        assert_eq!(found.drawn.unwrap().1, [0]);
        Ok(())
    }

    #[test]
    fn a_turned_picture_stays_where_it_is() {
        let xml = r#"<a xmlns:d="d" d:width="4in" d:height="2in" d:transform="rotate (1.5707963) translate (1in 5in)"/>"#;
        let doc = Document::parse(xml).unwrap();
        let f = frame(doc.root_element()).unwrap();
        // Its corner is at the bottom left now, and it goes 4 inches up and 2 to the right.
        let middle = (f.x + f.width / 2.0, f.y + f.height / 2.0);
        assert!((middle.0 - 144.0).abs() < 0.1 && (middle.1 - 216.0).abs() < 0.1);
        assert!((f.turn + 90.0).abs() < 0.1);
        for odd in ["cm", "-", "1e99cm", "5 cm", "5em", ""] {
            assert_eq!(points(odd), None, "{odd}");
        }
        assert_eq!(points("2.54cm"), Some(72.0));
    }
}
