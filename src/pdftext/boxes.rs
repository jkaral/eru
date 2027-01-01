//! Boxes side by side whose titles are only bold. A PDF doesn't say which letters are bold, but the
//! line of a title ends although the next word would still fit on it.

use std::ops::Range;

use super::fractions::Sign;

/// A line of the page: where it is in the text, and its signs.
struct Line<'a> {
    at: Range<usize>,
    signs: &'a [Sign],
}

impl Line<'_> {
    fn y(&self) -> f64 {
        self.signs[0].y
    }
    fn left(&self) -> f64 {
        self.signs[0].from
    }
    fn right(&self) -> f64 {
        self.signs[self.signs.len() - 1].to
    }
}

/// Which of the places in `beside` begin a box next to another one. At each of them the text goes on
/// further to the right and further up.
pub fn begins(text: &str, signs: &[Sign], beside: &[usize]) -> Vec<usize> {
    if beside.is_empty() {
        return vec![];
    }
    let mut lines = vec![];
    let (mut start, mut rest) = (0, signs);
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        let (here, next) = rest.split_at(rest.partition_point(|s| s.at.start < end));
        rest = next;
        if !here.is_empty() {
            let at = start..end;
            lines.push(Line { at, signs: here });
        }
        start = end;
    }
    let is_box = |at: &usize| {
        let i = lines.partition_point(|l| l.at.end <= *at);
        let Some(first) = lines.get(i) else {
            return false;
        };
        let size = first.signs[0].size;
        let on_row = |l: &Line| (l.y() - first.y()).abs() < size * 0.3;
        let Some(before) = lines[..i].iter().rposition(on_row) else {
            return false;
        };
        let inside = lines[i + 1..].iter().zip(&lines[i..]);
        let inside = inside.take_while(|(l, above)| {
            let down = above.y() - l.y();
            l.left() > first.left() - size && (size * 0.5..size * 4.).contains(&down)
        });
        let end = i + 1 + inside.count();
        has_title(text, &lines[before..i]) && has_title(text, &lines[i..end])
    };
    beside.iter().copied().filter(is_box).collect()
}

/// Is the first of these lines a short one that ends before it has to?
fn has_title(text: &str, lines: &[Line]) -> bool {
    let [first, second, ..] = lines else {
        return false;
    };
    let (title, below) = (
        text[first.at.clone()].trim(),
        text[second.at.clone()].trim(),
    );
    let size = first.signs[0].size;
    // The cells in a row of a table stand on one line.
    let mut gaps = first.signs.windows(2).map(|s| s[1].from - s[0].to);
    let begins = |line: &str| {
        let line = line.trim_start_matches(|c: char| !c.is_alphanumeric());
        line.starts_with(|c: char| c.is_alphanumeric() && !c.is_lowercase())
    };
    let word = below.split_whitespace().next().unwrap_or("").len();
    let word = second
        .signs
        .iter()
        .take_while(|s| s.at.start < second.at.start + word);
    let word = word.last().map_or(0., |s| s.to) - second.left();
    let widest = lines.iter().map(Line::right).fold(0., f64::max);
    let is_apart = first.y() - second.y() > size * 1.6;
    let is_year = title.len() == 4 && title.bytes().all(|b| b.is_ascii_digit());
    begins(title)
        && begins(below)
        && title.split_whitespace().count() <= 6
        && (title.chars().filter(|c| c.is_alphabetic()).count() >= 2 || is_apart && is_year)
        && !title.ends_with(['.', ',', ';', '!', '-', '–'])
        && gaps.all(|g| g < size * 2.)
        // Further down than the next line of a text, it is a paragraph of its own.
        && (first.right() + size * 0.3 + word <= widest || is_apart)
}
