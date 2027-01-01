//! Tables with lines around their cells. In the order of the PDF, "Pump yes Na⁺" doesn't say which
//! column "yes" is in, and an empty cell is gone. This writes them the way Word tables are written:
//! "| Pump | yes | Na⁺ |".

use std::ops::Range;

use super::fractions::{Bar, Sign};
use super::rtl::from_right;

/// The borders of two cells next to each other can be two lines. No row is that low.
const NEAR: f64 = 4.;
/// A drawing can have thousands of lines.
const MOST_LINES: usize = 3000;
/// A cell with more text than this is a part of a page that is laid out in a table.
const LONGEST: usize = 400;

/// A line of the page that goes up, counted like a [`Bar`].
#[derive(Clone, Copy, Debug)]
pub struct Post {
    pub x: f64,
    pub from: f64,
    pub to: f64,
}

/// Text to write in place of what is there now.
pub type Edit = (Range<usize>, String);

/// All lines at one place, from left to right or from the bottom up.
struct Rule {
    at: f64,
    parts: Vec<(f64, f64)>,
}

impl Rule {
    /// The same lines from `(where, from, to)`.
    fn all(mut lines: Vec<(f64, f64, f64)>) -> Vec<Rule> {
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<Rule> = vec![];
        for (at, from, to) in lines {
            match out.last_mut().filter(|r| at - r.at < NEAR) {
                Some(rule) => rule.parts.push((from, to)),
                None => out.push(Rule {
                    at,
                    parts: vec![(from, to)],
                }),
            }
        }
        out
    }

    fn is_at(&self, at: f64) -> bool {
        let mut parts = self.parts.iter();
        parts.any(|p| (p.0 - NEAR..=p.1 + NEAR).contains(&at))
    }
}

/// The rows from the top down, and the columns.
struct Grid {
    ys: Vec<Rule>,
    xs: Vec<Rule>,
}

impl Grid {
    /// The lines that touch each other.
    fn all(bars: &[Bar], posts: &[Post]) -> Vec<Grid> {
        let mut ys = Rule::all(bars.iter().map(|b| (b.y, b.from, b.to)).collect());
        let mut xs = Rule::all(posts.iter().map(|p| (p.x, p.from, p.to)).collect());
        let mut out = vec![];
        while let Some(last) = xs.last_mut() {
            let Some(part) = last.parts.pop() else {
                xs.pop();
                continue;
            };
            let first = Rule {
                at: last.at,
                parts: vec![part],
            };
            let mut grid = Grid {
                ys: vec![],
                xs: vec![first],
            };
            // Two tables below each other share a line, and each one gets its own part.
            loop {
                let long = grid.ys.len() + grid.xs.len();
                take(&mut ys, &mut grid.ys, &grid.xs);
                take(&mut xs, &mut grid.xs, &grid.ys);
                if grid.ys.len() + grid.xs.len() == long {
                    break;
                }
            }
            grid.ys = merged(grid.ys);
            grid.xs = merged(grid.xs);
            grid.ys.reverse();
            if grid.ys.len() > 2 && grid.xs.len() > 2 {
                out.push(grid);
            }
        }
        out
    }

    /// Where the cell ends that begins in this column.
    fn right(&self, column: usize, row: usize) -> f64 {
        let middle = (self.ys[row].at + self.ys[row + 1].at) / 2.;
        let mut ends = self.xs[column + 1..].iter();
        ends.find(|x| x.is_at(middle)).map_or(0., |x| x.at)
    }

    fn has(&self, (x, y): (f64, f64)) -> bool {
        let inside = |rules: &[Rule], at: f64| {
            let (one, other) = (rules[0].at, rules[rules.len() - 1].at);
            at > one.min(other) && at < one.max(other)
        };
        inside(&self.xs, x) && inside(&self.ys, y)
    }

