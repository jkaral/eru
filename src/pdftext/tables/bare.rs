//! Tables without any lines, or with colours instead. Texts next to each other, in three rows or more
//! with room between the columns, are one. A cell can have a few lines.

use super::open::Line;
use super::{Bar, Grid, NEAR, Rule, Sign};

/// How far apart two words of different columns are at least, next to the size of the letters, and how
/// much room there is between two columns in all rows.
const APART: f64 = 0.6;
const ROOM: f64 = 0.5;
/// How far down the next line of a cell is at most.
const NEXT_LINE: f64 = 1.7;
const FEWEST_ROWS: usize = 3;
const FEWEST_COLUMNS: usize = 2;

/// The tables whose cells begin next to each other, and then those whose cells have their middle there.
pub fn grids(text: &str, signs: &[Sign], bars: &[Bar]) -> Vec<Grid> {
    let mut out = in_rows(text, rows(signs), bars);
    out.extend(in_rows(text, centred_rows(signs), bars));
    out
}

fn in_rows(text: &str, rows: Vec<Row>, bars: &[Bar]) -> Vec<Grid> {
    let (mut out, mut i) = (vec![], 0);
    while i < rows.len() {
        let many = rows[i].line.pieces.len();
        let fits = |from: usize, end: usize| {
            let lines: Vec<&Line> = rows[from..=end].iter().map(|r| &r.line).collect();
            let next = if from < i { i } else { end };
            let (above, row) = (&rows[next - 1].line, &rows[next].line);
            let down = rows[next - 1].foot - row.y;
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

/// What the PDF printed next to each other, and which signs these are.
struct Row<'a> {
    /// The first line of its cells, and how wide each cell is.
    line: Line,
    signs: Vec<&'a [Sign]>,
    /// How many lines each cell has.
    long: Vec<usize>,
    /// How high its lowest line is.
    foot: f64,
}

impl<'a> Row<'a> {
    fn new(piece: &'a [Sign]) -> Self {
        let first = &piece[0];
        Row {
            line: Line {
                y: first.y,
                size: first.size,
                pieces: vec![(first.from, piece[piece.len() - 1].to)],
            },
            signs: vec![piece],
            long: vec![1],
            foot: first.y,
        }
    }

    /// A row that begins with this cell of a few lines.
    fn of(signs: &'a [Sign], lines: &[&'a [Sign]]) -> Self {
        let mut row = Row::new(lines[0]);
        row.signs.clear();
        row.long.clear();
        row.line.pieces.clear();
        row.add(signs, lines);
        row
    }

    fn add(&mut self, signs: &'a [Sign], lines: &[&[Sign]]) {
        let left = signs.iter().map(|s| s.from).fold(f64::INFINITY, f64::min);
        let right = signs.iter().map(|s| s.to).fold(0., f64::max);
        self.line.pieces.push((left, right));
        self.line.y = self.line.y.max(signs[0].y);
        self.foot = self.foot.min(lines[lines.len() - 1][0].y);
        self.signs.push(signs);
        self.long.push(lines.len());
    }
}

/// Does the PDF print this right behind the other, in the same cell?
fn is_next(a: &Sign, b: &Sign) -> bool {
    let size = a.size.max(b.size);
    (a.y - b.y).abs() < size * 0.5 && b.from > a.from - a.size * 0.5 && b.from - a.to < size * APART
}

fn rows(signs: &[Sign]) -> Vec<Row<'_>> {
    let mut out: Vec<Row> = vec![];
    // Where the last cell begins in `signs`, where the last piece does, and how high that one is.
    let (mut cell, mut before, mut low) = (0, 0, 0.);
    let mut at = 0;
    for piece in signs.chunk_by(is_next) {
        let (from, to) = (at, at + piece.len());
        at = to;
        let (first, ends) = (&piece[0], (piece[0].from, piece[piece.len() - 1].to));
        let is_level = |y: f64| (y - first.y).abs() < first.size * 0.3;
        let Some(row) = out.last_mut() else {
            out.push(Row::new(piece));
            low = first.y;
            continue;
        };
        let many = row.signs.len();
        let wide = row.line.pieces[many - 1];
        let is_below = {
            let down = (low - first.y) / first.size;
            let is_under = (wide.0 - first.from).abs() < first.size * 0.5;
            is_under
                && (0.9..NEXT_LINE).contains(&down)
                && (row.line.size - first.size).abs() < first.size * 0.1
        };
        if is_level(row.line.y) && wide.1 < first.from {
            row.line.pieces.push(ends);
            row.signs.push(piece);
            row.long.push(1);
            cell = from;
        } else if is_below {
            row.line.pieces[many - 1].1 = wide.1.max(ends.1);
            row.signs[many - 1] = &signs[cell..to];
            row.long[many - 1] += 1;
            row.foot = row.foot.min(first.y);
        } else if many == 1 && row.long[0] > 1 && is_level(low) && signs[from - 1].to < first.from {
            // The line above was the first cell of this row, and no part of the text above it.
            let lines = signs[cell..before].iter();
            row.line.pieces[0].1 = lines.map(|s| s.to).fold(0., f64::max);
            row.signs[0] = &signs[cell..before];
            row.long[0] -= 1;
            row.foot = signs[before - 1].y;
            let mut next = Row::new(&signs[before..from]);
            next.line.pieces.push(ends);
            next.signs.push(piece);
            next.long.push(1);
            out.push(next);
            cell = from;
        } else {
            out.push(Row::new(piece));
            cell = from;
        }
        (before, low) = (from, first.y);
    }
    out
}

