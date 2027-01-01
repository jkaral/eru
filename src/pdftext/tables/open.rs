//! Tables that only have lines between their rows, or only around their first row, as in most
//! books. Their columns are where no row has any text.

use super::{Bar, Grid, NEAR, Post, Rule, Sign};

/// Columns are further apart than words, next to the size of the letters.
const APART: f64 = 1.;

/// The words on one line: how high it is, and where each piece of it begins and ends.
pub(super) struct Line {
    pub y: f64,
    pub size: f64,
    pub pieces: Vec<(f64, f64)>,
}

pub fn grids(signs: &[Sign], bars: &[Bar], posts: &[Post]) -> Vec<Grid> {
    let rules = Rule::all(bars.iter().map(|b| (b.y, b.from, b.to)).collect());
    // Each line as a whole. Some programs draw a piece for every column.
    let mut whole: Vec<(f64, f64, f64)> = vec![];
    for mut rule in rules {
        rule.parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut ends: Option<(f64, f64)> = None;
        for (from, to) in rule.parts {
            match &mut ends {
                Some(last) if from < last.1 + NEAR => last.1 = last.1.max(to),
                _ => {
                    whole.extend(ends.map(|e| (rule.at, e.0, e.1)));
                    ends = Some((from, to));
                }
            }
        }
        whole.extend(ends.map(|e| (rule.at, e.0, e.1)));
    }
    whole.reverse();
    let mut out = vec![];
    while !whole.is_empty() {
        let (_, left, right) = whole[0];
        let is_like = |l: &(f64, f64, f64)| (l.1 - left).abs() < NEAR && (l.2 - right).abs() < NEAR;
        let (same, others): (Vec<_>, Vec<_>) = whole.into_iter().partition(is_like);
        whole = others;
        let drawn: Vec<f64> = same.iter().map(|l| l.0).collect();
        let has_posts = posts.iter().any(|p| {
            (left - NEAR..right + NEAR).contains(&p.x)
                && p.to > drawn[drawn.len() - 1]
                && p.from < drawn[0]
        });
        if drawn.len() > 1 && !has_posts {
            out.extend(grid(signs, bars, drawn, (left, right)));
        }
    }
    out
}

/// The table that these lines belong to.
fn grid(signs: &[Sign], bars: &[Bar], drawn: Vec<f64>, (left, right): (f64, f64)) -> Option<Grid> {
    let inside = |s: &&Sign| s.from > left - NEAR && s.to < right + NEAR;
    let (top, foot) = (drawn[0], drawn[drawn.len() - 1]);
    let mut lines = lines(signs.iter().filter(inside));
    // Often there is no line above the first row, or below the last one.
    let first = lines.partition_point(|l| l.y >= top);
    let end = lines.partition_point(|l| l.y >= foot);
    let usual = (top - foot) / (drawn.len() - 1) as f64;
    let is_near = |far: f64, size: f64| far < usual.min(size * 4.);
    // The first row can have a few lines.
    let above = (1..=3).take_while(|n| {
        let Some(i) = first.checked_sub(*n) else {
            return false;
        };
        let next = lines.get(i + 1).filter(|_| *n > 1).map_or(top, |l| l.y);
        let size = lines[i].size;
        is_near(lines[i].y - next, if *n > 1 { size * 0.4 } else { size })
    });
    let below = lines
        .get(end)
        .filter(|l| is_near(foot - l.y, l.size) && l.pieces.len() > 1);
    let to = end + below.iter().count();
    let (from, to, columns) = (0..=above.count()).rev().find_map(|n| {
        let from = first - n;
        let found = |to: usize| Some((from, to, columns(lines.get(from..to)?)?));
        found(to).or_else(|| found(end))
    })?;
    lines.truncate(to);
    let lines = &lines[from..];
    // The parts of a fraction are on lines of their own.
    let is_fraction = |b: &&Bar| {
        let is_drawn = drawn.iter().any(|y| (y - b.y).abs() < NEAR);
        !is_drawn && b.from > left && b.to < right
    };
    let (high, low) = (lines[0].y + lines[0].size, lines[lines.len() - 1].y);
    if bars
        .iter()
        .filter(is_fraction)
        .any(|b| (low..high).contains(&b.y))
    {
        return None;
    }
    let mut ys = vec![high.max(top)];
    ys.extend(rows(lines, &drawn, &columns));
    ys.push((low - lines[lines.len() - 1].size * 0.5).min(foot));
    let long = |parts: (f64, f64)| {
        move |at: f64| Rule {
            at,
            parts: vec![parts],
        }
    };
    let mut xs = vec![left - NEAR * 2.];
    xs.extend(columns);
    xs.push(right + NEAR * 2.);
    (ys.len() > 2).then(|| Grid {
        xs: xs
            .iter()
            .copied()
            .map(long((ys[ys.len() - 1], ys[0])))
            .collect(),
        ys: ys.iter().copied().map(long((left, right))).collect(),
        drawn,
    })
}

