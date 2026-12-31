//! The pictures and pen strokes in slides and documents, drawn as pages that the handwriting
//! reader can read. A slide's pictures stay where they are on the slide. Those of a document come
//! behind its text, a page each.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use roxmltree::{Document, Node};

use super::{Link, Parts, Writer, child, inside, named, one_line, value};
use crate::detect::sheet::{Mark, Picture, Sheet, Stroke};

/// Office measures in 1/12700 of a point.
const POINT: f32 = 12_700.0;
/// Ink is measured in hundredths of a millimetre.
const INK: f32 = 72.0 / 2540.0;
/// Pictures with fewer dots than this have no writing that can be read.
const FEWEST_DOTS: u32 = 40_000;
/// The least part of a slide a picture fills. Logos and signs are smaller.
pub const LEAST_PART: f32 = 0.08;
/// In a document, pictures smaller than this are decoration: about 5 by 3 cm.
const LEAST_POINTS: f32 = 140.0 * 85.0;
/// A picture on more slides than this belongs to the design.
pub const DESIGN: usize = 2;
/// More pictures than this in a document aren't pages of notes.
pub const MOST: usize = 100;
const MARGIN: f32 = 24.0;
/// A longer text is part of the slide, not a word next to an arrow.
const LONGEST_LABEL: usize = 60;

/// Moves and sizes what is in a group.
#[derive(Clone, Copy)]
struct Place {
    x: f32,
    y: f32,
    scale: (f32, f32),
}

const WHOLE: Place = Place {
    x: 0.0,
    y: 0.0,
    scale: (1.0 / POINT, 1.0 / POINT),
};

#[derive(Clone, Copy)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub turn: f32,
}

impl Frame {
    pub fn holds(&self, x: f32, y: f32) -> bool {
        (self.x..=self.x + self.width).contains(&x) && (self.y..=self.y + self.height).contains(&y)
    }
}

fn pair(node: Node, names: (&str, &str)) -> Option<(f32, f32)> {
    let number = |name| value(node, name)?.parse::<f32>().ok();
    Some((number(names.0)?, number(names.1)?))
}

impl Place {
    /// Where a shape is, from its `xfrm`.
    fn frame(&self, xfrm: Node) -> Option<Frame> {
        let (x, y) = pair(child(xfrm, "off")?, ("x", "y"))?;
        let (width, height) = pair(child(xfrm, "ext")?, ("cx", "cy"))?;
        let turn = value(xfrm, "rot").and_then(|r| r.parse::<f32>().ok());
        Some(Frame {
            x: self.x + x * self.scale.0,
            y: self.y + y * self.scale.1,
            width: width * self.scale.0,
            height: height * self.scale.1,
            turn: turn.unwrap_or(0.0) / 60_000.0,
        })
    }

    /// The same for what is inside a group.
    fn group(&self, node: Node) -> Option<Place> {
        let xfrm = child(child(node, "grpSpPr")?, "xfrm")?;
        let frame = self.frame(xfrm)?;
        let from = pair(child(xfrm, "chOff")?, ("x", "y"))?;
        let size = pair(child(xfrm, "chExt")?, ("cx", "cy"))?;
        if size.0 <= 0.0 || size.1 <= 0.0 {
            return None;
        }
        let scale = (frame.width / size.0, frame.height / size.1);
        Some(Place {
            x: frame.x - from.0 * scale.0,
            y: frame.y - from.1 * scale.1,
            scale,
        })
    }
}

/// Where something on a slide is, when it says so itself.
pub fn frame_of(node: Node, depth: usize) -> Option<Frame> {
    let xfrm = match node.tag_name().name() {
        "AlternateContent" if depth < super::DEEPEST => {
            let first = child(node, "Choice").or_else(|| child(node, "Fallback"))?;
            let mut inside = first.children().filter(|n| n.is_element());
            return inside.find_map(|n| frame_of(n, depth + 1));
        }
        "grpSp" => child(child(node, "grpSpPr")?, "xfrm"),
        "graphicFrame" => child(node, "xfrm"),
        _ => child(child(node, "spPr")?, "xfrm"),
    };
    WHOLE.frame(xfrm?)
}

/// What is worth looking at on one slide.
#[derive(Default)]
struct Found<'a, 'i> {
    pictures: Vec<(Node<'a, 'i>, Frame)>,
    ink: Vec<(Node<'a, 'i>, Frame)>,
    labels: Vec<(Node<'a, 'i>, Frame)>,
}

