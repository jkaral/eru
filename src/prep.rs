//! Making the job of the built-in reader and Ollama smaller: trimming blank paper off a page image before it
//! is read, and noticing when the model has started to repeat itself.
//!
//! Reading time grows with the size of the image and the length of the answer, so both matter
//! more than any other setting.

use std::ops::Range;

use anyhow::{Result, bail};

/// How big a picture a model gets.
#[derive(Clone, Copy)]
pub struct Size {
    /// Pixels across the short side of a full page.
    pub short_side: f32,
    /// The most image tokens (of 32x32 pixels), for very long pages.
    pub max_tokens: u32,
}

/// For Qwen3-VL. Smaller is faster, but cursive writing starts to be misread at about 740.
pub const QWEN_SIZE: Size = Size {
    short_side: 864.0,
    max_tokens: 1280,
};
/// How much a pixel must differ from the paper (in any color channel) to count as ink.
/// Pale ruled lines, grids and dots stay below this.
const INK: u8 = 64;
/// Blank pixels kept around the writing. A page is never cut narrower than this many of them.
const MARGIN: usize = 30;
const MIN_WIDTH: usize = 400;
/// Blank rows there must be between old lines and new ones to read the new ones by themselves.
const GAP: usize = 6;
/// The widest a printed margin line can be, in pixels.
const MARGIN_LINE: usize = 8;

/// An RGB image, 3 bytes per pixel.
pub struct Rgb {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

/// Decode a page image, cut the blank paper around the writing, and shrink it.
/// `None` means the page is blank.
pub fn prepare(png: &[u8], size: Size) -> Result<Option<Rgb>> {
    let page = decode(png)?;
    let Some((rows, columns)) = ink_box(&page) else {
        return Ok(None);
    };
    // The scale comes from the whole page, so cropping never changes how big the writing is.
    let short = page.width.min(page.height) as f32;
    let (width, height) = (columns.len(), rows.len());
    let max_pixels = size.max_tokens as f32 * 1024.0;
    let scale = (size.short_side / short)
        .min((max_pixels / (width * height) as f32).sqrt())
        .min(1.0);
    let cropped = Rgb {
        width,
        height,
        data: rows
            .flat_map(|y| {
                let row = y * page.width;
                &page.data[(row + columns.start) * 3..(row + columns.end) * 3]
            })
            .copied()
            .collect(),
    };
    Ok(Some(shrink(&cropped, scale)))
}

/// AI apps refuse answers over about 1 MB, and pictures grow by a third on the way there.
pub const MAX_ANSWER_IMAGE: usize = 600_000;

/// A page picture of at most about `max` bytes to send to an AI app.
pub fn for_assistant(png: Vec<u8>, max: usize) -> Result<Vec<u8>> {
    if png.len() <= max {
        return Ok(png);
    }
    let page = decode(&png)?;
    // It may only be packed quickly (`encode_quick`).
    let out = encode(&page)?;
    if out.len() <= max {
        return Ok(out);
    }
    let mut scale = 0.75;
    loop {
        let small = shrink(&page, scale);
        let out = encode(&small)?;
        if out.len() <= max || scale < 0.2 {
            return Ok(out);
        }
        scale *= 0.75;
    }
}

pub fn encode(img: &Rgb) -> Result<Vec<u8>> {
    pack(img, png::Compression::default())
}

/// About nine times as fast, for a file that is 40 to 50% bigger.
pub fn encode_quick(img: &Rgb) -> Result<Vec<u8>> {
    pack(img, png::Compression::Fast)
}

fn pack(img: &Rgb, compression: png::Compression) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut encoder = png::Encoder::new(&mut out, img.width as u32, img.height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(compression);
    encoder.write_header()?.write_image_data(&img.data)?;
    Ok(out)
}

pub fn decode(bytes: &[u8]) -> Result<Rgb> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let Some(size) = reader.output_buffer_size() else {
        bail!("page image is too large");
    };
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf)?;
    buf.truncate(info.buffer_size());
    let data = match info.color_type {
        png::ColorType::Rgb => buf,
        png::ColorType::Rgba => buf
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&v| [v; 3]).collect(),
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0]; 3])
            .collect(),
        png::ColorType::Indexed => bail!("unexpected image format"),
    };
    Ok(Rgb {
        width: info.width as usize,
        height: info.height as usize,
        data,
    })
}

