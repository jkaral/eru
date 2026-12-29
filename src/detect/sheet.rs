//! Draws a page with ink, pictures and typed text as a PDF file, so that it goes the same way as
//! the PDF files of other note apps. Places are in points (1/72 inch), counted from the top left.

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use std::collections::BTreeMap;

/// A sheet is at least this big (US Letter). Pages in OneNote have no end, so they become several.
const WIDTH: f32 = 612.0;
const HEIGHT: f32 = 792.0;
const MARGIN: f32 = 36.0;
/// Hidden letters that make `pdfscan` send a page with ink to the handwriting reader, however much
/// was typed on it.
const PLEASE_READ: usize = 24;
/// From here on `pdfscan` takes hidden text on a page with a picture for a scanned article.
const SCANNED: usize = 280;

pub struct Stroke {
    pub points: Vec<(f32, f32)>,
    pub color: [f32; 3],
    pub width: f32,
    /// 1 covers what is below, and less lets it through, like a highlighter.
    pub opacity: f32,
}

pub enum Mark {
    Stroke(Stroke),
    Text {
        x: f32,
        y: f32,
        size: f32,
        text: String,
    },
    Picture {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        picture: Picture,
        /// Degrees it was turned to the right, around its middle.
        turn: f32,
        /// How much of the picture was cut off: left, top, right and bottom, from 0 to 1.
        crop: [f32; 4],
        /// What the app read in it.
        says: String,
    },
    /// Words that aren't drawn, only found.
    Hidden {
        x: f32,
        y: f32,
        text: String,
    },
}

impl Mark {
    /// Left, top, right, bottom.
    fn bounds(&self) -> [f32; 4] {
        match self {
            Mark::Stroke(s) => {
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for (x, y) in &s.points {
                    b = [b[0].min(*x), b[1].min(*y), b[2].max(*x), b[3].max(*y)];
                }
                b
            }
            Mark::Text { x, y, size, text } => {
                [*x, *y, x + text_width(text, *size), y + size * 1.2]
            }
            Mark::Picture {
                x,
                y,
                width,
                height,
                ..
            } => [*x, *y, x + width, y + height],
            Mark::Hidden { x, y, .. } => [*x, *y, *x, *y],
        }
    }
}

/// About how wide a text is in Helvetica.
pub fn text_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.5
}

#[derive(Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// A whole JPEG file, or three bytes for each dot.
    data: Vec<u8>,
    /// How many colours a dot of the JPEG has.
    jpeg: Option<u8>,
}

impl Picture {
    pub fn load(file: Vec<u8>) -> Option<Picture> {
        if file.starts_with(&[0xff, 0xd8]) {
            let (width, height, colours) = jpeg_size(&file)?;
            return Some(Picture {
                width,
                height,
                data: file,
                jpeg: Some(colours),
            });
        }
        let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        // No screen or camera makes more than this, but a small file can ask for it.
        let size = reader.output_buffer_size().filter(|s| *s < 400_000_000)?;
        let mut raw = vec![0; size];
        let info = reader.next_frame(&mut raw).ok()?;
        raw.truncate(info.buffer_size());
        let on_white = |c: u8, a: u8| (c as u32 * a as u32 / 255 + 255 - a as u32) as u8;
        let data = match info.color_type {
            png::ColorType::Rgb => raw,
            png::ColorType::Rgba => raw
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [0, 1, 2].map(|i| on_white(p[i], p[3])))
                .collect(),
            png::ColorType::Grayscale => raw.iter().flat_map(|&g| [g; 3]).collect(),
            png::ColorType::GrayscaleAlpha => raw
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|p| [on_white(p[0], p[1]); 3])
                .collect(),
            png::ColorType::Indexed => return None,
        };
        Some(Picture {
            width: info.width,
            height: info.height,
            data,
            jpeg: None,
        })
    }

    fn stream(&self) -> Stream {
        let mut dict = dictionary! {
            "Type" => "XObject", "Subtype" => "Image",
            "Width" => self.width as i64, "Height" => self.height as i64,
            "BitsPerComponent" => 8,
            "ColorSpace" => match self.jpeg {
                Some(1) => "DeviceGray",
                Some(4) => "DeviceCMYK",
                _ => "DeviceRGB",
            },
        };
        if self.jpeg.is_some() {
            dict.set("Filter", "DCTDecode");
            return Stream::new(dict, self.data.clone()).with_compression(false);
        }
        Stream::new(dict, self.data.clone())
    }
}