/// The same for cells that are centred from top to bottom: a long one begins above the others of its row,
/// and ends below them.
fn centred_rows(signs: &[Sign]) -> Vec<Row<'_>> {
    let mut lines: Vec<&[Sign]> = vec![];
    let mut at = 0;
    for line in signs.chunk_by(is_next) {
        lines.push(&signs[at..at + line.len()]);
        at += line.len();
    }
    let is_below = |a: &&[Sign], b: &&[Sign]| {
        let (above, below) = (&a[0], &b[0]);
        let centre = |line: &[Sign]| (line[0].from + line[line.len() - 1].to) / 2.;
        let is_same = |a: f64, b: f64| (a - b).abs() < below.size * 0.5;
        (is_same(above.from, below.from) || is_same(centre(a), centre(b)))
            && (0.9..NEXT_LINE).contains(&((above.y - below.y) / below.size))
            && (above.size - below.size).abs() < below.size * 0.1
    };
    let middle = |cell: &[&[Sign]]| (cell[0][0].y + cell[cell.len() - 1][0].y) / 2.;
    let mut out: Vec<Row> = vec![];
    let mut from = 0;
    // The lines of the last cell, and the middle of its row.
    let mut last: &[&[Sign]] = &[];
    let mut level = 0.;
    for cell in lines.chunk_by(is_below) {
        let to = from + cell.iter().map(|l| l.len()).sum::<usize>();
        let signs_here = &signs[from..to];
        let start = from;
        from = to;
        let size = cell[0][0].size;
        let left = cell.iter().map(|l| l[0].from).fold(f64::INFINITY, f64::min);
        let is_level = |y: f64| (middle(cell) - y).abs() < size * 0.3;
        if let Some(row) = out.last_mut()
            && row.line.pieces[row.line.pieces.len() - 1].1 < left
        {
            let end = last[last.len() - 1];
            if is_level(level) {
                row.add(signs_here, cell);
                last = cell;
                continue;
            } else if row.signs.len() == 1 && last.len() > 1 && is_level(end[0].y) {
                // The text above the table ends right above its first cell.
                *row = Row::of(
                    &signs[start - row.signs[0].len()..start - end.len()],
                    &last[..last.len() - 1],
                );
                let mut next = Row::of(end, &last[last.len() - 1..]);
                next.add(signs_here, cell);
                out.push(next);
                (last, level) = (cell, end[0].y);
                continue;
            }
        }
        out.push(Row::of(signs_here, cell));
        (last, level) = (cell, middle(cell));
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
    // With a few lines in every cell, these are boxes with a text in each.
    let boxes = rows.iter().filter(|r| r.long.iter().all(|l| *l > 1));
    if boxes.count() * 2 > rows.len() {
        return None;
    }
    let lines: Vec<&Line> = rows.iter().map(|r| &r.line).collect();
    let columns = columns(&lines)?;
    if columns.len() == 2 {
        let first_at = lines[1].pieces[0].0;
        let second = lines[1].pieces[lines[1].pieces.len() - 1].0;
        let is_named = rows[0].signs.iter().all(|p| is_word(words(p)));
        let last = |row: &Row| row.signs.last().is_some_and(|p| is_number(words(p)));
        let is_full = rows.iter().all(|r| r.signs.len() == 2);
        // Two pieces on a line are often no row. These all begin at the same place, besides the names.
        let is_even = lines[1..].iter().all(|l| {
            let far =
                (l.pieces[0].0 - first_at).abs() + (l.pieces[l.pieces.len() - 1].0 - second).abs();
            far < l.size * 0.2
        });
        if !is_full
            || !is_even
            || is_typed(rows)
            || !is_named && with_words * 2 < all().count()
            || rows.iter().all(last)
        {
            return None;
        }
    }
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
        (rows[rows.len() - 1].foot..first.y).contains(&b.y) && inside * 2. > right - left
    };
    let is_full = lines.iter().all(|l| l.pieces.len() == columns.len());
    if !is_full && bars.iter().any(is_across) {
        return None;
    }
    let mut ys = vec![first.y + first.size];
    let middle = |two: &[Row]| (two[0].foot + two[1].line.y + two[1].line.size * 0.5) / 2.;
    ys.extend(rows.windows(2).map(middle));
    ys.push(rows[rows.len() - 1].foot - last.size * 0.5);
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

