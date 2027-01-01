//! Tables without any lines, or with colours instead. Three short texts next to each other, in three rows
//! or more with room between the columns, are one.

use super::open::Line;
use super::{Bar, Grid, NEAR, Rule, Sign};

/// How far apart two words of different columns are at least, next to the size of the letters, and how
/// much room there is between two columns in all rows.
const APART: f64 = 0.6;
const ROOM: f64 = 0.5;
const FEWEST_ROWS: usize = 3;
const FEWEST_COLUMNS: usize = 3;

pub fn grids(text: &str, signs: &[Sign], bars: &[Bar]) -> Vec<Grid> {
    let rows = rows(signs);
    let (mut out, mut i) = (vec![], 0);
    while i < rows.len() {
        let many = rows[i].line.pieces.len();
        let fits = |from: usize, end: usize| {
            let lines: Vec<&Line> = rows[from..=end].iter().map(|r| &r.line).collect();
            let (above, row) = match from < i {
                true => (lines[0], lines[1]),
                false => (lines[lines.len() - 2], lines[lines.len() - 1]),
            };
            let down = above.y - row.y;
            (row.size * 0.9..row.size * 4.).contains(&down)
                && (row.size - above.size).abs() < row.size * 0.3
                && above.pieces.len().min(row.pieces.len()) + 1 >= many
                && columns(&lines).is_some_and(|c| c.len() == many)
        };
        let mut end = i + 1;
        while many >= FEWEST_COLUMNS && end < rows.len() && fits(i, end) {
            end += 1;
        }
        // Nothing may stand above the names of the rows.
        let has_corner = || i > 0 && fits(i - 1, end - 1);
        let from = i - usize::from(end - i >= FEWEST_ROWS && has_corner());
        if end - i >= FEWEST_ROWS
            && let Some(grid) = grid(text, &rows[from..end], bars)
        {
            out.push(grid);
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

/// What the PDF printed behind each other on one line, and which signs these are.
struct Row<'a> {
    line: Line,
    signs: Vec<&'a [Sign]>,
}

fn rows(signs: &[Sign]) -> Vec<Row<'_>> {
    let mut out: Vec<Row> = vec![];
    let on_line = |a: &Sign, b: &Sign| {
        (a.y - b.y).abs() < a.size.max(b.size) * 0.5 && b.from > a.from - a.size * 0.5
    };
    let is_next = |a: &Sign, b: &Sign| on_line(a, b) && b.from - a.to < a.size.max(b.size) * APART;
    for piece in signs.chunk_by(is_next) {
        let (first, last) = (&piece[0], &piece[piece.len() - 1]);
        let ends = (first.from, last.to);
        match out.last_mut() {
            Some(row)
                if (row.line.y - first.y).abs() < first.size * 0.3
                    && row.line.pieces.last().is_some_and(|p| p.1 < first.from) =>
            {
                row.line.pieces.push(ends);
                row.signs.push(piece);
            }
            _ => out.push(Row {
                line: Line {
                    y: first.y,
                    size: first.size,
                    pieces: vec![ends],
                },
                signs: vec![piece],
            }),
        }
    }
    out
}

/// Where each column begins and ends, when no row has two pieces in the same one.
fn columns(lines: &[&Line]) -> Option<Vec<(f64, f64)>> {
    let mut pieces: Vec<(f64, f64)> = lines.iter().flat_map(|l| l.pieces.clone()).collect();
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = vec![];
    for (from, to) in pieces {
        match out.last_mut() {
            Some(last) if from < last.1 + lines[0].size * ROOM => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    let place = |piece: &(f64, f64)| out.partition_point(|c| c.0 <= piece.0);
    let parted = |line: &&Line| {
        let mut two = line.pieces.windows(2);
        two.all(|two| place(&two[0]) < place(&two[1]))
    };
    lines.iter().all(parted).then_some(out)
}

fn grid(text: &str, rows: &[Row], bars: &[Bar]) -> Option<Grid> {
    let words = |piece: &&[Sign]| &text[piece[0].at.start..piece[piece.len() - 1].at.end];
    let is_word = |words: &str| words.chars().filter(|c| c.is_alphabetic()).count() > 1;
    let all = || rows.iter().flat_map(|r| r.signs.iter().map(words));
    // Numbers alone are a matrix, and a table of contents has one at the end of each line.
    let with_words = all().filter(|w| is_word(w)).count();
    let is_number = |words: &str| words.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let counts = |row: &Row| {
        let (first, last) = (row.signs.first(), row.signs.last());
        first.is_some_and(|p| is_number(words(p))) && last.is_some_and(|p| is_number(words(p)))
    };
    let is_header = rows[0].signs.iter().all(|p| !is_number(words(p)));
    if !is_header && (with_words * 2 < all().count() || rows.iter().all(counts)) {
        return None;
    }
    let lines: Vec<&Line> = rows.iter().map(|r| &r.line).collect();
    let columns = columns(&lines)?;
    // The signs in front of the points of a list are no column, and those of a formula neither.
    let is_sign = |words: &str| {
        words.chars().count() <= 3 && words.ends_with(['.', ')'])
            || !words.contains(char::is_alphanumeric)
    };
    let of_signs = columns.iter().any(|column| {
        let here = rows.iter().flat_map(|r| &r.signs);
        let here = here.filter(|p| p[0].from >= column.0 && p[0].from < column.1);
        let (signs, others): (Vec<&str>, Vec<&str>) = here.map(words).partition(|w| is_sign(w));
        signs.len() > others.len()
    });
    // "A. artery", "B. vein"
    let is_choice = |words: &str| {
        let mut signs = words.chars();
        let first = signs.next().is_some_and(char::is_alphabetic);
        first && signs.next().is_some_and(|c| ".)".contains(c)) && signs.next().is_some()
    };
    if of_signs || all().filter(|w| is_choice(w)).count() * 2 > all().count() {
        return None;
    }
    let (left, right) = (columns[0].0, columns[columns.len() - 1].1);
    let (first, last) = (lines[0], lines[lines.len() - 1]);
    // `open` knows better what the lines across a table mean. It leaves those with only one, and then no cell
    // may be empty.
    let is_across = |b: &Bar| {
        let inside = b.to.min(right) - b.from.max(left);
        (last.y..first.y).contains(&b.y) && inside * 2. > right - left
    };
    let is_full = lines.iter().all(|l| l.pieces.len() == columns.len());
    if !is_full && bars.iter().any(is_across) {
        return None;
    }
    let mut ys = vec![first.y + first.size];
    let middle = |two: &[&Line]| (two[0].y + two[1].y + two[1].size * 0.5) / 2.;
    ys.extend(lines.windows(2).map(middle));
    ys.push(last.y - last.size * 0.5);
    let mut xs = vec![left - NEAR * 2.];
    xs.extend(columns.windows(2).map(|two| (two[0].1 + two[1].0) / 2.));
    xs.push(right + NEAR * 2.);
    let long = |parts: (f64, f64)| {
        move |at: f64| Rule {
            at,
            parts: vec![parts],
        }
    };
    let (top, foot) = (ys[0], ys[ys.len() - 1]);
    Some(Grid {
        xs: xs.into_iter().map(long((foot, top))).collect(),
        ys: ys.into_iter().map(long((left, right))).collect(),
        drawn: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::super::find;
    use super::*;

    /// Rows 20 apart with words 100 apart, letters 5 wide and 10 high. Empty ones aren't printed.
    fn page(rows: &[&[&str]]) -> Option<String> {
        let (mut text, mut signs) = (String::new(), vec![]);
        for (i, row) in rows.iter().enumerate() {
            for (column, word) in row.iter().enumerate().filter(|w| !w.1.is_empty()) {
                text += if text.is_empty() { "" } else { " " };
                for (n, c) in word.char_indices() {
                    let at = text.len()..text.len() + c.len_utf8();
                    text.push(c);
                    let x = 100. * column as f64 + 5. * n as f64;
                    if c != ' ' {
                        signs.push(Sign::new(at, (x, 500. - 20. * i as f64), 5., 10.));
                    }
                }
            }
        }
        let edits = find(&text, &signs, &mut vec![], &[]);
        for (at, new) in edits.iter().rev() {
            text.replace_range(at.clone(), new);
        }
        (!edits.is_empty()).then(|| text.trim().to_string())
    }

    #[test]
    fn a_table_needs_no_lines() {
        let rows: [&[&str]; 5] = [
            &["Three vessels:"],
            &["Vessel", "Carries", "Wall"],
            &["Artery", "blood away", "thick"],
            &["Vein", "", "thin"],
            &["The next paragraph."],
        ];
        assert_eq!(
            page(&rows).as_deref(),
            Some(
                "Three vessels:\n\n| Vessel | Carries | Wall |\n| --- | --- | --- |\n\
                 | Artery | blood away | thick |\n| Vein |  | thin |\n\nThe next paragraph."
            )
        );
        // Nothing stands above the times.
        let week: [&[&str]; 4] = [
            &["", "Mon", "Tue"],
            &["9:00", "Maths", "Bio"],
            &["10:00", "Art", "Maths"],
            &["11:00", "Bio", "Art"],
        ];
        assert!(page(&week).is_some_and(|t| t.starts_with("|  | Mon | Tue |\n| --- |")));
    }

    #[test]
    fn other_things_next_to_each_other_are_no_tables() {
        let others: [[&[&str]; 3]; 5] = [
            [&["1", "0", "0"], &["0", "1", "0"], &["0", "0", "1"]],
            [
                &["1.1", "Cells", "3"],
                &["1.2", "Walls", "7"],
                &["1.3", "Pumps", "9"],
            ],
            [
                &["1.", "aller", "to go"],
                &["2.", "voir", "to see"],
                &["3.", "dire", "to say"],
            ],
            [
                &["A. vein", "B. lung"],
                &["C. skin", "D. hand"],
                &["E. foot", "F. head"],
            ],
            [
                &["speed", "=", "way"],
                &["force", "=", "mass"],
                &["work", "=", "force"],
            ],
        ];
        for rows in others {
            assert_eq!(page(&rows), None, "{rows:?}");
        }
    }
}