/// From the top down.
fn lines<'a>(signs: impl Iterator<Item = &'a Sign>) -> Vec<Line> {
    let mut signs: Vec<&Sign> = signs.collect();
    signs.sort_by(|a, b| b.y.total_cmp(&a.y));
    let mut out: Vec<Line> = vec![];
    for sign in signs {
        let piece = (sign.from, sign.to);
        match out.last_mut() {
            // Small letters above and below the line belong to it.
            Some(l) if l.y - sign.y < l.size.max(sign.size) * 0.5 => {
                if sign.size > l.size {
                    (l.y, l.size) = (sign.y, sign.size);
                }
                l.pieces.push(piece);
            }
            _ => out.push(Line {
                y: sign.y,
                size: sign.size,
                pieces: vec![piece],
            }),
        }
    }
    for line in &mut out {
        line.pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
        let pieces = std::mem::take(&mut line.pieces);
        for (from, to) in pieces {
            match line.pieces.last_mut() {
                Some(last) if from < last.1 + line.size * APART => last.1 = last.1.max(to),
                _ => line.pieces.push((from, to)),
            }
        }
    }
    out
}

/// Where the columns meet, if these lines are a table.
fn columns(lines: &[Line]) -> Option<Vec<f64>> {
    let size = lines.iter().map(|l| l.size).fold(0., f64::max);
    let mut pieces: Vec<(f64, f64)> = lines.iter().flat_map(|l| l.pieces.clone()).collect();
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut ends = pieces.first()?.1;
    let mut out = vec![];
    for (from, to) in pieces {
        if from > ends + size * APART * 0.8 {
            out.push((ends + from) / 2.);
        }
        ends = ends.max(to);
    }
    // In a list, the signs in front of its points are no column.
    let starts = |l: &&Line| l.pieces.first().is_some_and(|p| p.0 < out[0]);
    let rows = || lines.iter().filter(starts);
    let is_wide = |l: &&Line| l.pieces[0].1 - l.pieces[0].0 > l.size * 1.2;
    let is_table = !out.is_empty()
        && rows().count() > 2
        && rows().filter(is_wide).count() * 2 > rows().count()
        && rows().filter(|l| l.pieces.len() > 1).count() * 4 >= rows().count() * 3
        && lines[0].pieces.len() > 1;
    is_table.then_some(out)
}