impl<'a, 'i> Found<'a, 'i> {
    fn look(&mut self, node: Node<'a, 'i>, place: Place, depth: usize) {
        if depth > super::DEEPEST {
            return;
        }
        for n in node.children().filter(|n| n.is_element()) {
            let frame = |around: Option<Node>| place.frame(child(around?, "xfrm")?);
            match n.tag_name().name() {
                "pic" => {
                    // A film or a sound shows its first picture.
                    let plays = n
                        .descendants()
                        .any(|c| named(&c, "videoFile") || named(&c, "audioFile"));
                    if !plays && let Some(f) = frame(child(n, "spPr")) {
                        self.pictures.push((n, f));
                    }
                }
                "contentPart" => {
                    if let Some(f) = frame(Some(n)) {
                        self.ink.push((n, f));
                    }
                }
                "sp" => {
                    if let Some(f) = frame(child(n, "spPr")) {
                        self.labels.push((n, f));
                    }
                }
                "grpSp" => self.look(n, place.group(n).unwrap_or(place), depth + 1),
                "AlternateContent" => {
                    if let Some(first) = child(n, "Choice").or_else(|| child(n, "Fallback")) {
                        self.look(first, place, depth + 1);
                    }
                }
                _ => {}
            }
        }
    }
}

/// The file of the picture in a `pic`, or of the ink in a `contentPart`.
fn target<'l>(node: Node, links: &'l HashMap<String, Link>) -> Option<&'l str> {
    let (from, name) = match inside(node, "blip") {
        Some(blip) => (blip, "embed"),
        None => (node, "id"),
    };
    let id = from
        .attributes()
        .find(|a| a.name() == name && a.namespace().is_some())?;
    Some(links.get(id.value())?.to.as_str())
}

/// The part that was cut off, from left to bottom.
fn crop(pic: Node) -> [f32; 4] {
    let cut = inside(pic, "srcRect");
    ["l", "t", "r", "b"].map(|side| {
        let part = cut.and_then(|c| value(c, side)?.parse::<f32>().ok());
        // Less than nothing is an edge around the picture.
        (part.unwrap_or(0.0) / 100_000.0).clamp(0.0, 0.95)
    })
}

fn picture(file: &mut Parts, name: &str, pic: Node, f: Frame) -> Option<Mark> {
    drawn(file, name, f, crop(pic))
}

/// The picture with this name in the file, if it is big enough for writing.
pub fn drawn(file: &mut Parts, name: &str, f: Frame, crop: [f32; 4]) -> Option<Mark> {
    let picture = Picture::load(file.bytes(name).ok()?)?;
    if picture.width.checked_mul(picture.height)? < FEWEST_DOTS {
        return None;
    }
    Some(Mark::Picture {
        x: f.x,
        y: f.y,
        width: f.width,
        height: f.height,
        picture,
        turn: f.turn,
        crop,
        says: String::new(),
    })
}

/// How often each picture is used on the slides.
pub fn count(xml: &str, links: &HashMap<String, Link>, used: &mut HashMap<String, usize>) {
    let Ok(doc) = Document::parse(xml) else {
        return;
    };
    let names: HashSet<&str> = doc
        .descendants()
        .filter(|n| named(n, "pic"))
        .filter_map(|n| target(n, links))
        .collect();
    for name in names {
        *used.entry(name.to_string()).or_default() += 1;
    }
}