/// Width, height and number of colours, from the start of the picture itself.
fn jpeg_size(file: &[u8]) -> Option<(u32, u32, u8)> {
    let mut at = 2;
    loop {
        let (&mark, &kind) = (file.get(at)?, file.get(at + 1)?);
        if mark != 0xff {
            return None;
        }
        if kind == 0xff {
            at += 1;
            continue;
        }
        let two = |i: usize| Some(u16::from_be_bytes([*file.get(i)?, *file.get(i + 1)?]));
        // The kinds of picture, except three marks in between that are something else.
        if (0xc0..=0xcf).contains(&kind) && ![0xc4, 0xc8, 0xcc].contains(&kind) {
            let (height, width) = (two(at + 5)?, two(at + 7)?);
            return Some((width.into(), height.into(), *file.get(at + 9)?));
        }
        at += 2 + two(at + 2)? as usize;
    }
}

/// Letters of one kind of text: Latin ones, Greek ones and signs, or anything else.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Font {
    Latin,
    Symbol,
    /// Not drawn, because every script would need its own font. The words can still be found.
    Other(usize),
}

impl Font {
    fn name(self) -> String {
        match self {
            Font::Latin => "F".into(),
            Font::Symbol => "S".into(),
            Font::Other(n) => format!("O{n}"),
        }
    }
}

/// The letters that are in Symbol, a font every PDF program has, in the order of their codes.
const SYMBOL: &[(u8, &str)] = &[
    (0x22, "∀"),
    (0x24, "∃"),
    (0x27, "∋"),
    (0x40, "≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ"),
    (0x5c, "∴"),
    (0x5e, "⊥"),
    (0x61, "αβχδεφγηιϕκλμνοπθρστυϖωξψζ"),
    (0xa3, "≤"),
    (0xa5, "∞"),
    (0xab, "↔←↑→↓"),
    (0xb3, "≥"),
    (0xb5, "∝∂"),
    (0xb9, "≠≡≈"),
    (0xc4, "⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇"),
    (0xd5, "∏√⋅"),
    (0xd9, "∧∨⇔⇐⇑⇒⇓"),
    (0xe5, "∑"),
    (0xf2, "∫"),
];

#[derive(Default)]
struct Fonts {
    used: BTreeMap<Font, BTreeMap<u8, char>>,
    /// The letters that got a code in `Font::Other`.
    others: Vec<char>,
}

impl Fonts {
    /// The font of a letter, and its code there.
    fn code(&mut self, c: char) -> (Font, u8) {
        let latin = match c {
            '\u{20}'..='\u{7e}' => Some(c as u8),
            _ => {
                let text = c.to_string();
                let (bytes, _, missing) = encoding_rs::WINDOWS_1252.encode(&text);
                (!missing && bytes.len() == 1 && bytes[0] >= 0x80).then(|| bytes[0])
            }
        };
        let symbol = || {
            SYMBOL.iter().find_map(|(first, letters)| {
                Some(first + letters.chars().position(|l| l == c)? as u8)
            })
        };
        let (font, code) = if let Some(code) = latin {
            (Font::Latin, code)
        } else if let Some(code) = symbol() {
            (Font::Symbol, code)
        } else {
            let at = self.others.iter().position(|o| *o == c).unwrap_or_else(|| {
                self.others.push(c);
                self.others.len() - 1
            });
            // 200 letters a font, and none of them where programs expect a space or a line's end.
            (Font::Other(at / 200), 40 + (at % 200) as u8)
        };
        self.used.entry(font).or_default().insert(code, c);
        (font, code)
    }

