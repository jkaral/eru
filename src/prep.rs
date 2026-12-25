//! Making the job of the built-in reader and Ollama smaller: trimming blank paper off a page image before it
//! is read, and noticing when the model has started to repeat itself.
//!
//! Reading time grows with the size of the image and the length of the answer, so both matter
//! more than any other setting.

use anyhow::{Result, bail};

/// Pixels across the short side of a full page. Smaller is faster, but cursive writing
/// starts to be misread at about 740.
const SHORT_SIDE: f32 = 864.0;
/// The most pixels to keep (1280 image tokens of 32x32 pixels), for very long pages.
const MAX_PIXELS: f32 = 1280.0 * 1024.0;
/// How much a pixel must differ from the paper (in any color channel) to count as ink.
/// Pale ruled lines, grids and dots stay below this.
const INK: u8 = 64;
/// Blank pixels kept around the writing.
const MARGIN: usize = 30;
/// The widest a printed margin line can be, in pixels.
const MARGIN_LINE: usize = 8;

/// An RGB image, 3 bytes per pixel.
pub struct Rgb {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

/// Decode a page image, cut the blank paper above and below the writing, and shrink it.
/// `None` means the page is blank.
pub fn prepare(png: &[u8]) -> Result<Option<Rgb>> {
    let page = decode(png)?;
    let Some((top, bottom)) = ink_rows(&page) else {
        return Ok(None);
    };
    // The scale comes from the whole page, so cropping never changes how big the writing is.
    let short = page.width.min(page.height) as f32;
    let height = bottom - top;
    let scale = (SHORT_SIDE / short)
        .min((MAX_PIXELS / (page.width * height) as f32).sqrt())
        .min(1.0);
    let cropped = Rgb {
        width: page.width,
        height,
        data: page.data[top * page.width * 3..bottom * page.width * 3].to_vec(),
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
    let mut out = vec![];
    let mut encoder = png::Encoder::new(&mut out, img.width as u32, img.height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&img.data)?;
    Ok(out)
}

fn decode(bytes: &[u8]) -> Result<Rgb> {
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

/// The rows from the first to the last ink on the page, with a margin.
fn ink_rows(img: &Rgb) -> Option<(usize, usize)> {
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
    Some((
        first.saturating_sub(MARGIN),
        (last + 1 + MARGIN).min(img.height),
    ))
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

/// If the finished lines of `text` end in a run of lines that all appeared before, the model is
/// looping. Returns where that run starts, so it can be cut off.
///
/// Notes do repeat short things (closing braces, table cells), so a run needs some length.
pub fn repeat_start(text: &str) -> Option<usize> {
    let mut seen = std::collections::HashSet::new();
    let (mut start, mut lines, mut chars) = (0, 0, 0);
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let at = offset;
        offset += line.len();
        let line = match line.strip_suffix('\n') {
            Some(l) => l.trim(),
            None => break, // still being written
        };
        if line.is_empty() {
            continue;
        }
        if seen.insert(line) {
            (lines, chars) = (0, 0);
        } else {
            if lines == 0 {
                start = at;
            }
            lines += 1;
            chars += line.chars().count();
        }
    }
    ((lines >= 3 && chars >= 40) || lines >= 8).then_some(start)
}

/// Drop what the model adds after the last real line: "[?]" for empty lines, empty diagrams.
pub fn trim_filler(text: &str) -> &str {
    let mut text = text.trim();
    loop {
        let last = text.lines().last().unwrap_or("");
        let rest = last.trim().trim_start_matches("[Diagram");
        if text.is_empty() || !last.contains('[') || rest.chars().any(|c| c.is_alphanumeric()) {
            return text;
        }
        text = text[..text.len() - last.len()].trim_end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(prepare(&page(0..0)).unwrap().is_none());
    }

    #[test]
    fn crops_blank_paper_and_keeps_the_scale() {
        let img = prepare(&page(400..800)).unwrap().unwrap();
        assert_eq!(img.width, 864);
        // 400 inked rows and two margins, at 864/1400.
        assert_eq!(img.height, 284);
        assert_eq!(img.data.len(), img.width * img.height * 3);
    }

    #[test]
    fn a_full_page_stays_within_the_budget() {
        let img = prepare(&page(0..1980)).unwrap().unwrap();
        assert_eq!((img.width, img.height), (864, 1222));
    }

    #[test]
    fn notices_loops_but_not_normal_repeats() {
        let notes = "Causes of the war\nGermany invaded Belgium\nBritain entered the war\n";
        assert_eq!(repeat_start(notes), None);
        let looping = format!("{notes}\n{notes}");
        assert_eq!(
            repeat_start(&looping).map(|i| looping[..i].trim()),
            Some(notes.trim())
        );
        assert_eq!(repeat_start("if a {\n}\nif b {\n}\n}\n}\n"), None);
        assert!(repeat_start(&"[?]\n".repeat(9)).is_some());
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
    }
}