    /// The row and column of a place inside. A cell over several ones counts as its first.
    fn cell(&self, (x, y): (f64, f64)) -> (usize, usize) {
        let mut row = self.ys.partition_point(|r| r.at > y).saturating_sub(1);
        let mut column = self.xs.partition_point(|r| r.at < x).saturating_sub(1);
        let middle = |rules: &[Rule], i: usize| (rules[i].at + rules[i + 1].at) / 2.;
        while column > 0 && !self.xs[column].is_at(middle(&self.ys, row)) {
            column -= 1;
        }
        while row > 0 && !self.ys[row].is_at(middle(&self.xs, column)) {
            row -= 1;
        }
        (row, column)
    }
}

/// Move the parts of `from` that touch one of `others` to `to`.
fn take(from: &mut Vec<Rule>, to: &mut Vec<Rule>, others: &[Rule]) {
    for rule in from.iter_mut() {
        let touches = |part: &(f64, f64)| {
            let mut others = others.iter();
            others.any(|o| (part.0 - NEAR..=part.1 + NEAR).contains(&o.at) && o.is_at(rule.at))
        };
        let (taken, left): (Vec<_>, Vec<_>) = rule.parts.iter().partition(|p| touches(p));
        rule.parts = left;
        if !taken.is_empty() {
            to.push(Rule {
                at: rule.at,
                parts: taken,
            });
        }
    }
    from.retain(|r| !r.parts.is_empty());
}

fn merged(rules: Vec<Rule>) -> Vec<Rule> {
    let parts = rules.iter();
    Rule::all(
        parts
            .flat_map(|r| r.parts.iter().map(|p| (r.at, p.0, p.1)))
            .collect(),
    )
}

/// What has to change in the text so that every table is one, from the first to the last, and which
/// bars belong to them. The others can be those of fractions.
pub fn find(text: &str, signs: &[Sign], bars: &mut Vec<Bar>, posts: &[Post]) -> Vec<Edit> {
    if posts.len() < 3 || posts.len() > MOST_LINES || bars.len() > MOST_LINES {
        return vec![];
    }
    let mut tables: Vec<(usize, Vec<Edit>)> = vec![];
    for grid in Grid::all(bars, posts) {
        let Some(edits) = table(text, signs, &grid) else {
            continue;
        };
        bars.retain(|b| !is_part(&grid, b));
        tables.push((edits[0].0.start, edits));
    }
    tables.sort_by_key(|t| t.0);
    let mut out: Vec<Edit> = vec![];
    for (start, edits) in tables {
        // Two tables can't be in the same piece of text.
        if out.last().is_none_or(|e| e.0.end <= start) {
            out.extend(edits);
        }
    }
    out
}

fn is_part(grid: &Grid, bar: &Bar) -> bool {
    let on_line = |r: &Rule| (r.at - bar.y).abs() < NEAR;
    let ends = |at: f64| grid.xs.iter().any(|x| (x.at - at).abs() < NEAR * 2.);
    grid.ys.iter().any(on_line) && ends(bar.from) && ends(bar.to)
}