    /// The text cut into pieces of one font.
    fn pieces(&mut self, text: &str) -> Vec<(Font, Vec<u8>)> {
        let mut out: Vec<(Font, Vec<u8>)> = vec![];
        for c in text.chars().filter(|c| !c.is_control()) {
            let (font, code) = self.code(c);
            match out.last_mut() {
                Some((f, codes)) if *f == font => codes.push(code),
                _ => out.push((font, vec![code])),
            }
        }
        out
    }

    fn save(&self, doc: &mut Document) -> Dictionary {
        let mut fonts = Dictionary::new();
        for (font, letters) in &self.used {
            let mut map = String::from(
                "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
                 /CMapName /eru def /CMapType 2 def\n\
                 1 begincodespacerange <00> <FF> endcodespacerange\n",
            );
            let letters: Vec<_> = letters.iter().collect();
            for part in letters.chunks(100) {
                map += &format!("{} beginbfchar\n", part.len());
                for (code, c) in part {
                    let hex: String = c
                        .encode_utf16(&mut [0; 2])
                        .iter()
                        .map(|u| format!("{u:04X}"))
                        .collect();
                    map += &format!("<{code:02X}> <{hex}>\n");
                }
                map += "endbfchar\n";
            }
            map += "endcmap end end";
            let map = doc.add_object(Stream::new(Dictionary::new(), map.into_bytes()));
            let mut dict = dictionary! {
                "Type" => "Font", "Subtype" => "Type1", "ToUnicode" => map,
                "BaseFont" => if *font == Font::Symbol { "Symbol" } else { "Helvetica" },
            };
            match font {
                Font::Latin => dict.set("Encoding", "WinAnsiEncoding"),
                Font::Symbol => {}
                Font::Other(_) => {
                    dict.set("FirstChar", 40);
                    dict.set("LastChar", 239);
                    dict.set("Widths", vec![Object::Integer(500); 200]);
                    let mut names = vec![Object::Integer(40)];
                    names.extend((0..200).map(|_| Object::Name(b".notdef".to_vec())));
                    dict.set(
                        "Encoding",
                        dictionary! { "Type" => "Encoding", "Differences" => names },
                    );
                }
            }
            fonts.set(font.name(), doc.add_object(dict));
        }
        fonts
    }
}

/// Where to cut a long page, best where nothing is written. Returns the top and bottom of each part.
fn cuts(marks: &[Mark], mut top: f32, bottom: f32, height: f32) -> Vec<(f32, f32)> {
    let mut busy: Vec<(f32, f32)> = marks
        .iter()
        .map(|m| m.bounds())
        // A picture that is longer than a sheet can't be spared.
        .filter(|b| b[3] - b[1] < height * 0.6)
        .map(|b| (b[1], b[3]))
        .collect();
    busy.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut parts = vec![];
    while bottom - top > height * 1.2 {
        let (from, to) = (top + height * 0.6, top + height);
        // The widest empty strip between these two.
        let (mut best, mut free) = ((0.0, to), from);
        for (a, b) in busy.iter().filter(|(a, b)| *b > from && *a < to) {
            if a - free > best.0 {
                best = (a - free, (free + a) / 2.0);
            }
            free = free.max(*b);
        }
        if to - free > best.0 {
            best = (to - free, (free + to) / 2.0);
        }
        parts.push((top, best.1));
        top = best.1;
    }
    parts.push((top, bottom.max(top + height)));
    parts
}