/// The pictures and pen strokes on a slide of this size, and whether there are pen strokes.
pub fn on_slide(
    file: &mut Parts,
    doc: &Document,
    links: &HashMap<String, Link>,
    size: (f32, f32),
    used: &HashMap<String, usize>,
) -> Option<(Sheet, bool)> {
    let mut found = Found::default();
    found.look(inside(doc.root_element(), "spTree")?, WHOLE, 0);
    let mut marks = vec![];
    let mut frames = vec![];
    for (pic, f) in &found.pictures {
        let Some(name) = target(*pic, links) else {
            continue;
        };
        let part = f.width * f.height / (size.0 * size.1);
        if part >= LEAST_PART
            && used.get(name).is_none_or(|n| *n <= DESIGN)
            && let Some(mark) = picture(file, name, *pic, *f)
        {
            marks.push(mark);
            frames.push(*f);
        }
    }
    let before = marks.len();
    for (part, f) in &found.ink {
        if let Some(name) = target(*part, links) {
            marks.extend(strokes(file, name, *f).unwrap_or_default());
        }
    }
    let ink = marks.len() > before;
    if marks.is_empty() {
        return None;
    }
    // Words that were put on a picture belong to it.
    let writer = Writer::default();
    for (shape, f) in found.labels {
        let middle = (f.x + f.width / 2.0, f.y + f.height / 2.0);
        if !frames.iter().any(|p| p.holds(middle.0, middle.1)) {
            continue;
        }
        let text = one_line(&writer.text_of(shape));
        if !is_label(&text) {
            continue;
        }
        let points = inside(shape, "rPr")
            .and_then(|r| value(r, "sz")?.parse::<f32>().ok())
            .map_or(18.0, |sz| sz / 100.0);
        marks.push(label(f, points, text));
    }
    let sheet = Sheet {
        width: size.0,
        height: size.1,
        marks,
    };
    Some((sheet, ink))
}

/// Words that were put on a picture, with letters of this size.
pub fn label(f: Frame, points: f32, text: String) -> Mark {
    Mark::Text {
        x: f.x + 7.0,
        y: f.y + 4.0,
        size: points.clamp(6.0, 60.0),
        text,
    }
}

pub fn is_label(text: &str) -> bool {
    !text.is_empty() && text.chars().count() <= LONGEST_LABEL
}

/// Is a picture of this many points in a document more than decoration?
pub fn is_worth_a_sheet(width: f32, height: f32) -> bool {
    width * height >= LEAST_POINTS
}

/// A picture on a sheet of its own.
pub fn alone(
    file: &mut Parts,
    name: &str,
    (width, height): (f32, f32),
    turn: f32,
    crop: [f32; 4],
) -> Option<Sheet> {
    // A picture that lies on its side needs a sheet that does too.
    let lies = (45.0..135.0).contains(&(turn.rem_euclid(180.0)));
    let (across, down) = if lies {
        (height, width)
    } else {
        (width, height)
    };
    let frame = Frame {
        x: MARGIN + (across - width) / 2.0,
        y: MARGIN + (down - height) / 2.0,
        width,
        height,
        turn,
    };
    let mark = drawn(file, name, frame, crop)?;
    Some(Sheet {
        width: across + 2.0 * MARGIN,
        height: down + 2.0 * MARGIN,
        marks: vec![mark],
    })
}

/// The pictures of a document, each on a sheet of its own, and its pen strokes together on the
/// last ones. Also says on which of these sheets (counted from 0) each picture or stroke is.
pub fn in_document<'a>(
    file: &mut Parts,
    doc: &'a Document,
    links: &HashMap<String, Link>,
) -> (Vec<Sheet>, HashMap<roxmltree::NodeId, usize>) {
    let mut sheets = vec![];
    let mut places = HashMap::new();
    let mut known: HashMap<&str, usize> = HashMap::new();
    let shown = |n: &Node| !n.ancestors().any(|a| named(&a, "Fallback"));
    let around = |n: Node<'a, 'a>| n.ancestors().find(|a| named(a, "drawing"));
    for pic in doc
        .descendants()
        .filter(|n| named(n, "pic") && n.has_children() && shown(n))
    {
        let Some(name) = target(pic, links) else {
            continue;
        };
        if let Some(sheet) = known.get(name) {
            places.insert(pic.id(), *sheet);
            continue;
        }
        let Some((width, height)) = around(pic)
            .and_then(|d| pair(inside(d, "extent")?, ("cx", "cy")))
            .map(|(w, h)| (w / POINT, h / POINT))
        else {
            continue;
        };
        if !is_worth_a_sheet(width, height) || sheets.len() >= MOST {
            continue;
        }
        let turn = child(pic, "spPr")
            .and_then(|s| value(child(s, "xfrm")?, "rot")?.parse::<f32>().ok())
            .unwrap_or(0.0)
            / 60_000.0;
        if let Some(sheet) = alone(file, name, (width, height), turn, crop(pic)) {
            known.insert(name, sheets.len());
            places.insert(pic.id(), sheets.len());
            sheets.push(sheet);
        }
    }
    ink_of_document(file, doc, links, &mut sheets, &mut places);
    (sheets, places)
}