/// The written part of a page: everything from the top to its last ink.
#[derive(Debug, PartialEq)]
pub struct Written {
    pub width: usize,
    /// How high the whole picture is.
    pub height: usize,
    /// How far down the writing goes.
    pub rows: usize,
    /// A fingerprint of those rows.
    pub pixels: String,
}

/// Where the writing on a page ends. `None` means the page is blank.
pub fn written(png: &[u8]) -> Result<Option<Written>> {
    let page = decode(png)?;
    Ok(last_ink(&page).map(|last| Written {
        width: page.width,
        height: page.height,
        rows: last + 1,
        pixels: fingerprint(&page, last + 1),
    }))
}

fn fingerprint(page: &Rgb, rows: usize) -> String {
    let data = &page.data[..rows * page.width * 3];
    blake3::hash(data).to_hex().to_string()
}

/// If this is the same page with more writing below, the page with only that writing on it. It keeps
/// its size, because that decides how big the writing is for the reader.
pub fn below(png: &[u8], before: &Written) -> Result<Option<Vec<u8>>> {
    let mut page = decode(png)?;
    let rows = before.rows;
    if (page.width, page.height) != (before.width, before.height)
        || rows + GAP >= page.height
        || fingerprint(&page, rows) != before.pixels
        || last_ink(&page).is_none_or(|last| last < rows)
    {
        return Ok(None);
    }
    let row = page.width * 3;
    // Writing that touches the old lines, or stands beside them, only makes sense together with them.
    let gap = Rgb {
        width: page.width,
        height: GAP,
        data: page.data[rows * row..(rows + GAP) * row].to_vec(),
    };
    if last_ink(&gap).is_some() {
        return Ok(None);
    }
    let paper = gap.data[..row].to_vec();
    for old in page.data[..rows * row].chunks_exact_mut(row) {
        old.copy_from_slice(&paper);
    }
    Ok(Some(encode(&page)?))
}

/// The last row with writing on it.
fn last_ink(page: &Rgb) -> Option<usize> {
    let (rows, _) = ink(page)?;
    Some(rows.end - 1)
}

/// The rows and columns from the first to the last ink on the page, with a margin.
fn ink_box(img: &Rgb) -> Option<(Range<usize>, Range<usize>)> {
    let (rows, columns) = ink(img)?;
    let left = columns.start.saturating_sub(MARGIN);
    let right = (columns.end + MARGIN).max(left + MIN_WIDTH).min(img.width);
    Some((
        rows.start.saturating_sub(MARGIN)..(rows.end + MARGIN).min(img.height),
        left.min(right.saturating_sub(MIN_WIDTH))..right,
    ))
}

/// The same without a margin.
fn ink(img: &Rgb) -> Option<(Range<usize>, Range<usize>)> {
    let mut row_ink = vec![vec![]; img.height];
    let mut column_ink = vec![0usize; img.width];
    for (y, row) in img.data.chunks_exact(img.width * 3).enumerate() {
        // Compare with the row's most typical color: that is the paper, or a ruled line
        // running across it.
        let paper = [0, 1, 2].map(|c| median(row.iter().skip(c).step_by(3)));
        for (x, px) in row.as_chunks::<3>().0.iter().enumerate() {
            if (0..3).any(|c| px[c].abs_diff(paper[c]) > INK) {
                row_ink[y].push(x);
                column_ink[x] += 1;
            }
        }
    }
    // A thin line inked nearly all the way down is a printed margin line, not writing.
    // Anything wider is a picture or a dark area, and counts.
    let mut margin_line = vec![false; img.width];
    let mut x = 0;
    while x < img.width {
        let from = x;
        while x < img.width && column_ink[x] * 10 > img.height * 8 {
            x += 1;
        }
        if x - from <= MARGIN_LINE {
            margin_line[from..x].fill(true);
        }
        x += 1;
    }
    let written = |row: &Vec<usize>| row.iter().any(|&x| !margin_line[x]);
    let first = row_ink.iter().position(written)?;
    let last = row_ink.iter().rposition(written)?;
    let column = |x: &usize| column_ink[*x] > 0 && !margin_line[*x];
    let left = (0..img.width).find(column)?;
    let right = (0..img.width).rev().find(column)?;
    Some((first..last + 1, left..right + 1))
}

