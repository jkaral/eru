//! Headings side by side, with the text of each one below it. A PDF prints the headings first and
//! then the texts, so "Ions Charge" would stand above two texts that belong to one of them each.

use std::ops::Range;

use super::fractions::{Bar, Sign};
use super::tables::Post;

/// Signs that stand on one line behind each other, without a wide gap.
struct Piece {
    at: Range<usize>,
    from: f64,
    to: f64,
    y: f64,
    size: f64,
}

/// A heading and the text below it, with an empty line between them or not.
pub struct Part {
    pub heading: Range<usize>,
    pub text: Range<usize>,
    pub is_apart: bool,
}

/// The rows of headings on the page, in order.
pub fn find(text: &str, signs: &[Sign], bars: &[Bar], posts: &[Post]) -> Vec<Vec<Part>> {
    let pieces = pieces(signs);
    let (mut rows, mut i) = (vec![], 0);
    while i < pieces.len() {
        let on_row = pieces[i..].windows(2).take_while(|p| is_beside(p));
        let many = on_row.count() + 1;
        let row = (many > 1)
            .then(|| row(text, &pieces[i..], many, bars, posts))
            .flatten();
        if let Some((parts, used)) = row {
            rows.push(parts);
            i += used;
        } else {
            i += many;
        }
    }
    rows
}

fn pieces(signs: &[Sign]) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = vec![];
    for sign in signs {
        if let Some(last) = pieces.last_mut() {
            let (gap, up) = (sign.from - last.to, (sign.y - last.y).abs());
            if up < last.size * 0.6 && (-last.size..last.size * 1.5).contains(&gap) {
                last.at.end = sign.at.end;
                last.to = last.to.max(sign.to);
                last.size = last.size.max(sign.size);
                continue;
            }
        }
        pieces.push(Piece {
            at: sign.at.clone(),
            from: sign.from,
            to: sign.to,
            y: sign.y,
            size: sign.size,
        });
    }
    pieces
}

/// Do these two stand on one line, the second one further to the right?
fn is_beside(two: &[Piece]) -> bool {
    (two[0].y - two[1].y).abs() < two[0].size * 0.3 && two[1].from > two[0].to
}

/// The first `many` pieces as headings, when each has its own text below it, and how many pieces
/// belong to all of them.
fn row(
    text: &str,
    pieces: &[Piece],
    many: usize,
    bars: &[Bar],
    posts: &[Post],
) -> Option<(Vec<Part>, usize)> {
    let (heads, rest) = pieces.split_at(many);
    if !heads.iter().all(|h| is_heading(&text[h.at.clone()])) {
        return None;
    }
    let mut blocks: Vec<&[Piece]> = vec![];
    let mut start = 0;
    for _ in 0..many {
        let first = rest.get(start)?;
        let inside = rest[start..].windows(2).take_while(|two| {
            let down = two[0].y - two[1].y;
            let left = two[1].from > first.from - first.size * 2.5;
            left && (first.size * 0.5..first.size * 4.).contains(&down)
        });
        let end = start + 1 + inside.count();
        blocks.push(&rest[start..end]);
        start = end;
    }
    let right = |block: &[Piece]| block.iter().map(|p| p.to).fold(0., f64::max);
    let left = |block: &[Piece]| block.iter().map(|p| p.from).fold(f64::INFINITY, f64::min);
    let (top, size) = (blocks[0][0].y, blocks[0][0].size);
    let fits = heads.iter().zip(&blocks).all(|(head, block)| {
        let (from, to) = (left(block), right(block));
        // The points of a list stand further in.
        let on_left = (-0.6..3.5).contains(&((from - head.from) / size));
        let inside = head.from > from - size && head.to < to + size;
        let down = head.y - block[0].y;
        (on_left || inside)
            && (block[0].y - top).abs() < size
            && (size * 0.8..size * 5.).contains(&down)
    });
    let apart = blocks.windows(2).all(|two| right(two[0]) < left(two[1]))
        && heads[1..]
            .iter()
            .zip(&blocks)
            .all(|(next, block)| right(block) < next.from);
    if !fits || !apart {
        return None;
    }
    // Headings as large as the text can also be the first row of a table, or any other one.
    let is_larger = heads.iter().all(|h| h.size > size * 1.05);
    let is_long = blocks.iter().all(|b| b.len() > 1);
    let goes_on = rest[start..].windows(many).next().is_some_and(|next| {
        next.windows(2).all(is_beside)
            && next
                .iter()
                .zip(heads)
                .all(|(n, h)| (n.from - h.from).abs() < size * 0.6)
    });
    if !is_larger && (!is_long || goes_on) {
        return None;
    }
    let bottom = blocks.iter().flat_map(|b| b.iter()).map(|p| p.y);
    let bottom = bottom.fold(f64::INFINITY, f64::min);
    let above = heads[0].y + heads[0].size;
    let (from, to) = (heads[0].from - size, right(blocks[many - 1]) + size);
    let in_table = posts
        .iter()
        .any(|p| (from..to).contains(&p.x) && p.from < above && p.to > bottom)
        || bars.iter().any(|b| {
            let crosses = |h: &Piece| b.from < h.from - size * 0.2 && b.to > h.from;
            (bottom..heads[0].y).contains(&b.y) && heads[1..].iter().any(crosses)
        });
    if in_table {
        return None;
    }
    let whole = |p: &[Piece]| p[0].at.start..p[p.len() - 1].at.end;
    let parts: Vec<Part> = heads
        .iter()
        .zip(&blocks)
        .map(|(head, block)| Part {
            heading: head.at.clone(),
            text: whole(block),
            is_apart: head.y - block[0].y > size * 1.5,
        })
        .collect();
    // Nothing may get lost, such as letters that are written sideways.
    let all = parts.iter().map(|p| &p.heading);
    let all: Vec<_> = all.chain(parts.iter().map(|p| &p.text)).collect();
    let is_all = all
        .windows(2)
        .all(|two| text[two[0].end..two[1].start].trim().is_empty());
    is_all.then_some((parts, many + start))
}

fn is_heading(words: &str) -> bool {
    words.starts_with(|c: char| c.is_alphanumeric() && !c.is_lowercase())
        && words.split_whitespace().count() <= 8
        && words.chars().filter(|c| c.is_alphabetic()).count() >= 2
        && !words.ends_with(['.', ',', ';', '-', '–'])
}