/// Word says how far strokes are from their paragraph, not where that is on the page. So those of
/// one paragraph stay together, and the paragraphs come below each other.
fn ink_of_document(
    file: &mut Parts,
    doc: &Document,
    links: &HashMap<String, Link>,
    sheets: &mut Vec<Sheet>,
    places: &mut HashMap<roxmltree::NodeId, usize>,
) {
    let (mut width, height) = (612.0_f32, 792.0);
    let mut marks: Vec<Mark> = vec![];
    let mut top = MARGIN;
    let mut parts: Vec<Node> = doc
        .descendants()
        .filter(|n| named(n, "contentPart"))
        .collect();
    while let Some(first) = parts.first().copied() {
        let paragraph = |n: Node| n.ancestors().find(|a| named(a, "p")).map(|p| p.id());
        let mine: Vec<Node> = parts
            .extract_if(.., |n| paragraph(*n) == paragraph(first))
            .collect();
        let mut group = vec![];
        for part in &mine {
            let anchor = part.ancestors().find(|a| named(a, "drawing"));
            let from = |name: &str| {
                let at = inside(child(anchor?.first_element_child()?, name)?, "posOffset")?;
                Some(at.text()?.trim().parse::<f32>().ok()? / POINT)
            };
            let Some(mut frame) = child(*part, "xfrm").and_then(|x| WHOLE.frame(x)) else {
                continue;
            };
            frame.x += from("positionH").unwrap_or(0.0);
            frame.y += from("positionV").unwrap_or(0.0);
            if let Some(name) = target(*part, links) {
                group.extend(strokes(file, name, frame).unwrap_or_default());
            }
        }
        let points = |m: &Mark| match m {
            Mark::Stroke(s) => s.points.clone(),
            _ => vec![],
        };
        let all: Vec<(f32, f32)> = group.iter().flat_map(points).collect();
        if all.is_empty() {
            continue;
        }
        let edge = |of: fn(&(f32, f32)) -> f32, pick: fn(f32, f32) -> f32| {
            all.iter().map(of).reduce(pick).unwrap_or(0.0)
        };
        let (left, right) = (edge(|p| p.0, f32::min), edge(|p| p.0, f32::max));
        let (above, below) = (edge(|p| p.1, f32::min), edge(|p| p.1, f32::max));
        if top + below - above > height - MARGIN && !marks.is_empty() {
            sheets.push(Sheet {
                width,
                height,
                marks: std::mem::take(&mut marks),
            });
            top = MARGIN;
        }
        // Notes in the margin are left of the paragraph.
        let aside = (MARGIN - left).max(0.0);
        width = width.max(right + aside + MARGIN);
        for m in &mut group {
            if let Mark::Stroke(s) = m {
                for p in &mut s.points {
                    *p = (p.0 + aside, p.1 - above + top);
                }
            }
        }
        top += below - above + 14.0;
        marks.extend(group);
        for part in mine {
            places.insert(part.id(), sheets.len());
        }
    }
    if !marks.is_empty() {
        sheets.push(Sheet {
            width,
            height: top.max(height),
            marks,
        });
    }
}

/// The pen strokes in an ink file (InkML), put in their frame.
fn strokes(file: &mut Parts, name: &str, frame: Frame) -> Result<Vec<Mark>> {
    let xml = file.read(name)?;
    let doc = Document::parse(&xml)?;
    let brushes: HashMap<&str, Brush> = doc
        .descendants()
        .filter(|n| named(n, "brush"))
        .filter_map(|n| Some((value(n, "id")?, brush(n))))
        .collect();
    // Which numbers of a point are its place.
    let channels: Vec<&str> = doc
        .descendants()
        .find(|n| named(n, "traceFormat"))
        .map(|f| f.children().filter_map(|c| value(c, "name")).collect())
        .unwrap_or_default();
    let place = |name: &str, usual| channels.iter().position(|c| *c == name).unwrap_or(usual);
    let (at_x, at_y) = (place("X", 0), place("Y", 1));
    let lines: Vec<(Brush, Vec<(f32, f32)>)> = doc
        .descendants()
        .filter(|n| named(n, "trace"))
        .map(|n| {
            let brush = value(n, "brushRef").and_then(|b| brushes.get(b.trim_start_matches('#')));
            let points = trace(n.text().unwrap_or_default())
                .into_iter()
                .filter_map(|p| Some((*p.get(at_x)? * INK, *p.get(at_y)? * INK)))
                .collect();
            (brush.copied().unwrap_or_default(), points)
        })
        .collect();
    let all = || lines.iter().flat_map(|(_, points)| points);
    let least = |of: fn(&(f32, f32)) -> f32| all().map(of).reduce(f32::min).unwrap_or(0.0);
    let most = |of: fn(&(f32, f32)) -> f32| all().map(of).reduce(f32::max).unwrap_or(0.0);
    let (left, top) = (least(|p| p.0), least(|p| p.1));
    // Strokes can be made bigger or smaller afterwards.
    let scale = |now: f32, then: f32| if then > 1.0 { now / then } else { 1.0 };
    let across = scale(frame.width, most(|p| p.0) - left);
    let down = scale(frame.height, most(|p| p.1) - top);
    Ok(lines
        .into_iter()
        .filter(|(_, points)| !points.is_empty())
        .map(|(brush, points)| {
            let points = points
                .into_iter()
                .map(|(x, y)| (frame.x + (x - left) * across, frame.y + (y - top) * down))
                .collect();
            Mark::Stroke(Stroke {
                points,
                color: brush.color,
                width: brush.width,
                opacity: brush.opacity,
            })
        })
        .collect())
}