fn median<'a>(values: impl Iterator<Item = &'a u8>) -> u8 {
    let mut counts = [0usize; 256];
    let mut total = 0;
    for &v in values {
        counts[v as usize] += 1;
        total += 1;
    }
    let mut seen = 0;
    for (v, n) in counts.iter().enumerate() {
        seen += n;
        if seen * 2 >= total {
            return v as u8;
        }
    }
    255
}

/// Shrink by averaging, which keeps thin pen strokes visible.
fn shrink(img: &Rgb, scale: f32) -> Rgb {
    let width = ((img.width as f32 * scale).round() as usize).max(1);
    let height = ((img.height as f32 * scale).round() as usize).max(1);
    let mut data = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        let y0 = y * img.height / height;
        let y1 = ((y + 1) * img.height).div_ceil(height);
        for x in 0..width {
            let x0 = x * img.width / width;
            let x1 = ((x + 1) * img.width).div_ceil(width);
            let mut sum = [0usize; 3];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = (sy * img.width + sx) * 3;
                    for (total, &v) in sum.iter_mut().zip(&img.data[i..i + 3]) {
                        *total += v as usize;
                    }
                }
            }
            let n = (y1 - y0) * (x1 - x0);
            data.extend(sum.map(|s| (s / n) as u8));
        }
    }
    Rgb {
        width,
        height,
        data,
    }
}

/// If the last lines of `text` stand earlier in it too, in the same order, the model tells the page
/// again. Returns where that starts. Short lines don't count: working in steps repeats those.
pub fn told_again(text: &str) -> Option<usize> {
    let mut lines = vec![];
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if !line.trim().is_empty() {
            lines.push((at, line.trim()));
        }
        at += line.len();
    }
    let (before, last) = lines.split_at_checked(lines.len().checked_sub(4)?)?;
    let same = |a: &[(usize, &str)]| a.iter().zip(last).all(|(a, b)| a.1 == b.1);
    let length = |line: &str| line.chars().filter(|c| c.is_alphanumeric()).count();
    let real = last.iter().all(|l| length(l.1) >= 3)
        && last.iter().map(|l| length(l.1)).sum::<usize>() >= 40;
    (real && before.windows(4).any(same)).then_some(last[0].0)
}

/// If `text` ends in the same stretch over and over, the model is looping. Returns the second
/// copy: from where it starts, the text can be cut off.
///
/// Notes repeat things too: a maths page can have the same fraction on several lines, and a
/// worksheet has long blanks. So it takes many copies, right after each other.
pub fn first_repeat(text: &str) -> Option<Range<usize>> {
    let b = text.as_bytes();
    for size in 1..=b.len() / 4 {
        // How much of the end equals what stands `size` bytes before it.
        let same = (0..b.len() - size)
            .take_while(|i| b[b.len() - 1 - i] == b[b.len() - 1 - i - size])
            .count();
        let length = same + size;
        let lines = b[b.len() - size..].contains(&b'\n');
        let looping = match length / size {
            ..4 => false,
            4..8 => lines && length >= 200,
            _ => lines || length >= 400,
        };
        if looping {
            let start = (b.len() - same..b.len()).find(|&i| text.is_char_boundary(i))?;
            return Some(start..start + size);
        }
    }
    None
}

/// Drop what the model adds after the last real line: "[?]" for empty lines, empty diagrams.
pub fn trim_filler(text: &str) -> &str {
    let mut text = text.trim();
    loop {
        let last = text.lines().last().unwrap_or("");
        let rest = last.trim().trim_start_matches("[Diagram");
        let filler = last.contains('[') && !rest.chars().any(|c| c.is_alphanumeric());
        if text.is_empty() || !(filler || is_remark(last)) {
            return text;
        }
        text = text[..text.len() - last.len()].trim_end();
    }
}