/// Are all letters of one width, as in a program? Its comments stand below each other too.
fn is_typed(rows: &[Row]) -> bool {
    let wide = |s: &Sign| (s.to - s.from) / s.size;
    let first = wide(&rows[0].signs[0][0]);
    let mut signs = rows.iter().flat_map(|r| &r.signs).copied().flatten();
    signs.all(|s| (wide(s) - first).abs() < 0.02)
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

    /// Lines 12 apart at `(x, line)`. Only the letter i is narrow, if there are any narrow ones.
    fn drawn(words: &[(f64, f64, &str)], narrow: f64) -> Option<String> {
        let (mut text, mut signs) = (String::new(), vec![]);
        for (x, line, word) in words {
            text += if text.is_empty() { "" } else { " " };
            let mut x = *x;
            for c in word.chars() {
                let at = text.len()..text.len() + c.len_utf8();
                text.push(c);
                let wide = if c == 'i' { narrow } else { 5. };
                if c != ' ' {
                    signs.push(Sign::new(at, (x, 500. - 12. * line), wide, 10.));
                }
                x += wide;
            }
        }
        let edits = find(&text, &signs, &mut vec![], &[]);
        for (at, new) in edits.iter().rev() {
            text.replace_range(at.clone(), new);
        }
        (!edits.is_empty()).then(|| text.trim().to_string())
    }

    #[test]
    fn a_cell_can_have_a_few_lines() {
        let words = [
            (0., 0., "Three vessels:"),
            (0., 1., "Vessel"),
            (100., 1., "Job"),
            (200., 1., "Wall"),
            (0., 2.5, "Artery of"),
            (0., 3.5, "the lung"),
            (100., 2.5, "blood away"),
            (100., 3.5, "from it"),
            (200., 2.5, "thick"),
            (0., 5., "Vein"),
            (100., 5., "blood back"),
            (200., 5., "thin and"),
            (200., 6., "soft"),
        ];
        let table = "Three vessels:\n\n| Vessel | Job | Wall |\n| --- | --- | --- |\n\
                     | Artery of the lung | blood away from it | thick |\n\
                     | Vein | blood back | thin and soft |";
        assert_eq!(drawn(&words, 2.).as_deref(), Some(table));
        // A title and a text in each of them are boxes.
        let names = ["Cells", "Walls", "Pumps", "Salt", "Iron", "Light"];
        let mut boxes = vec![];
        for (i, name) in names.iter().enumerate() {
            let (x, line) = (150. * (i % 2) as f64, 4. * (i / 2) as f64);
            boxes.extend([(x, line, *name), (x, line + 1., "A short text")]);
        }
        assert_eq!(drawn(&boxes, 2.), None);
    }

    #[test]
    fn cells_can_be_centred_from_top_to_bottom() {
        let words = [
            (0., 0., "Three vessels:"),
            (0., 1., "Vessel"),
            (100., 1., "Job"),
            (200., 1., "Wall"),
            (0., 3., "Artery"),
            (100., 2.5, "blood away"),
            (100., 3.5, "from it"),
            (200., 3., "thick"),
            (0., 6., "Vein"),
            (100., 5., "blood"),
            (100., 6., "back"),
            (100., 7., "to it"),
            (200., 5.5, "thin and"),
            (200., 6.5, "soft"),
        ];
        let table = "Three vessels:\n\n| Vessel | Job | Wall |\n| --- | --- | --- |\n\
                     | Artery | blood away from it | thick |\n\
                     | Vein | blood back to it | thin and soft |";
        assert_eq!(drawn(&words, 2.).as_deref(), Some(table));
    }

    #[test]
    fn two_columns_are_a_table() {
        let words = [
            (0., 0., "dire"),
            (60., 0., "to say"),
            (0., 2., "finir"),
            (60., 2., "to end a"),
            (60., 3., "thing"),
            (0., 5., "voir"),
            (60., 5., "to see"),
        ];
        let table =
            "| dire | to say |\n| --- | --- |\n| finir | to end a thing |\n| voir | to see |";
        assert_eq!(drawn(&words, 2.).as_deref(), Some(table));
        // The comments of a program, in letters of one width.
        assert_eq!(drawn(&words, 5.), None);
        let others = [
            // Pages in a table of contents, and numbers of formulas.
            ["Cells", "3", "Skin", "7", "Iron", "12"],
            ["x = 3", "(1)", "y = i", "(2)", "z = 2", "(3)"],
        ];
        for other in others {
            let place = |i: usize| (60. * (i % 2) as f64, 2. * (i / 2) as f64);
            let words = other.iter().enumerate();
            let words: Vec<_> = words.map(|(i, w)| (place(i).0, place(i).1, *w)).collect();
            assert_eq!(drawn(&words, 2.), None, "{other:?}");
        }
        // Two pieces that don't begin below each other.
        let uneven = [
            (0., 0., "dire"),
            (60., 0., "to say"),
            (0., 2., "finir"),
            (72., 2., "to end"),
            (0., 4., "voir"),
            (66., 4., "to see"),
        ];
        assert_eq!(drawn(&uneven, 2.), None);
    }
}