#[derive(Clone, Copy)]
struct Brush {
    color: [f32; 3],
    width: f32,
    opacity: f32,
}

impl Default for Brush {
    fn default() -> Self {
        Brush {
            color: [0.0; 3],
            width: 1.5,
            opacity: 1.0,
        }
    }
}

fn brush(node: Node) -> Brush {
    let property = |name: &str| {
        let found = node
            .children()
            .find(|c| named(c, "brushProperty") && value(*c, "name") == Some(name))?;
        value(found, "value")
    };
    let mut brush = Brush::default();
    if let Some(cm) = property("width").and_then(|w| w.parse::<f32>().ok()) {
        brush.width = (cm * 72.0 / 2.54).clamp(0.6, 30.0);
    }
    let color = property("color").and_then(|c| u32::from_str_radix(c.strip_prefix('#')?, 16).ok());
    if let Some(color) = color {
        let [_, r, g, b] = color.to_be_bytes();
        brush.color = [r, g, b].map(|c| c as f32 / 255.0);
        // White ink is for a dark slide, and this sheet is white.
        if brush.color.iter().all(|c| *c > 0.85) {
            brush.color = [0.2; 3];
        }
    }
    let clear = property("transparency").and_then(|t| t.parse::<f32>().ok());
    if let Some(clear) = clear {
        brush.opacity = (1.0 - clear / 255.0).clamp(0.25, 1.0);
    }
    if property("rasterOp") == Some("maskPen") {
        brush.opacity = 0.4; // A highlighter.
    }
    brush
}

/// The points of a stroke. A sign before a number says that it is how much something changed (') or how
/// much that change changed ("), and that goes on for later points until another sign comes.
fn trace(text: &str) -> Vec<Vec<f32>> {
    let mut out: Vec<Vec<f32>> = vec![];
    // For each number of a point: the sign, the value and its last change.
    let mut state: Vec<(char, f32, f32)> = vec![];
    for point in text.split(',') {
        let mut signs = None;
        let mut at = 0;
        let mut number = String::new();
        let mut end = |number: &mut String, sign: &mut Option<char>, at: &mut usize| {
            if number.is_empty() {
                return;
            }
            let first = state.len() <= *at;
            if first {
                state.push(('!', 0.0, 0.0));
            }
            let (kind, last, change) = &mut state[*at];
            if let Some(sign) = sign.take() {
                *kind = sign;
            }
            // "*" is the same as before, and "T" and "F" are for buttons.
            let n = match number.as_str() {
                "*" => match *kind {
                    '!' => *last,
                    '\'' => *change,
                    _ => 0.0,
                },
                n => n.parse().unwrap_or(0.0),
            };
            let new = match *kind {
                '\'' => *last + n,
                '"' => *last + *change + n,
                _ => n,
            };
            (*last, *change) = (new, if first { 0.0 } else { new - *last });
            number.clear();
            *at += 1;
        };
        for c in point.chars() {
            match c {
                '!' | '\'' | '"' => {
                    end(&mut number, &mut signs, &mut at);
                    signs = Some(c);
                }
                '-' => {
                    end(&mut number, &mut signs, &mut at);
                    number.push(c);
                }
                '*' | 'T' | 'F' | '?' => {
                    end(&mut number, &mut signs, &mut at);
                    number.push(c);
                    end(&mut number, &mut signs, &mut at);
                }
                c if c.is_whitespace() => end(&mut number, &mut signs, &mut at),
                c => number.push(c),
            }
        }
        end(&mut number, &mut signs, &mut at);
        if at > 0 {
            out.push(state.iter().map(|(_, value, _)| *value).collect());
        }
    }
    out.retain(|p| p.iter().all(|n| n.is_finite()));
    out
}