/// Where one row ends and the next one begins.
fn rows(lines: &[Line], drawn: &[f64], columns: &[f64]) -> Vec<f64> {
    let parted = |pair: &[Line]| {
        let between = |y: &&f64| (pair[1].y..pair[0].y).contains(y);
        drawn.iter().find(between).copied()
    };
    let pairs = || lines.windows(2);
    let rules = pairs().filter(|p| parted(p).is_some()).count();
    // With lines between most rows, every row has them.
    let all = rules * 2 > pairs().count();
    pairs()
        .filter_map(|pair| {
            let starts = pair[1].pieces[0].0 < columns[0] && pair[1].pieces.len() > 1;
            let middle = (pair[0].y + pair[1].y + pair[1].size) / 2.;
            parted(pair).or((starts && !all).then_some(middle))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::find;
    use super::*;

    /// A page with these words at `(x, y)`, letters 5 wide and 10 high, and lines from 0 to 300.
    fn page(words: &[(f64, f64, &str)], ys: &[f64]) -> Option<String> {
        let (mut text, mut signs) = (String::new(), vec![]);
        for (x, y, word) in words {
            text += if text.is_empty() { "" } else { " " };
            for (i, c) in word.char_indices() {
                let at = text.len()..text.len() + c.len_utf8();
                text.push(c);
                if c != ' ' {
                    signs.push(Sign::new(at, (x + 5. * i as f64, *y), 5., 10.));
                }
            }
        }
        let (from, to) = (0., 300.);
        let mut bars: Vec<Bar> = ys.iter().map(|y| Bar { from, to, y: *y }).collect();
        let edits = find(&text, &signs, &mut bars, &[]);
        for (at, new) in edits.iter().rev() {
            text.replace_range(at.clone(), new);
        }
        (!edits.is_empty()).then(|| text.trim().to_string())
    }

    const DRUGS: [(f64, f64, &str); 10] = [
        (0., 125., "Table 1: three drugs and what they do"),
        (0., 105., "Drug"),
        (100., 105., "Effect"),
        (200., 105., "Dose"),
        (0., 85., "Aspirin"),
        (100., 85., "Less pain"),
        (200., 85., "300 mg"),
        // Nothing is in the middle here.
        (0., 65., "Insulin"),
        (200., 65., "10 units"),
        (0., 30., "The next paragraph is longer than the table."),
    ];

    #[test]
    fn columns_are_found_without_lines_between_them() {
        let table = "| Drug | Effect | Dose |\n| --- | --- | --- |\n\
                     | Aspirin | Less pain | 300 mg |\n| Insulin |  | 10 units |";
        let wanted = format!("{}\n\n{table}\n\n{}", DRUGS[0].2, DRUGS[9].2);
        // As in books, and with a line below each row.
        for ys in [&[118., 100., 60.][..], &[100., 80., 60.]] {
            assert_eq!(page(&DRUGS, ys).as_deref(), Some(wanted.as_str()), "{ys:?}");
        }
        // One line says nothing.
        assert_eq!(page(&DRUGS, &[100.]), None);
    }

    #[test]
    fn a_row_goes_on_below() {
        let words = [
            (0., 105., "Kind"),
            (100., 105., "What it does"),
            (0., 85., "Amylase"),
            (100., 85., "Starch to"),
            (100., 73., "maltose"),
            (0., 61., "Pepsin"),
            (100., 61., "Proteins"),
        ];
        assert_eq!(
            page(&words, &[118., 100., 56.]).unwrap(),
            "| Kind | What it does |\n| --- | --- |\n\
             | Amylase | Starch to maltose |\n| Pepsin | Proteins |"
        );
    }

    #[test]
    fn lists_and_headings_are_no_tables() {
        let list = [
            (0., 85., "1."),
            (20., 85., "What is osmosis?"),
            (0., 65., "2."),
            (20., 65., "What is a pump?"),
            (0., 45., "3."),
            (20., 45., "Why?"),
        ];
        assert_eq!(page(&list, &[100., 30.]), None);
        let headings = [
            (0., 105., "Causes"),
            (0., 85., "Alliances between states"),
            (0., 65., "Course"),
            (0., 45., "Four long years"),
            (0., 25., "Results"),
        ];
        assert_eq!(page(&headings, &[100., 60., 20.]), None);
    }
}