fn table(text: &str, signs: &[Sign], grid: &Grid) -> Option<Vec<Edit>> {
    let middle = |s: &Sign| ((s.from + s.to) / 2., s.y + s.size * 0.25);
    let first = signs.iter().position(|s| grid.has(middle(s)))?;
    let last = signs.iter().rposition(|s| grid.has(middle(s)))?;
    let inside = &signs[first..=last];
    if !inside.iter().all(|s| grid.has(middle(s))) {
        return None;
    }
    // The cells in the order in which they are printed.
    let mut cells: Vec<((usize, usize), &[Sign])> = vec![];
    for cell in inside.chunk_by(|a, b| grid.cell(middle(a)) == grid.cell(middle(b))) {
        cells.push((grid.cell(middle(&cell[0])), cell));
    }
    let used = |of: fn(&(usize, usize)) -> usize| {
        let mut used: Vec<usize> = cells.iter().map(|c| of(&c.0)).collect();
        used.sort_unstable();
        used.dedup();
        used
    };
    let (rows, columns) = (used(|c| c.0), used(|c| c.1));
    let is_in_order = cells.windows(2).all(|c| c[0].0 < c[1].0);
    // A table to fill in says more with its words alone.
    let is_full = cells.len() * 2 >= rows.len() * columns.len();
    if !is_in_order || rows.len() < 2 || columns.len() < 2 || !is_full {
        return None;
    }
    let (start, end) = (inside[0].at.start, inside[inside.len() - 1].at.end);
    if text[start..end].chars().any(from_right) {
        return None;
    }
    // Rows and columns without any text are left out.
    let column = |c: usize| columns.partition_point(|u| *u < c);
    let empty = |n: usize| " | ".repeat(n);
    let ends = |c: usize| " |".repeat(columns.len() - column(c));
    let mut edits: Vec<Edit> = vec![];
    let mut before: Option<(usize, usize)> = None;
    let mut at = text[..start].trim_end().len();
    for (place, cell) in &cells {
        let (row, c) = *place;
        let lead = match before {
            None => format!("\n\n| {}", empty(column(c))),
            Some((r, b)) if r == row => empty(column(c) - column(b)),
            Some((r, b)) => {
                let rule = format!("\n|{}", " --- |".repeat(columns.len()));
                let rule = if r == rows[0] { rule.as_str() } else { "" };
                format!("{}{rule}\n| {}", ends(b), empty(column(c)))
            }
        };
        let begins = cell[0].at.start;
        if !is_room(text.get(at..begins)?) {
            return None;
        }
        edits.push((at..begins, lead));
        inside_cell(text, cell, (grid.xs[c].at, grid.right(c, row)), &mut edits)?;
        at = cell[cell.len() - 1].at.end;
        before = Some(*place);
    }
    let next = text.len() - text[end..].trim_start().len();
    edits.push((end..next, format!("{}\n\n", ends(before?.1))));
    Some(edits)
}

/// Is there nothing between two signs that someone can read?
fn is_room(between: &str) -> bool {
    between
        .chars()
        .all(|c| c.is_whitespace() || "^_".contains(c))
}

