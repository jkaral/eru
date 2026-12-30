//! What stands above and below a sum, a product, an integral or "lim". A PDF has "n", "∑" and "i=1"
//! on three lines. This writes "∑_(i=1)^n", the way eru writes the formulas of Word.

use super::fractions::{AXIS, Bar, Side, Sign};

pub fn has_limits(c: char) -> bool {
    matches!(c, '∑' | '∏' | '∐' | '∫' | '∬' | '∮' | '⋃' | '⋂')
}

/// Is there anything in this text that can have them?
pub fn may_have(text: &str) -> bool {
    text.contains(has_limits) || WORDS.iter().any(|w| text.contains(w))
}

const WORDS: [&str; 5] = ["lim", "max", "min", "sup", "inf"];

/// Put each of them in one piece.
pub fn find(text: &str, signs: &mut Vec<Sign>, bars: &[Bar]) {
    let mut i = 0;
    while i < signs.len() {
        if let Some((range, found)) = limits(text, signs, bars, i) {
            i = range.start;
            signs.splice(range, [found]);
        }
        i += 1;
    }
}

/// The sign with what belongs to it, and which signs that were.
fn limits(
    text: &str,
    signs: &[Sign],
    bars: &[Bar],
    at: usize,
) -> Option<(std::ops::Range<usize>, Sign)> {
    let read = |s: &Sign| text.get(s.at.clone()).unwrap_or("");
    let sign = &signs[at];
    let is_sign = read(sign).chars().all(has_limits);
    let is_letter = |s: &Sign| read(s).chars().all(char::is_alphabetic) && s.y == sign.y;
    let end = if is_sign {
        at + 1
    } else {
        let word: String = signs.get(at..at + 3)?.iter().map(read).collect();
        // Not in "limit" or "minimum".
        let begins = !at.checked_sub(1).is_some_and(|i| is_letter(&signs[i]));
        let ends = !signs.get(at + 3).is_some_and(is_letter);
        (begins && ends && WORDS.contains(&word.as_str())).then_some(at + 3)?
    };
    let (from, to) = (sign.from, signs[end - 1].to);
    let size = sign.size;
    let small = |s: &Sign| s.size < size * 0.9 && s.text.is_none();
    let belongs = |s: &Side| {
        let in_middle = ((s.from + s.to) - (from + to)).abs() < size * 0.9;
        let beside = is_sign && (-0.6..0.35).contains(&((s.from - to) / size));
        in_middle || beside
    };
    let near = |s: &Side| (s.y - sign.y).abs() < size * 2.6;
    let row = |from: usize, to: usize| {
        let row: Vec<&Sign> = signs[from..to].iter().collect();
        Side::of(text, signs, &row).filter(|s| belongs(s) && near(s))
    };
    // LaTeX prints what stands above first.
    let mut first = at;
    while let Some(before) = first.checked_sub(1).map(|i| &signs[i])
        && small(before)
        && (first == at || is_next(before, &signs[first]))
    {
        first -= 1;
    }
    let before = (first < at).then(|| row(first, at)).flatten();
    let before = before.filter(|s| s.y > sign.y);
    let mut rows = vec![];
    let mut last = end;
    while rows.len() < 2 && signs.get(last).is_some_and(small) {
        let mut next = last + 1;
        while signs.get(next).is_some_and(small) && is_next(&signs[next - 1], &signs[next]) {
            next += 1;
        }
        let Some(row) = row(last, next) else {
            break;
        };
        rows.push(row);
        last = next;
    }
    let first = if before.is_some() { first } else { at };
    rows.extend(before);
    // The line of what comes behind it says which is above.
    let line = signs
        .get(last)
        .filter(|s| s.size > size * 0.9 && s.from > from);
    let line = match line {
        _ if !is_sign => Some(sign.y),
        // The numbers above a bar stand higher than the line of their fraction.
        Some(s) => bars
            .iter()
            .find(|b| b.from <= s.from && s.to <= b.to && (0. ..size).contains(&(s.y - b.y)))
            .map_or(Some(s.y), |b| Some(b.y - size * AXIS)),
        None => None,
    };
    let (above, below) = match rows.as_slice() {
        [one] if one.y > line? => (Some(one), None),
        [one] => (None, Some(one)),
        [one, other] if one.y > other.y => (Some(one), Some(other)),
        [one, other] => (Some(other), Some(one)),
        _ => return None,
    };
    let mut out: String = signs[at..end].iter().map(read).collect();
    for (mark, side) in [('_', below), ('^', above)] {
        if let Some(side) = side {
            out.push(mark);
            out += &match side.text.chars().count() {
                1 => side.text.clone(),
                _ => format!("({})", side.text),
            };
        }
    }
    let found = Sign {
        at: signs[first].at.start..signs[last - 1].at.end,
        from: rows.iter().map(|s| s.from).fold(from, f64::min),
        to: rows.iter().map(|s| s.to).fold(to, f64::max),
        y: line.unwrap_or(sign.y),
        size,
        text: Some(out),
    };
    Some((first..last, found))
}

/// Do two small signs stand next to each other?
fn is_next(one: &Sign, other: &Sign) -> bool {
    let gap = other.from - one.to;
    let size = one.size.max(other.size);
    (-size * 0.3..size * 0.9).contains(&gap) && (one.y - other.y).abs() < size * 0.7
}

#[cfg(test)]
mod tests {
    use super::super::fractions;
    use super::*;

    /// Print these words in this order, each with its place and size.
    fn printed(words: &[(f64, f64, f64, &str)]) -> Vec<String> {
        let (mut text, mut signs) = (String::new(), vec![]);
        for (x, y, size, word) in words {
            for (i, c) in word.chars().enumerate() {
                let at = text.len()..text.len() + c.len_utf8();
                text.push(c);
                let place = (x + i as f64 * size / 2., *y);
                signs.push(Sign::new(at, place, size / 2., *size));
            }
            text.push('\n');
        }
        let found = fractions::find(&text, signs, vec![]);
        found.into_iter().map(|f| f.text).collect()
    }

    #[test]
    fn a_sum_has_what_stands_above_and_below_it() {
        // LaTeX hangs the sign from the top, and prints what is above it first.
        let latex = [
            (6., 110., 6., "n"),
            (5., 107., 10., "∑"),
            (3., 86., 6., "i=1"),
            (14., 100., 10., "ai"),
        ];
        assert_eq!(printed(&latex), ["∑_(i=1)^n"]);
        let typst = [
            (5., 98., 10., "∑"),
            (6., 111., 6., "n"),
            (3., 88., 6., "i=1"),
            (14., 100., 10., "a"),
        ];
        assert_eq!(printed(&typst), ["∑_(i=1)^n"]);
        let beside = [
            (5., 107., 10., "∫"),
            (10., 105., 6., "1"),
            (10., 97., 6., "0"),
            (14., 100., 10., "f"),
        ];
        assert_eq!(printed(&beside), ["∫_0^1"]);
        let one = [
            (5., 107., 10., "∑"),
            (6., 88., 6., "k"),
            (14., 100., 10., "a"),
        ];
        assert_eq!(printed(&one), ["∑_k"]);
        assert!(printed(&[(5., 100., 10., "∑a")]).is_empty());
    }

    #[test]
    fn a_limit_has_what_it_goes_to() {
        let lim = |word| {
            printed(&[
                (0., 100., 10., word),
                (3., 93., 6., "x→0"),
                (20., 100., 10., "f"),
            ])
        };
        assert_eq!(lim("lim"), ["lim_(x→0)"]);
        assert!(lim("limit").is_empty() && lim("slim").is_empty());
    }
}