/// Put the marks on as many sheets as they need.
pub fn draw(marks: &[Mark]) -> anyhow::Result<Vec<u8>> {
    let mut edge = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for b in marks.iter().map(|m| m.bounds()) {
        edge = [
            edge[0].min(b[0]),
            edge[1].min(b[1]),
            edge[2].max(b[2]),
            edge[3].max(b[3]),
        ];
    }
    if marks.is_empty() {
        edge = [0.0; 4];
    }
    // Notes can begin far to the right, or left of the page's edge.
    let left = edge[0] - MARGIN;
    let above = edge[1].min(MARGIN) - MARGIN;
    let width = (edge[2] - left + MARGIN).max(WIDTH);
    let height = width * HEIGHT / WIDTH;

    let mut pdf = Pdf::new();
    for (top, bottom) in cuts(marks, above, edge[3] + MARGIN, height) {
        let inside = |m: &&Mark| {
            let b = m.bounds();
            match m {
                // A line on the cut is on one sheet only, so that nobody finds it twice.
                Mark::Text { .. } | Mark::Hidden { .. } => b[1] >= top && b[1] < bottom,
                _ => b[3] >= top && b[1] < bottom,
            }
        };
        let on: Vec<&Mark> = marks.iter().filter(inside).collect();
        if !on.is_empty() {
            pdf.add(&on, (left, top), (width, bottom - top))?;
        }
    }
    pdf.finish()
}

/// Sheets that already have a size and their marks.
pub fn draw_all(sheets: &[Sheet]) -> anyhow::Result<Vec<u8>> {
    let mut pdf = Pdf::new();
    for s in sheets {
        let marks: Vec<&Mark> = s.marks.iter().collect();
        pdf.add(&marks, (0.0, 0.0), (s.width, s.height))?;
    }
    pdf.finish()
}

pub struct Sheet {
    pub width: f32,
    pub height: f32,
    pub marks: Vec<Mark>,
}

impl Sheet {
    pub fn empty() -> Self {
        Sheet {
            width: WIDTH,
            height: HEIGHT,
            marks: vec![],
        }
    }
}

/// A PDF file in the making.
struct Pdf {
    doc: Document,
    pages: ObjectId,
    fonts: Fonts,
    font_list: ObjectId,
    sheets: Vec<(ObjectId, Dictionary)>,
}

impl Pdf {
    fn new() -> Self {
        let mut doc = Document::with_version("1.5");
        Pdf {
            pages: doc.new_object_id(),
            font_list: doc.new_object_id(),
            fonts: Fonts::default(),
            sheets: vec![],
            doc,
        }
    }

    fn add(&mut self, marks: &[&Mark], from: (f32, f32), size: (f32, f32)) -> anyhow::Result<()> {
        let (width, tall) = size;
        let place = |x: f32, y: f32| (x - from.0, tall - (y - from.1));
        let (ops, own) = sheet(marks, &mut self.doc, &mut self.fonts, place);
        let content = self.doc.add_object(Stream::new(
            Dictionary::new(),
            Content { operations: ops }.encode()?,
        ));
        let mut resources = own;
        resources.set("Font", self.font_list);
        let page = dictionary! {
            "Type" => "Page", "Parent" => self.pages, "Contents" => content, "Resources" => resources,
            "MediaBox" => vec![0.into(), 0.into(), Object::Real(width), Object::Real(tall)],
        };
        self.sheets.push((self.doc.new_object_id(), page));
        Ok(())
    }

    fn finish(mut self) -> anyhow::Result<Vec<u8>> {
        let doc = &mut self.doc;
        let list = self.fonts.save(doc);
        doc.objects.insert(self.font_list, list.into());
        let kids: Vec<Object> = self.sheets.iter().map(|(id, _)| (*id).into()).collect();
        let count = kids.len() as i64;
        for (id, page) in self.sheets {
            doc.objects.insert(id, page.into());
        }
        doc.objects.insert(
            self.pages,
            dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }.into(),
        );
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => self.pages });
        doc.trailer.set("Root", root);
        doc.compress();
        let mut out = vec![];
        doc.save_to(&mut out)?;
        Ok(out)
    }
}