/// "Note: The handwritten annotations have been transcribed as accurately as possible, preserving
/// the original document." The model says this about its own work. It isn't on the page.
fn is_remark(line: &str) -> bool {
    // Notes have lines that begin with "Note:" too, so one of these alone isn't enough.
    const ABOUT_READING: [&str; 8] = [
        "handwritten",
        "handwriting",
        "transcribed",
        "as accurately as possible",
        "the original document",
        "the original image",
        "latex",
        "placeholders",
    ];
    let line = line.replace("[?]", "").to_lowercase();
    let line = line.trim_start_matches(|c: char| !c.is_alphanumeric());
    line.starts_with("note")
        && line[4..].starts_with([':', '*'])
        && ABOUT_READING.iter().filter(|w| line.contains(**w)).count() > 1
}

/// Put "[?]" after the words the model wasn't sure of, so nobody takes a guess for the notes.
/// `unsure` are the parts of `text` it hesitated over. Formulas get one mark, behind them, so
/// they can still be drawn. HTML tags and descriptions of drawings get none.
pub fn mark_unsure(text: &str, unsure: &[Range<usize>]) -> String {
    let quiet = quiet_parts(text);
    let mut marks: Vec<usize> = unsure
        .iter()
        .filter_map(|r| {
            let (at, last) = text
                .get(r.clone())?
                .char_indices()
                .rfind(|(_, c)| c.is_alphanumeric())?;
            let at = r.start + at;
            if let Some((part, mark)) = quiet.iter().find(|(part, _)| part.contains(&at)) {
                return mark.then_some(part.end);
            }
            // The rest of the word. "3.4" and "wasn't" are one word, "notes. Then" isn't.
            let mut end = at + last.len_utf8();
            let mut rest = text[end..].chars().peekable();
            while let Some(c) = rest.next() {
                let joins = "'’.,".contains(c) && rest.peek().is_some_and(|n| n.is_alphanumeric());
                if !c.is_alphanumeric() && !joins {
                    break;
                }
                end += c.len_utf8();
            }
            Some(end)
        })
        .collect();
    marks.sort_unstable();
    marks.dedup();
    let mut out = String::with_capacity(text.len() + marks.len() * 3);
    let mut from = 0;
    for at in marks {
        out.push_str(&text[from..at]);
        out.push_str("[?]");
        from = at;
    }
    out + &text[from..]
}