/// Write one cell on one line.
fn inside_cell(
    text: &str,
    cell: &[Sign],
    (left, right): (f64, f64),
    out: &mut Vec<Edit>,
) -> Option<()> {
    let whole = &text[cell[0].at.start..cell[cell.len() - 1].at.end];
    if whole.chars().count() > LONGEST || whole.matches("\n\n").count() > 2 {
        return None;
    }
    let room = (cell[0].from - left).clamp(0., cell[0].size);
    for (i, sign) in cell.iter().enumerate() {
        if text.get(sign.at.clone()) == Some("|") {
            out.push((sign.at.clone(), "\\|".into()));
        }
        let Some(next) = cell.get(i + 1) else {
            break;
        };
        let between = text.get(sign.at.end..next.at.start)?;
        if !between.contains('\n') {
            continue;
        }
        if !is_room(between) {
            return None;
        }
        let here = text.get(sign.at.clone())?;
        let word = cell[i + 1..].windows(2);
        let word = word.take_while(|s| s[0].at.end == s[1].at.start).count();
        let word = cell[i + 1 + word].to - next.from;
        // The next word would still fit here, so this line ends for a reason. Browsers draw the signs
        // in front of a list, and its lines stand further in.
        let is_list = cell[0].from - left > sign.size * 2.;
        let is_end = is_list || sign.to + sign.size * 0.3 + word < right - room;
        let begins = text[next.at.start..].chars().next()?;
        let gap = if is_end && !begins.is_lowercase() || "•▪◦●○–".contains(begins) {
            "<br>"
        } else if here == "-" && begins.is_lowercase() {
            ""
        } else {
            " "
        };
        out.push((sign.at.end..next.at.start, gap.into()));
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page with these words at `(x, y)`, letters 5 wide and 10 high, and lines around the cells.
    fn page(words: &[(f64, f64, &str)], xs: &[f64], ys: &[f64]) -> Option<String> {
        let (mut text, mut signs) = (String::new(), vec![]);
        let mut last = None;
        for (x, y, word) in words {
            match last {
                Some(before) if before == *y => text.push(' '),
                Some(_) => text.push('\n'),
                None => {}
            }
            last = Some(*y);
            for (i, c) in word.char_indices() {
                let at = text.len()..text.len() + c.len_utf8();
                text.push(c);
                if c != ' ' {
                    signs.push(Sign::new(at, (x + 5. * i as f64, *y), 5., 10.));
                }
            }
        }
        let (from, to) = (xs[0], xs[xs.len() - 1]);
        let (top, foot) = (ys[0], ys[ys.len() - 1]);
        let mut bars: Vec<Bar> = ys.iter().map(|y| Bar { from, to, y: *y }).collect();
        let posts = xs.iter().map(|x| Post {
            x: *x,
            from: foot,
            to: top,
        });
        let posts: Vec<Post> = posts.collect();
        let edits = find(&text, &signs, &mut bars, &posts);
        assert_eq!(bars.is_empty(), !edits.is_empty());
        for (at, new) in edits.iter().rev() {
            text.replace_range(at.clone(), new);
        }
        (!edits.is_empty()).then_some(text)
    }

    const XS: [f64; 4] = [0., 100., 200., 300.];

    #[test]
    fn cells_stay_in_their_columns() {
        let words = [
            (5., 130., "Before it."),
            (5., 85., "Kind"),
            (105., 85., "Needs ATP"),
            (205., 85., "Example"),
            (5., 65., "Diffusion"),
            // Nothing is in the middle here.
            (205., 65., "O|2"),
            (5., 45., "Pump"),
            (105., 45., "yes, and it"),
            (105., 33., "goes on"),
            (205., 45., "Na"),
            (5., 5., "After it."),
        ];
        assert_eq!(
            page(&words, &XS, &[100., 80., 60., 30.]).unwrap(),
            "Before it.\n\n| Kind | Needs ATP | Example |\n| --- | --- | --- |\n\
             | Diffusion |  | O\\|2 |\n| Pump | yes, and it goes on | Na |\n\nAfter it."
        );
    }

    #[test]
    fn a_list_in_a_cell_keeps_its_lines() {
        let words = [
            (5., 85., "Pros"),
            (105., 85., "Cons"),
            (5., 65., "Clean"),
            (5., 53., "Reliable"),
            (105., 65., "Waste"),
        ];
        assert_eq!(
            page(&words, &XS[..3], &[100., 80., 40.]).unwrap(),
            "\n\n| Pros | Cons |\n| --- | --- |\n| Clean<br>Reliable | Waste |\n\n"
        );
    }

    #[test]
    fn other_boxes_are_no_tables() {
        // One row, a table to fill in, and a page that is laid out in a table.
        let row = [(5., 85., "Cues"), (105., 85., "Notes")];
        assert_eq!(page(&row, &XS[..3], &[100., 80., 60.]), None);
        let empty = [(5., 85., "Name"), (105., 65., "Day"), (205., 45., "So")];
        assert_eq!(page(&empty, &XS, &[100., 80., 60., 40.]), None);
        let long = "word ".repeat(100);
        let words = [
            (5., 85., "Cue"),
            (105., 85., "Notes"),
            (5., 65., "Why"),
            (105., 65., long.trim()),
        ];
        assert_eq!(page(&words, &[0., 100., 9000.], &[100., 80., 60.]), None);
        // In the order of the columns, a row can't be told from the next one.
        let columns = [
            (5., 85., "A"),
            (5., 65., "B"),
            (105., 85., "C"),
            (105., 65., "D"),
        ];
        assert_eq!(page(&columns, &XS[..3], &[100., 80., 60.]), None);
    }
}