/// What to draw for these marks, and the pictures and see-through inks it needs.
fn sheet(
    marks: &[&Mark],
    doc: &mut Document,
    fonts: &mut Fonts,
    place: impl Fn(f32, f32) -> (f32, f32),
) -> (Vec<Operation>, Dictionary) {
    let op = |name: &str, operands: Vec<Object>| Operation::new(name, operands);
    let real = Object::Real;
    let (mut ops, mut images, mut states) = (vec![], Dictionary::new(), Dictionary::new());
    let (mut hidden, mut has_ink) = (String::new(), false);
    for m in marks {
        if let Mark::Hidden { text, .. } = m {
            hidden += text;
            hidden.push('\n');
        }
        let Mark::Picture {
            x,
            y,
            width,
            height,
            picture,
            turn,
            crop: [left, top, right, bottom],
            says,
        } = m
        else {
            continue;
        };
        let name = format!("I{}", images.len());
        images.set(name.as_bytes(), doc.add_object(picture.stream()));
        ops.push(op("q", vec![]));
        let (px, py) = place(x + width / 2.0, y + height / 2.0);
        let (sin, cos) = (-turn).to_radians().sin_cos();
        let matrix = [cos, sin, -sin, cos, px, py];
        ops.push(op("cm", matrix.map(real).to_vec()));
        let frame = [-width / 2.0, -height / 2.0, *width, *height];
        ops.push(op("re", frame.map(real).to_vec()));
        ops.push(op("W", vec![]));
        ops.push(op("n", vec![]));
        let whole = (
            width / (1.0 - left - right).max(0.01),
            height / (1.0 - top - bottom).max(0.01),
        );
        let matrix = [
            whole.0,
            0.0,
            0.0,
            whole.1,
            -width / 2.0 - left * whole.0,
            -height / 2.0 - bottom * whole.1,
        ];
        ops.push(op("cm", matrix.map(real).to_vec()));
        ops.push(op("Do", vec![Object::Name(name.into_bytes())]));
        ops.push(op("Q", vec![]));
        hidden += says;
        hidden.push('\n');
    }
    let mut show = |ops: &mut Vec<Operation>, at: (f32, f32), size: f32, text: &str| {
        let matrix = [1.0, 0.0, 0.0, 1.0, at.0, at.1];
        ops.push(op("Tm", matrix.map(real).to_vec()));
        for (font, codes) in fonts.pieces(text) {
            let name = Object::Name(font.name().into_bytes());
            ops.push(op("Tf", vec![name, real(size)]));
            let text = Object::String(codes, StringFormat::Hexadecimal);
            ops.push(op("Tj", vec![text]));
        }
    };
    ops.push(op("BT", vec![]));
    for m in marks {
        if let Mark::Text { x, y, size, text } = m {
            show(&mut ops, place(*x, y + size), *size, text);
        }
    }
    ops.push(op("ET", vec![]));
    for m in marks {
        let Mark::Stroke(s) = m else { continue };
        has_ink = true;
        let name = format!("G{}", (s.opacity * 100.0) as u8);
        states.set(
            name.as_bytes(),
            dictionary! { "Type" => "ExtGState", "CA" => real(s.opacity) },
        );
        ops.push(op("gs", vec![Object::Name(name.into_bytes())]));
        ops.push(op("RG", s.color.map(real).to_vec()));
        ops.push(op("w", vec![real(s.width)]));
        // Round ends and corners. A dot is a line without a length, and only shows with these.
        ops.push(op("J", vec![1.into()]));
        ops.push(op("j", vec![1.into()]));
        for (i, (x, y)) in s.points.iter().enumerate() {
            let (x, y) = place(*x, *y);
            ops.push(op(if i == 0 { "m" } else { "l" }, vec![real(x), real(y)]));
        }
        if let [(x, y)] = s.points[..] {
            let (x, y) = place(x, y);
            ops.push(op("l", vec![real(x), real(y)]));
        }
        ops.push(op("S", vec![]));
    }
    let hidden = hidden.trim();
    let to_read = has_ink || !images.is_empty();
    if to_read || !hidden.is_empty() {
        ops.push(op("BT", vec![]));
        ops.push(op("Tr", vec![3.into()]));
        let most = if images.is_empty() || !has_ink {
            usize::MAX
        } else {
            SCANNED - PLEASE_READ
        };
        let short: String = hidden.chars().take(most).collect();
        for (i, line) in short.lines().enumerate() {
            show(&mut ops, (MARGIN, 14.0 * i as f32), 10.0, line);
        }
        let spaces = Object::String(vec![b' '; PLEASE_READ], StringFormat::Literal);
        if to_read {
            fonts.code(' ');
            ops.push(op("Tf", vec![Object::Name(b"F".to_vec()), real(10.0)]));
            ops.push(op("Tj", vec![spaces]));
        }
        ops.push(op("ET", vec![]));
    }
    (
        ops,
        dictionary! { "XObject" => images, "ExtGState" => states },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdfscan;

    fn line(y: f32, text: &str) -> Mark {
        Mark::Text {
            x: 40.0,
            y,
            size: 11.0,
            text: text.into(),
        }
    }

    fn ink(y: f32) -> Mark {
        Mark::Stroke(Stroke {
            points: vec![(50.0, y), (90.0, y + 12.0), (130.0, y)],
            color: [0.0; 3],
            width: 1.5,
            opacity: 1.0,
        })
    }

    fn texts(pdf: &[u8]) -> Vec<String> {
        pdf_extract::extract_text_from_mem_by_pages(pdf).unwrap()
    }

    #[test]
    fn typed_words_of_every_script_can_be_found() -> anyhow::Result<()> {
        let pdf = draw(&[
            line(40.0, "Café, 5 µm"),
            line(60.0, "ΔG → 0, α ≤ β"),
            line(80.0, "細胞 Клетка"),
        ])?;
        let text = texts(&pdf).join("");
        for words in ["Café, 5 µm", "ΔG → 0, α ≤ β", "細胞", "Клетка"] {
            assert!(text.contains(words), "{words} in {text}");
        }
        assert!(!pdfscan::scan(&pdf)[0].0.needs_reading());
        Ok(())
    }

    #[test]
    fn ink_is_read_however_much_is_typed() -> anyhow::Result<()> {
        let long = "Typed words that go on for quite a while, more than enough for a page.";
        let pdf = draw(&[line(40.0, long), ink(100.0)])?;
        assert!(pdfscan::scan(&pdf)[0].0.needs_reading());
        // The same notes give the same file, or eru would read them again each time.
        assert_eq!(pdf, draw(&[line(40.0, long), ink(100.0)])?);
        Ok(())
    }

    #[test]
    fn a_long_page_is_cut_where_nothing_is_written() -> anyhow::Result<()> {
        // Lines all the way down, with one empty strip on the way.
        let marks: Vec<Mark> = (0..100)
            .map(|i| i as f32 * 14.0)
            .filter(|y| !(600.0..640.0).contains(y))
            .map(|y| line(y, &format!("line {y}")))
            .collect();
        let parts = cuts(&marks, 0.0, 1410.0, HEIGHT);
        assert_eq!(parts.len(), 2);
        assert!((600.0..645.0).contains(&parts[0].1), "{parts:?}");
        let pages = texts(&draw(&marks)?);
        assert_eq!(pages.len(), 2);
        assert_eq!(pages.join("").matches("line").count(), marks.len());
        Ok(())
    }

    #[test]
    fn knows_the_size_of_a_jpeg() {
        let file = [
            0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xc4, 0, 3, 9, 0xff, 0xc0, 0, 17, 8, 1, 0, 2,
            0, 3,
        ];
        assert_eq!(jpeg_size(&file), Some((512, 256, 3)));
        assert_eq!(jpeg_size(&file[..12]), None);
        assert!(Picture::load(b"BM not a picture".to_vec()).is_none());
    }
}