#[cfg(test)]
pub mod tests {
    use super::super::tests::{links, sheet, write};
    use super::super::{Pages, pages};
    use super::*;

    /// A picture with this many dots.
    pub fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = vec![];
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().unwrap();
        let dots = vec![200; (width * height) as usize];
        writer.write_image_data(&dots).unwrap();
        writer.finish().unwrap();
        out
    }

    fn pic(id: &str, x: u32, y: u32, width: u32, height: u32) -> String {
        format!(
            r#"<p:pic><p:blipFill><a:blip r:embed="{id}"/></p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{width}" cy="{height}"/></a:xfrm></p:spPr></p:pic>"#
        )
    }

    const INK_FILE: &str = r##"<i:ink xmlns:i="i"><i:definitions><i:context xml:id="c"><i:inkSource><i:traceFormat><i:channel name="X"/><i:channel name="Y"/><i:channel name="F"/></i:traceFormat></i:inkSource></i:context>
        <i:brush xml:id="b"><i:brushProperty name="width" value="0.1"/><i:brushProperty name="color" value="#FF0000"/></i:brush></i:definitions>
        <i:trace brushRef="#b">100 200 5,300 200 5,300 600 5</i:trace></i:ink>"##;

    #[test]
    fn strokes_are_read_as_office_writes_them() {
        let flat = |text| {
            let points = trace(text).into_iter().map(|p| (p[0], p[1]));
            points.collect::<Vec<_>>()
        };
        assert_eq!(flat("10 20 5,11 19 5"), [(10.0, 20.0), (11.0, 19.0)]);
        // The example in the description of InkML: a place, the step to the next one, and then how
        // much each step changes.
        assert_eq!(
            flat("1125 18432,'23'43,\"7\"-8,3-5,7 -3,6 2"),
            [
                (1125.0, 18432.0),
                (1148.0, 18475.0),
                (1178.0, 18510.0),
                (1211.0, 18540.0),
                (1251.0, 18567.0),
                (1297.0, 18596.0)
            ]
        );
        assert_eq!(flat("7 8,* *"), [(7.0, 8.0), (7.0, 8.0)]);
        assert!(flat("").is_empty());
    }

    #[test]
    fn a_slide_is_read_when_something_big_or_written_is_on_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Lecture.pptx");
        let ids = |n: usize| -> Vec<(String, String)> {
            (1..=n)
                .map(|i| (format!("r{i}"), format!("slides/slide{i}.xml")))
                .collect()
        };
        let list: String = ids(5)
            .iter()
            .map(|(id, _)| format!(r#"<p:sldId id="1" r:id="{id}"/>"#))
            .collect();
        let main = format!(
            r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst>{list}</p:sldIdLst><p:sldSz cx="9144000" cy="6858000"/></p:presentation>"#
        );
        let kinds = ids(5);
        let kinds: Vec<_> = kinds
            .iter()
            .map(|(i, f)| (i.as_str(), "slide", f.as_str()))
            .collect();
        let logo = pic("logo", 0, 0, 4_000_000, 4_000_000);
        let small = pic("cell", 0, 0, 900_000, 900_000);
        let big = pic("cell", 1_270_000, 0, 5_000_000, 4_000_000);
        // Half as big, in a group that was made smaller.
        let ink = r#"<p:grpSp><p:grpSpPr><a:xfrm><a:off x="1270000" y="0"/><a:ext cx="1000000" cy="1000000"/><a:chOff x="0" y="0"/><a:chExt cx="2000000" cy="2000000"/></a:xfrm></p:grpSpPr>
            <mc:AlternateContent><mc:Choice><p:contentPart r:id="ink"><p:xfrm><a:off x="254000" y="0"/><a:ext cx="508000" cy="1016000"/></p:xfrm></p:contentPart></mc:Choice><mc:Fallback/></mc:AlternateContent></p:grpSp>"#;
        let of_slide = links(&[
            ("logo", "image", "../media/logo.png"),
            ("cell", "image", "../media/cell.png"),
            ("ink", "customXml", "../ink/ink1.xml"),
        ]);
        let bodies = [logo.clone(), logo.clone(), logo, small, big + ink];
        let names: Vec<_> = (1..=5)
            .map(|i| {
                (
                    format!("ppt/slides/slide{i}.xml"),
                    format!("ppt/slides/_rels/slide{i}.xml.rels"),
                )
            })
            .collect();
        let picture = png(300, 200);
        let mut parts: Vec<(&str, Vec<u8>)> = vec![
            ("ppt/presentation.xml", main.into()),
            ("ppt/_rels/presentation.xml.rels", links(&kinds).into()),
            ("ppt/media/logo.png", picture.clone()),
            ("ppt/media/cell.png", picture),
            ("ppt/ink/ink1.xml", INK_FILE.into()),
        ];
        for ((name, rels), body) in names.iter().zip(bodies) {
            parts.push((name, sheet(&body).into()));
            parts.push((rels, of_slide.clone().into()));
        }
        write(&path, &parts)?;
        let Pages { texts, drawn } = pages(&path)?;
        // The logo is on every slide, and the small one is only a sign.
        assert_eq!(drawn.map(|(_, on)| on), Some(vec![4]));
        assert_eq!(texts[0], "[Picture]");
        assert!(texts[4].contains(super::super::BY_HAND), "{}", texts[4]);

        let mut file = Parts::open(&path)?;
        let xml = file.read("ppt/slides/slide5.xml")?;
        let links = file.links("ppt/slides/slide5.xml")?;
        let doc = Document::parse(&xml)?;
        let (sheet, by_hand) =
            on_slide(&mut file, &doc, &links, (720.0, 540.0), &HashMap::new()).unwrap();
        assert!(by_hand);
        let Some(Mark::Stroke(stroke)) = sheet.marks.last() else {
            panic!("the stroke is missing");
        };
        assert_eq!(stroke.color, [1.0, 0.0, 0.0]);
        let near =
            |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1;
        assert!(near(stroke.points[0], (110.0, 0.0)), "{:?}", stroke.points);
        assert!(near(stroke.points[2], (130.0, 40.0)), "{:?}", stroke.points);
        Ok(())
    }

    #[test]
    fn pictures_and_ink_of_a_document_get_their_own_pages() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Lab.docx");
        let picture = |id: &str, width: u32| {
            format!(
                r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="{width}" cy="3000000"/><wp:docPr descr="A cell"/><pic:pic><pic:blipFill><a:blip r:embed="{id}"/></pic:blipFill></pic:pic></wp:inline></w:drawing></w:r></w:p>"#
            )
        };
        let ink = r#"<w:p><w:r><w:drawing><wp:anchor><wp:positionV><wp:posOffset>127000</wp:posOffset></wp:positionV><wp:extent cx="1" cy="1"/><c:contentPart r:id="ink"><c:xfrm><a:off x="0" y="0"/><a:ext cx="508000" cy="1016000"/></c:xfrm></c:contentPart></wp:anchor></w:drawing></w:r></w:p>"#;
        let body = [
            picture("a", 4_000_000),
            picture("a", 4_000_000),
            picture("a", 100_000),
            ink.into(),
        ]
        .concat();
        let xml = format!(
            r#"<w:document xmlns:w="w" xmlns:wp="wp" xmlns:pic="pic" xmlns:a="a" xmlns:r="r" xmlns:c="c"><w:body>{body}</w:body></w:document>"#
        );
        let of_document = links(&[
            ("a", "image", "media/a.png"),
            ("ink", "customXml", "ink/ink1.xml"),
        ]);
        write(
            &path,
            &[
                ("word/document.xml", xml.into_bytes()),
                ("word/_rels/document.xml.rels", of_document.into()),
                ("word/media/a.png", png(300, 200)),
                ("word/ink/ink1.xml", INK_FILE.into()),
            ],
        )?;
        let Pages { texts, drawn } = pages(&path)?;
        let one = "[Picture: A cell, see page 2]";
        assert_eq!(
            texts,
            [
                &format!("{one}\n{one}\n{one}\n[Handwriting: see page 3]"),
                "",
                ""
            ]
        );
        assert_eq!(drawn.map(|(_, on)| on), Some(vec![1, 2]));
        Ok(())
    }
}