/// Where a mark would break something: formulas (true: put it behind them), and HTML tags and
/// descriptions of drawings (false: no mark).
fn quiet_parts(text: &str) -> Vec<(Range<usize>, bool)> {
    let mut parts = vec![];
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let rest = &text[i..];
        let line = rest.split('\n').next().unwrap_or(rest);
        let found = if let Some(formula) = rest.strip_prefix("$$") {
            formula.find("$$").map(|n| (n + 4, true))
        } else if c == '$' && !line[1..].starts_with(' ') {
            // "$20 and $30" is money: a formula doesn't end in a space.
            line[1..]
                .find('$')
                .filter(|&n| n > 0 && !line[1..=n].ends_with(' '))
                .map(|n| (n + 2, true))
        } else if rest.starts_with("![") || rest.starts_with("[Diagram") {
            Some((line.rfind(']').map_or(line.len(), |n| n + 1), false))
        } else if c == '<' && line[1..].starts_with(|c: char| c == '/' || c.is_ascii_alphabetic()) {
            line.find('>').map(|n| (n + 1, false))
        } else {
            None
        };
        i += match found {
            Some((length, mark)) => {
                parts.push((i..i + length, mark));
                length
            }
            None => c.len_utf8(),
        };
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Marks the given words of a text.
    fn marked(text: &str, words: &[&str]) -> String {
        let at = |w: &&str| text.find(w).map(|i| i..i + w.len()).unwrap();
        mark_unsure(text, &words.iter().map(at).collect::<Vec<_>>())
    }

    #[test]
    fn marks_words_the_reader_was_unsure_of() {
        assert_eq!(
            marked("A leaf was seen.\nThen 3.45 m", &[" le", "se", "3"]),
            "A leaf[?] was seen[?].\nThen 3.45[?] m"
        );
        // Two halves of one word, a word that isn't English, and punctuation.
        assert_eq!(
            marked("the été’s end.", &["ét", "é’", "."]),
            "the été’s[?] end."
        );
        assert_eq!(marked("all sure", &[]), "all sure");
    }

    #[test]
    fn marks_leave_formulas_and_tags_whole() {
        assert_eq!(
            marked(r"so $\frac{12}{7}$ and $x$", &["12", "7"]),
            r"so $\frac{12}{7}$[?] and $x$"
        );
        assert_eq!(marked("$$\na = 4\n$$\nb", &["4"]), "$$\na = 4\n$$[?]\nb");
        assert_eq!(marked("$20 or $30 each", &["20"]), "$20[?] or $30 each");
        assert_eq!(marked("<td>oak</td>", &["td", "oak"]), "<td>oak[?]</td>");
        assert_eq!(marked("![a tree] x", &["tree", "x"]), "![a tree] x[?]");
        assert_eq!(marked("5 < b and $", &["b"]), "5 < b[?] and $");
    }

    /// A white page with pale ruled lines, a margin line, and ink on the given rows.
    fn page(ink: std::ops::Range<usize>) -> Vec<u8> {
        let (w, h) = (1400, 1980);
        let mut data = vec![255u8; w * h * 3];
        let mut set = |x: usize, y: usize, c: [u8; 3]| {
            data[(y * w + x) * 3..][..3].copy_from_slice(&c);
        };
        for y in (0..h).step_by(50) {
            (0..w).for_each(|x| set(x, y, [200, 215, 235]));
        }
        (0..h).for_each(|y| set(100, y, [220, 60, 60]));
        for y in ink {
            (300..500).for_each(|x| set(x, y, [20, 30, 90]));
        }
        let mut out = vec![];
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.write_header().unwrap().write_image_data(&data).unwrap();
        out
    }

    #[test]
    fn shrinks_pictures_that_are_too_big_to_send() {
        let (w, h) = (1200usize, 1200usize);
        let mut x = 1u32;
        let noise: Vec<u8> = (0..w * h * 3)
            .map(|_| {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                (x >> 24) as u8
            })
            .collect();
        let mut png = vec![];
        let mut enc = png::Encoder::new(&mut png, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.write_header()
            .unwrap()
            .write_image_data(&noise)
            .unwrap();
        let small = for_assistant(png, MAX_ANSWER_IMAGE).unwrap();
        assert!(small.len() <= MAX_ANSWER_IMAGE);
        assert!(decode(&small).unwrap().width > 200);
        assert_eq!(
            for_assistant(page(100..110), MAX_ANSWER_IMAGE).unwrap(),
            page(100..110)
        );
    }

    #[test]
    fn blank_ruled_page_is_skipped() {
        assert!(prepare(&page(0..0), QWEN_SIZE).unwrap().is_none());
    }

    #[test]
    fn crops_blank_paper_and_keeps_the_scale() {
        let img = prepare(&page(400..800), QWEN_SIZE).unwrap().unwrap();
        // The writing is 200 wide, which is less than the narrowest cut (400), at 864/1400.
        assert_eq!(img.width, 247);
        // 400 inked rows and two margins, at 864/1400.
        assert_eq!(img.height, 284);
        assert_eq!(img.data.len(), img.width * img.height * 3);
    }

    #[test]
    fn a_full_page_stays_within_the_budget() {
        let size = Size {
            max_tokens: 200,
            ..QWEN_SIZE
        };
        let img = prepare(&page(0..1980), size).unwrap().unwrap();
        assert!(img.width * img.height <= 201 * 1024, "{}", img.height);
        let img = prepare(&page(0..1980), QWEN_SIZE).unwrap().unwrap();
        assert_eq!((img.width, img.height), (247, 1222));
    }

    #[test]
    fn finds_the_lines_that_were_added_below() -> Result<()> {
        // White paper with lines of ink on these rows.
        let page = |lines: &[usize]| {
            let (width, height) = (60, 200);
            let mut data = vec![255; width * height * 3];
            for &y in lines {
                data[(y * width + 5) * 3..(y * width + 50) * 3].fill(0);
            }
            encode(&Rgb {
                width,
                height,
                data,
            })
        };
        let before = written(&page(&[20, 40])?)?.unwrap();
        assert_eq!(before.rows, 41);
        assert_eq!(below(&page(&[20, 40, 90])?, &before)?, Some(page(&[90])?));
        for other in [
            &[20, 40][..],     // nothing new
            &[20, 30, 40, 90], // also something in between
            &[40, 90],         // something is gone
            &[20, 40, 43],     // too close to tell apart
            &[],
        ] {
            assert_eq!(below(&page(other)?, &before)?, None, "{other:?}");
        }
        assert_eq!(written(&page(&[])?)?, None);
        Ok(())
    }

    #[test]
    fn notices_when_the_page_is_told_again() {
        let half = "50 g of benzene\n1 mol is 78 g\nit takes 7.5 mol of oxygen\nso 154 g of it\n\n";
        let once = format!("Limiting reagent\n{half}");
        assert_eq!(told_again(&once), None);
        let twice = format!("{once}Answer\n{half}");
        assert_eq!(
            told_again(&twice).map(|i| &twice[..i]),
            Some(format!("{once}Answer\n").as_str())
        );
        // The same step twice, as on a real maths page.
        let step = "$$\n= \\frac{20}{29}\n$$\n\n";
        assert_eq!(told_again(&step.repeat(2)), None);
    }

    #[test]
    fn notices_loops_but_not_normal_repeats() {
        let notes = "Causes of the war\nGermany invaded Belgium\nBritain entered the war\n";
        assert_eq!(first_repeat(notes), None);
        let looping = format!("Unit 1\n{}", notes.repeat(5));
        assert_eq!(
            first_repeat(&looping).map(|r| looping[..r.start].trim()),
            Some(format!("Unit 1\n{notes}").trim())
        );
        // A real maths page: the same step on three lines, between lines of dollar signs.
        let step = "$$\n= \\frac{20}{29}\n$$\n\n";
        assert_eq!(first_repeat(&format!("tan 2x\n{}", step.repeat(3))), None);
        assert_eq!(first_repeat(&format!("Name: {}", "_".repeat(80))), None);
        assert!(first_repeat(&"a, ".repeat(200)).is_some());
        assert_eq!(first_repeat("if a {\n}\nif b {\n}\n}\n}\n"), None);
        assert!(first_repeat(&"[?]\n".repeat(9)).is_some());
    }

    #[test]
    fn trims_filler_at_the_end() {
        assert_eq!(
            trim_filler("Heaps\n[?]\n[Diagram: ]\n[Diagram: [?]]\n"),
            "Heaps"
        );
        let real = "Heaps\n[Diagram: a tree with root 1]";
        assert_eq!(trim_filler(real), real);
        assert_eq!(trim_filler("int f() {\n}"), "int f() {\n}");
        assert_eq!(trim_filler("[?]"), "");
        // What it said about its own work below a real page of chemistry.
        for remark in [
            "Note: The handwritten annotations and calculations[?] have[?] been transcribed as accurately as possible, preserving the structure and content of the original document.",
            "Note: The images referenced are placeholders for the actual diagrams shown in the original image.",
            "**Note:** The handwritten annotations are preserved. The mathematical expressions are rendered using LaTeX notation as requested.",
        ] {
            assert_eq!(trim_filler(&format!("= 6.2\n\n{remark}\n")), "= 6.2");
        }
        // The student's own.
        for note in [
            "Note: the original document was lost in 1812",
            "Note: mRNA is transcribed in the nucleus, as in the image",
            "Notes: handwritten, LaTeX",
            "The handwritten letters were transcribed by monks",
        ] {
            assert_eq!(trim_filler(note), note);
        }
    }
}
