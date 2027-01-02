//! The text of a page, in the order in which the PDF prints it. Small letters above or below the
//! line are part of a number or formula: without a sign for them, 10²³ would read as 1023.

use pdf_extract::{ColorSpace, MediaBox, OutputDev, OutputError, Path, PathOp, Transform};

use unicode_normalization::UnicodeNormalization;

use super::boxes;
use super::fractions::{self, Bar, Fraction, Sign};
use super::headings;
use super::limits;
use super::rtl;
use super::tables::{self, Post};
use crate::office;

/// Where the last sign was, next to its line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Place {
    #[default]
    Line,
    Raised,
    Lowered,
}

#[derive(Default)]
pub struct Text {
    /// Where a space starts that stands right behind a letter, and where it is in `out`.
    space: Option<((f64, f64), usize)>,
    pub out: String,
    /// Whether the PDF put the next sign somewhere itself.
    moved: bool,
    place: Place,
    /// Where the line is, and how large its letters are.
    line: (Point, f64),
    /// Where the last sign on that line ends.
    base: Point,
    /// The next sign when the last one was printed a second time.
    again: Option<usize>,
    /// Where the power begins that is being printed.
    power: Option<usize>,
    /// How high the power is, how large its letters are, and whether its own power is printed now.
    height: Option<(f64, f64, bool)>,
    /// Where small letters begin above the line behind a number: "2^n", or "2nd".
    unsure: Option<usize>,
    /// Where small letters begin below the line: "H2O", or "x_(n+1)".
    below: Option<usize>,
    /// Those that need brackets.
    powers: Vec<std::ops::Range<usize>>,
    /// How far each line is below the one before, and where it has an empty line above it.
    steps: Vec<(f64, Option<usize>)>,
    /// Where the text goes on further to the right and further up.
    beside: Vec<usize>,
    /// Where the last sign ended, and which way it was written. `None` before the first one.
    last: Option<(Point, Way)>,
    /// Where `out` got a space because of a gap, and how wide that gap was next to the letters.
    gaps: Vec<(usize, f64)>,
    /// For the fractions: every sign on an ordinary line, and the thin lines that are drawn.
    signs: Vec<Sign>,
    bars: Vec<Bar>,
    /// For the tables: the thin lines that go up.
    posts: Vec<Post>,
    /// An accent that isn't written yet: only with the next sign it is clear whether it stands above
    /// the line.
    accent: Option<Accent>,
    above: Vec<Accent>,
}

/// LaTeX prints the hat of "Â" higher than that of "â". Some programs print it long after the "A", or
/// before the words in front of it.
struct Accent {
    at: Transform,
    width: f64,
    size: f64,
    sign: String,
    /// Whether the PDF put it somewhere itself.
    moved: bool,
    /// Where the text was when it came.
    place: usize,
}

/// On the page, counted from the left and from the bottom.
type Point = (f64, f64);

/// Which way a text is written: (1, 0) is the usual one, and wide tables are often printed
/// sideways.
#[derive(Clone, Copy)]
struct Way(f64, f64);

impl Way {
    fn of(at: &Transform) -> Self {
        let long = at.m11.hypot(at.m12);
        if long > 0.0 {
            Self(at.m11 / long, at.m12 / long)
        } else {
            Self(1.0, 0.0)
        }
    }

    /// How far along its line a point is, and how far down, for someone who reads this way.
    fn see(self, (x, y): Point) -> (f64, f64) {
        (x * self.0 + y * self.1, x * self.1 - y * self.0)
    }

    fn is_like(self, other: Self) -> bool {
        self.0 * other.0 + self.1 * other.1 > 0.8
    }
}

impl Text {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::default()
    }

    /// The whole page.
    pub fn finish(mut self) -> String {
        self.above.extend(self.accent.take());
        self.end_power();
        self.end_below();
        self.write_accents();
        self.part_boxes();
        self.close_up();
        self.title_first();
        self.join_titles();
        self.part_headings();
        self.indent();
        self.write_tables();
        self.write_fractions();
        let mut gaps = self.gaps.iter().copied().peekable();
        let mut lines = vec![];
        let mut start = 0;
        for line in self.out.split_inclusive('\n') {
            let end = start + line.len();
            let mut inside = vec![];
            while let Some((at, wide)) = gaps.next_if(|(at, _)| *at < end) {
                inside.push((at - start, wide));
            }
            lines.push((line, inside));
            start = end;
        }
        let is_code: Vec<bool> = lines.iter().map(|(l, gaps)| is_code(l, gaps)).collect();
        let mut out = String::with_capacity(self.out.len());
        for (i, (line, gaps)) in lines.iter().enumerate() {
            let beside = i.checked_sub(1).is_some_and(|i| is_code[i])
                || is_code.get(i + 1).is_some_and(|c| *c);
            let is_part = beside && line.is_ascii() && line.trim_end().ends_with([';', '{', '}']);
            if is_code[i] || is_part {
                out += &code(line, gaps);
            } else {
                match spaced_out(line, gaps) {
                    Some(words) => out += &words,
                    None => out += line,
                }
            }
        }
        out
    }

    /// Put the accents above the line on their letters. Those without one stay where they came.
    fn write_accents(&mut self) {
        let mut edits: Vec<(std::ops::Range<usize>, String)> = vec![];
        for accent in std::mem::take(&mut self.above) {
            let size = accent.size * accent.at.m11;
            let middle = accent.at.m31 + accent.width * size / 2.0;
            let away = |s: &Sign| ((s.from + s.to) / 2.0 - middle).abs();
            let is_below = |s: &&Sign| {
                (0.0..size * 0.5).contains(&(accent.at.m32 - s.y))
                    && (s.from..s.to + size * 0.15).contains(&middle)
                    && self.out[s.at.clone()].chars().all(char::is_alphanumeric)
            };
            let on = self.signs.iter().filter(is_below);
            let on = on.min_by(|a, b| away(a).total_cmp(&away(b)));
            let with = on.zip(mark_of(&accent.sign)).and_then(|(on, mark)| {
                let mut letter = self.out[on.at.clone()].chars();
                let (letter, None) = (letter.next()?, letter.next()) else {
                    return None;
                };
                Some((on.at.clone(), [letter, mark].into_iter().nfc().collect()))
            });
            let edit = with.unwrap_or((accent.place..accent.place, accent.sign));
            // A bold one is printed twice.
            if edit.0.is_empty() || !edits.contains(&edit) {
                edits.push(edit);
            }
        }
        if edits.is_empty() {
            return;
        }
        edits.sort_by_key(|(at, _)| (at.start, at.end));
        for (at, new) in edits.iter().rev() {
            self.out.replace_range(at.clone(), new);
        }
        let moved = |at: usize| {
            let before = edits.iter().take_while(|(e, _)| e.end <= at);
            before.fold(at, |sum, (e, new)| sum + new.len() - e.len())
        };
        for (_, empty) in &mut self.steps {
            *empty = empty.map(moved);
        }
        for at in &mut self.beside {
            *at = moved(*at);
        }
        self.shift(moved);
    }

    /// Put an empty line in front of each box that stands beside another one.
    fn part_boxes(&mut self) {
        let beside = std::mem::take(&mut self.beside);
        let found = boxes::begins(&self.out, &self.signs, &beside);
        for at in found.iter().rev() {
            self.out.insert(*at, '\n');
        }
        let moved = |at: usize| at + found.partition_point(|f| *f <= at);
        for (_, empty) in &mut self.steps {
            *empty = empty.map(moved);
        }
        self.shift(moved);
    }

    /// Take out the empty lines of a page with room between all of its lines, such as an essay with
    /// double spacing. Those between its paragraphs are larger.
    fn close_up(&mut self) {
        let mut steps: Vec<f64> = self.steps.iter().map(|s| s.0).collect();
        steps.sort_by(f64::total_cmp);
        let Some(&usual) = steps.get(steps.len() / 2).filter(|_| steps.len() >= 8) else {
            return;
        };
        let is_usual = |far: f64| (far - usual).abs() < usual * 0.05;
        let alike = steps.iter().filter(|s| is_usual(**s)).count();
        if alike * 5 < steps.len() * 3 {
            return;
        }
        let steps = std::mem::take(&mut self.steps);
        let empty = steps.into_iter().filter(|s| is_usual(s.0));
        let empty: Vec<usize> = empty.filter_map(|s| s.1).collect();
        for at in empty.iter().rev() {
            self.out.remove(*at);
        }
        self.shift(|at| at - empty.partition_point(|e| *e < at));
    }

    /// PowerPoint prints the boxes of a slide in the order in which they were made, and the title can be
    /// the last one. It is the line with the largest letters, above everything that came before it.
    fn title_first(&mut self) {
        let lines = self.sized_lines();
        let mut sizes: Vec<f64> = lines.iter().map(|l| l.2).collect();
        sizes.sort_by(f64::total_cmp);
        let (Some(&usual), Some(&largest)) = (sizes.get(sizes.len() / 2), sizes.last()) else {
            return;
        };
        let is_large = |line: &(_, f64, f64)| line.2 > largest * 0.95;
        let Some(first) = lines.iter().position(is_large) else {
            return;
        };
        let title = &lines[first..];
        let title = &title[..title.iter().take_while(|l| is_large(l)).count()];
        let (from, to) = (title[0].0.start, title[title.len() - 1].0.end);
        let top = title[0].1;
        let is_below = self.signs.iter().filter(|s| s.at.start < from);
        let is_below = is_below.fold((0, true), |(n, all), s| (n + 1, all && s.y < top - s.size));
        // A large number in the middle of a page is no title.
        let is_first = lines.iter().all(|l| l.1 <= top);
        if largest < usual * 1.25
            || title.len() > 2
            || !is_first
            || !matches!(is_below, (1.., true))
        {
            return;
        }
        let words = self.out[from..to].trim_end().len();
        let lead = from - self.out[..from].trim_start_matches('\n').len();
        let before = self.out[..from].trim_end().len();
        let after = self.out[to..].trim_start_matches('\n');
        let after_at = self.out.len() - after.len();
        let (front, back) = (words + 2, words + 2 + before - lead + 2);
        self.out = format!(
            "{}\n\n{}\n\n{after}",
            &self.out[from..from + words],
            &self.out[lead..before]
        );
        self.shift(|at| match at {
            at if at >= after_at => at - after_at + back,
            // The end of a sign at the end of its part.
            at if at > from => (at - from).min(words),
            at if at == from => 0,
            at => at.clamp(lead, before) - lead + front,
        });
        self.signs.sort_by_key(|s| s.at.start);
        self.powers.sort_by_key(|p| p.start);
        self.gaps.sort_by_key(|g| g.0);
    }

    /// Where each line with words is in the text, how high on the page, and its size.
    fn sized_lines(&self) -> Vec<(std::ops::Range<usize>, f64, f64)> {
        let mut lines = vec![];
        let (mut start, mut signs) = (0, self.signs.as_slice());
        for line in self.out.split_inclusive('\n') {
            let end = start + line.len();
            let (here, rest) = signs.split_at(signs.partition_point(|s| s.at.start < end));
            signs = rest;
            let is_text = line.chars().filter(|c| c.is_alphabetic()).count() >= 3;
            if let Some(first) = here.first().filter(|_| is_text) {
                let size = here.iter().map(|s| s.size).fold(f64::INFINITY, f64::min);
                lines.push((start..end, first.y, size));
            }
            start = end;
        }
        lines
    }

    /// A title that is too long for one line goes on below it: "The lungs of a bird and", "how they work".
    /// It is one line of the text, or its first half would be all there is to ask and to find.
    fn join_titles(&mut self) {
        const MOST_LINES: usize = 3;
        const MOST_WORDS: usize = 30;
        const LARGER: f64 = 1.15;
        let lines = self.sized_lines();
        let mut sizes: Vec<f64> = lines.iter().map(|l| l.2).collect();
        sizes.sort_by(f64::total_cmp);
        let Some(&usual) = sizes.get(sizes.len().saturating_sub(1) / 2) else {
            return;
        };
        let goes_on = |one: &(std::ops::Range<usize>, f64, f64), next: &(_, f64, f64)| {
            let down = one.1 - next.1;
            (one.2 - next.2).abs() < one.2 * 0.03 && (one.2 * 0.8..one.2 * 1.7).contains(&down)
        };
        let (mut breaks, mut i) = (vec![], 0);
        while i < lines.len() {
            let more = lines[i..].windows(2);
            let more = more.take_while(|l| l[0].0.end == l[1].0.start && goes_on(&l[0], &l[1]));
            let end = i + 1 + more.count();
            let title = &lines[i..end];
            let size = title[0].2;
            let is_above = lines.get(end).is_some_and(|l| l.2 * LARGER < size);
            let words = self.out[title[0].0.start..title[title.len() - 1].0.end].split_whitespace();
            if (2..=MOST_LINES).contains(&title.len())
                && is_above
                && (i == 0 || size > usual * LARGER)
                && words.count() <= MOST_WORDS
            {
                let halves = title.windows(2);
                let cut =
                    halves.filter(|l| is_cut(&self.out[l[0].0.clone()], &self.out[l[1].0.clone()]));
                breaks.extend(cut.map(|l| l[1].0.start - 1));
            }
            i = end;
        }
        for at in breaks.into_iter().rev() {
            if self.out[..at].ends_with(' ') {
                self.out.remove(at);
                self.shift(|a| if a > at { a - 1 } else { a });
            } else {
                self.out.replace_range(at..at + 1, " ");
            }
        }
    }

    /// Put the texts below headings side by side each behind its own heading.
    fn part_headings(&mut self) {
        let rows = headings::find(&self.out, &self.signs, &self.bars, &self.posts);
        if rows.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.out);
        // Where each piece was, and where it begins now.
        let mut pieces: Vec<(std::ops::Range<usize>, usize)> = vec![];
        let mut end = 0;
        for row in rows {
            let (Some(first), Some(last)) = (row.first(), row.last()) else {
                continue;
            };
            pieces.push((end..first.heading.start, self.out.len()));
            self.out += &old[end..first.heading.start];
            end = last.text.end;
            for (i, part) in row.into_iter().enumerate() {
                self.out += if i > 0 { "\n\n" } else { "" };
                pieces.push((part.heading.clone(), self.out.len()));
                self.out += &old[part.heading];
                self.out += if part.is_apart { "\n\n" } else { "\n" };
                pieces.push((part.text.clone(), self.out.len()));
                self.out += &old[part.text];
            }
            // What comes next is no part of the last text.
            let rest = old[end..].trim_start_matches(['\n', ' ']);
            if !rest.is_empty() {
                self.out += "\n\n";
                end = old.len() - rest.len();
            }
        }
        pieces.push((end..old.len(), self.out.len()));
        self.out += &old[end..];
        pieces.sort_by_key(|p| p.0.start);
        let moved = |at: usize| {
            let i = pieces.partition_point(|p| p.0.start <= at);
            let (was, now) = &pieces[i.checked_sub(1)?];
            was.contains(&at).then(|| now + at - was.start)
        };
        // The gaps between two headings are gone.
        self.gaps.retain_mut(|gap| match moved(gap.0) {
            Some(at) => {
                gap.0 = at;
                true
            }
            None => false,
        });
        let signs = self.signs.iter_mut().map(|s| &mut s.at);
        for at in signs.chain(&mut self.powers) {
            let ends = moved(at.start).zip(moved(at.end.saturating_sub(1)));
            if let Some((start, end)) = ends {
                *at = start..end + 1;
            }
        }
        self.signs.sort_by_key(|s| s.at.start);
        self.powers.sort_by_key(|p| p.start);
        self.gaps.sort_by_key(|g| g.0);
    }

    /// Letters were put in or taken out: everything that points at the text moves along.
    fn shift(&mut self, moved: impl Fn(usize) -> usize) {
        for sign in &mut self.signs {
            sign.at = moved(sign.at.start)..moved(sign.at.end);
        }
        for power in &mut self.powers {
            *power = moved(power.start)..moved(power.end);
        }
        for gap in &mut self.gaps {
            gap.0 = moved(gap.0);
        }
    }

    /// Programs begin their lines further in where one part is inside another, and Python means
    /// something else without that. Their letters are all of one width, as on a typewriter.
    fn indent(&mut self) {
        // Where the letters of each line begin, if they are of one width.
        let mut lines: Vec<Option<Typed>> = vec![];
        let (mut start, mut signs) = (0, self.signs.as_slice());
        for line in self.out.split_inclusive('\n') {
            start += line.len();
            let (here, rest) = signs.split_at(signs.partition_point(|s| s.at.start < start));
            signs = rest;
            if !here.is_empty() {
                lines.push(Typed::of(&self.out, here));
            }
        }
        let mut wide: Vec<(usize, usize)> = vec![];
        let beside = |a: &Option<Typed>, b: &Option<Typed>| match (a, b) {
            // Further up, the next column begins.
            (Some(a), Some(b)) => (a.width - b.width).abs() < a.width * 0.02 && b.y <= a.y,
            _ => false,
        };
        for block in lines.chunk_by(beside) {
            let block: Vec<&Typed> = block.iter().flatten().filter(|l| !l.is_number).collect();
            if block.iter().filter(|l| l.is_sure).count() < 2 {
                continue;
            }
            let left = block.iter().map(|l| l.x).fold(f64::INFINITY, f64::min);
            for line in block {
                let room = ((line.x - left) / line.width).round() as usize;
                // Some programs print the spaces as well.
                let before = &self.out[..line.at];
                let there = before.len() - before.trim_end_matches(' ').len();
                if (there + 1..=60).contains(&room) {
                    wide.push((line.at, room - there));
                }
            }
        }
        for (at, room) in wide.iter().rev() {
            self.out.insert_str(*at, &" ".repeat(*room));
        }
        let rooms: Vec<usize> = wide
            .iter()
            .scan(0, |sum, w| {
                *sum += w.1;
                Some(*sum)
            })
            .collect();
        self.shift(|at| {
            let before = wide.partition_point(|w| w.0 <= at);
            at + before.checked_sub(1).map_or(0, |i| rooms[i])
        });
    }

    /// Put lines between the cells of each table.
    fn write_tables(&mut self) {
        let edits = tables::find(&self.out, &self.signs, &mut self.bars, &self.posts);
        if edits.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.out);
        // Where each piece that stays begins now, and where it began.
        let mut pieces = vec![(0, 0)];
        let mut end = 0;
        for (at, new) in &edits {
            self.out += &old[end..at.start];
            self.out += new;
            end = at.end;
            pieces.push((self.out.len(), end));
        }
        self.out += &old[end..];
        // The spaces that were between two cells are gone.
        self.gaps.retain(|g| {
            let next = edits.partition_point(|e| e.0.end <= g.0);
            edits.get(next).is_none_or(|e| g.0 < e.0.start)
        });
        let moved = |at: usize| {
            let (new, was) = pieces[edits.partition_point(|e| e.0.end <= at)];
            new + at.saturating_sub(was)
        };
        // What ends where a cell ends doesn't go on behind it.
        let signs = self.signs.iter_mut().map(|s| &mut s.at);
        for at in signs.chain(&mut self.powers) {
            *at = moved(at.start)..moved(at.end.saturating_sub(1)) + 1;
        }
        for gap in &mut self.gaps {
            gap.0 = moved(gap.0);
        }
    }

    /// Put each fraction in one piece, on the line it belongs to.
    fn write_fractions(&mut self) {
        let (signs, bars) = (
            std::mem::take(&mut self.signs),
            std::mem::take(&mut self.bars),
        );
        let mut lines: Vec<(usize, f64, f64)> =
            signs.iter().map(|s| (s.at.start, s.y, s.size)).collect();
        let mut found = if bars.is_empty() && !limits::may_have(&self.out) {
            vec![]
        } else {
            fractions::find(&self.out, signs, bars)
        };
        self.write_powers(&mut found, &mut lines);
        if found.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.out);
        let mut gaps = std::mem::take(&mut self.gaps).into_iter().peekable();
        let (mut end, mut last) = (0, None);
        for fraction in found {
            let place = lines.partition_point(|l| l.0 < fraction.at.start);
            // LaTeX has "∑" in one size only, so it can be smaller than the letters beside it.
            // It hangs from the top of the line.
            let large = fraction.text.starts_with(limits::has_limits);
            let room = if large { 1.0 } else { 0.5 };
            let on_line =
                |l: &(usize, f64, f64)| (l.1 - fraction.y).abs() < l.2.max(fraction.size) * room;
            // Right behind another one, it's the line of that one that counts.
            let before = match last.filter(|_| old[end..fraction.at.start].trim().is_empty()) {
                Some(before) => Some(before),
                None => place.checked_sub(1).and_then(|i| lines.get(i).copied()),
            };
            let after = lines.iter().skip(place).find(|l| l.0 >= fraction.at.end);
            // What the PDF printed right before it.
            let mut start = end;
            while let Some((at, wide)) = gaps.next_if(|g| g.0 < fraction.at.start) {
                if at >= start {
                    self.out += &old[start..at];
                    self.gaps.push((self.out.len(), wide));
                    start = at;
                }
            }
            self.out += &old[start..fraction.at.start];
            while gaps.next_if(|g| g.0 < fraction.at.end).is_some() {}
            if fraction.text.is_empty() {
                // It is with its sign already.
                self.out.truncate(self.out.trim_end_matches(EDGES).len());
                let long = self.out.len();
                while self.gaps.pop_if(|g| g.0 >= long).is_some() {}
                let rest = old[fraction.at.end..].trim_start_matches(EDGES);
                end = old.len() - rest.len();
                let next = lines.iter().find(|l| l.0 >= end);
                let on = next.is_some_and(on_line);
                self.out.push(if on { ' ' } else { '\n' });
                continue;
            }
            let raised = before.filter(|_| !large).is_some_and(|l| {
                fraction.size < l.2 * 0.9 && (0.2..1.2).contains(&((fraction.y - l.1) / l.2))
            });
            if raised {
                self.out.truncate(self.out.trim_end_matches(EDGES).len());
                self.out += "^(";
            } else if before.is_some_and(|l| on_line(&l) || is_large(&old[l.0..], &l, &fraction)) {
                let words = self.out.trim_end_matches(EDGES).len();
                let apart = self.out[words..].contains(char::is_whitespace)
                    && !self.out[..words].ends_with(['(', '[', '/']);
                self.out.truncate(words);
                self.out.push_str(if apart { " " } else { "" });
                if !apart && self.out.ends_with(char::is_alphanumeric) {
                    self.out.push(' ');
                }
            } else if before.is_some()
                && !self.out.ends_with(['\n', '^'])
                && !self.out.ends_with("| ")
            {
                self.out.truncate(self.out.trim_end().len());
                self.out.push('\n');
            }
            // The gaps whose space is gone.
            let long = self.out.len();
            while self.gaps.pop_if(|g| g.0 >= long).is_some() {}
            self.out += &fraction.text;
            self.out += if raised { ")" } else { "" };
            end = fraction.at.end;
            last = Some((fraction.at.start, fraction.y, fraction.size));
            if after.is_some_and(|l| on_line(l) || is_large(&old[l.0..], l, &fraction)) {
                let rest = old[end..].trim_start_matches(EDGES);
                let from = old.len() - rest.len();
                let apart = old[end..from].contains(char::is_whitespace);
                let sign = rest.starts_with([',', '.', ';', ':', ')']);
                if apart && !sign || rest.starts_with(char::is_alphanumeric) {
                    self.out.push(' ');
                }
                end = from;
            }
        }
        for (at, wide) in gaps {
            if at >= end {
                self.out += &old[end..at];
                self.gaps.push((self.out.len(), wide));
                end = at;
            }
        }
        self.out += &old[end..];
    }

    /// Remember the thin lines from left to right, and those that go up.
    fn draw(&mut self, at: &Transform, path: &Path) {
        let on_page = |x: f64, y: f64| {
            (
                x * at.m11 + y * at.m21 + at.m31,
                x * at.m12 + y * at.m22 + at.m32,
            )
        };
        let mut pen = None;
        for op in &path.ops {
            let (one, other) = match *op {
                PathOp::MoveTo(x, y) => {
                    pen = Some(on_page(x, y));
                    continue;
                }
                PathOp::LineTo(x, y) => {
                    let to = on_page(x, y);
                    let Some(from) = pen.replace(to) else {
                        continue;
                    };
                    (from, to)
                }
                PathOp::Rect(x, y, wide, high) => (on_page(x, y), on_page(x + wide, y + high)),
                _ => {
                    pen = None;
                    continue;
                }
            };
            let (wide, high) = ((one.0 - other.0).abs(), (one.1 - other.1).abs());
            if wide > 2. && high < 1.6 && high < wide / 3. {
                self.bars.push(Bar {
                    from: one.0.min(other.0),
                    to: one.0.max(other.0),
                    y: (one.1 + other.1) / 2.,
                });
            } else if high > 2. && wide < 1.6 && wide < high / 3. {
                self.posts.push(Post {
                    x: (one.0 + other.0) / 2.,
                    from: one.1.min(other.1),
                    to: one.1.max(other.1),
                });
            }
        }
    }

    /// Write a sign where it belongs in the text.
    fn put(&mut self, at: &Transform, width: f64, size: f64, letters: &str) {
        // Many PDFs have this sign for every hyphen. One that isn't printed takes no room.
        let mut letters = if letters == "\u{ad}" && width > 0.0 {
            "-"
        } else {
            rtl::with_spaces(letters, width)
        };
        let (here, way) = ((at.m31, at.m32), Way::of(at));
        let size = size * (at.m11 * at.m22 - at.m12 * at.m21).abs().sqrt();
        // Browsers write a space where a long word may be split but isn't, and go on at the same place.
        let near = |a: (f64, f64)| (a.0 - here.0).hypot(a.1 - here.1) < size * 0.02;
        if let Some((start, place)) = self.space.take()
            && letters != " "
            && near(start)
            && place + 1 == self.out.len()
        {
            self.out.pop();
            self.last = Some((here, way));
        }
        if letters == " " && self.last.is_some_and(|(end, _)| near(end)) {
            self.space = Some((here, self.out.len()));
        }
        if self.is_there(letters, here, size, way) {
            return;
        }
        let (x, down) = way.see(here);
        if self.moved {
            let last = self.last.filter(|(_, last)| last.is_like(way));
            if last.is_none() && self.last.is_some() {
                self.out.push('\n');
            }
            let (end, before) = last.map_or((f64::INFINITY, 0.0), |(end, _)| way.see(end));
            let gap = x - end;
            let place = self.next_place(gap, (x, down), size, way);
            let is_begun = gap < size * 1.5 && self.is_large_first(letters, before - down, size);
            let place = place.filter(|_| letters != "•" && !is_begun);
            if place != Some(self.place) {
                // "log_2 8" and "log_28" are two things.
                let below = self.place == Place::Lowered && self.power.is_some();
                if below
                    && place == Some(Place::Line)
                    && self.out.ends_with(char::is_alphanumeric)
                    && letters.starts_with(char::is_alphanumeric)
                {
                    self.out.push(' ');
                }
                self.end_power();
            }
            if place != Some(Place::Lowered) {
                self.end_below();
            }
            let mut marked = false;
            match (self.place, place) {
                (_, None) if is_begun => {
                    self.out.truncate(self.out.trim_end().len());
                    marked = true;
                }
                (_, None) => {
                    let far = (down - before).abs();
                    let empty = (far > size * 1.5).then_some(self.out.len());
                    if empty.is_some() {
                        self.out.push('\n');
                    }
                    let up = before - down;
                    let is_heading = far > size * 0.5 && self.is_heading_beside(gap, letters, size);
                    if is_heading {
                        // On the left, the new line comes below.
                        let lines = if gap > 0.0 { "\n\n" } else { "\n" };
                        self.out += &lines[usize::from(empty.is_some())..];
                    } else if gap >= 0.0 && self.is_new_part((gap, up), letters, size) {
                        self.out += if empty.is_some() { "\n" } else { "\n\n" };
                    } else if gap > size && up > size * 0.5 && self.is_next_box(letters) {
                        if empty.is_none() {
                            self.out.push('\n');
                        }
                        self.beside.push(self.out.len());
                    }
                    // "a." of a list inside another one begins behind the end of a short point.
                    let is_below = (size * 0.95..size * 2.5).contains(&-up);
                    // The number of a slide on the right can be printed before the course on the left.
                    let is_left = gap < -size * 5.0
                        && letters
                            .starts_with(|c: char| c.is_alphanumeric() && !rtl::from_right(c))
                        && !self
                            .out
                            .ends_with(|c: char| c == '\n' || rtl::from_right(c));
                    if gap < 0.0 && far > size * 0.5
                        || is_left
                        || is_below && !self.out.ends_with('\n')
                    {
                        self.out.push('\n');
                        self.steps.push((far, empty));
                    }
                }
                // Below and above the same letter.
                (Place::Lowered, Some(Place::Raised)) if self.is_over(x, size, way) => {
                    self.out.truncate(self.out.trim_end().len());
                    let long = self.out.len();
                    while self.gaps.pop_if(|g| g.0 >= long).is_some() {}
                    self.out.push('^');
                    self.power = Some(self.out.len());
                    marked = true;
                }
                (Place::Line | Place::Lowered, Some(Place::Raised)) => {
                    if letters == "o" && self.out.trim_end().ends_with(|c: char| c.is_ascii_digit())
                    {
                        letters = "°";
                    } else if is_power(&self.out, letters) {
                        self.out.push('^');
                        self.power = Some(self.out.len());
                        marked = true;
                    } else if self.out.ends_with(|c: char| c.is_ascii_digit()) {
                        self.unsure = Some(self.out.len());
                        marked = true;
                    }
                }
                (Place::Raised, Some(Place::Lowered)) => self.out.push('_'),
                // The 2 of "e^(−x^2)".
                (Place::Raised, Some(Place::Raised)) => {
                    if let Some((y, large, above)) = &mut self.height {
                        let was = std::mem::replace(
                            above,
                            size < *large * 0.9 && *y - down > *large * 0.2,
                        );
                        let sign = |c: char| c.is_alphanumeric() || "+-−(".contains(c);
                        if *above
                            && !was
                            && letters.starts_with(sign)
                            && self.out.ends_with(char::is_alphanumeric)
                        {
                            self.out.push('^');
                            marked = true;
                        }
                    }
                }
                (Place::Line, Some(Place::Lowered)) if office::is_base(&self.out, letters) => {
                    self.out.push('_');
                    self.power = Some(self.out.len());
                    marked = true;
                }
                (Place::Line, Some(Place::Lowered)) => {
                    let on = |c: char| c.is_alphabetic() || c == '′';
                    self.below = self.out.ends_with(on).then_some(self.out.len());
                }
                _ => {}
            }
            // Where lines are stretched to fill the paper, there is a gap next to every space too.
            let has_space = self.out.ends_with(' ') || letters.starts_with(' ');
            let stretched = has_space && gap < size;
            if gap > size * 0.1 && !marked && !stretched && !self.out.ends_with('\n') {
                self.gaps.push((self.out.len(), gap / size));
                self.out.push(' ');
            }
            if place == Some(Place::Raised) && self.place != Place::Raised {
                self.height = Some((down, size, false));
            }
            self.place = place.unwrap_or_default();
            if self.place == Place::Line {
                self.line = (here, size);
            }
        }
        let wide = width * size;
        let mut start = self.out.len();
        if let Some(letters) = self.on_last(letters, here.0, wide, way) {
            start = self.signs.pop().map_or(start, |s| s.at.start);
            self.out.truncate(start);
            self.out += &letters;
        } else {
            self.out += letters;
        }
        self.moved = false;
        if way.0 > 0.99 && !letters.trim().is_empty() {
            self.signs
                .push(Sign::new(start..self.out.len(), here, wide, size));
        }
        let end = (here.0 + wide * way.0, here.1 + wide * way.1);
        if self.place == Place::Line {
            self.base = end;
        }
        self.last = Some((end, way));
    }

    /// The last sign and this one as one letter, when the last one is an accent or a stroke that
    /// is printed on top of it. LaTeX does that with "x̄", "p̂" and "≠".
    fn on_last(&self, letters: &str, x: f64, wide: f64, way: Way) -> Option<String> {
        let last = self.signs.last()?;
        if way.0 < 0.99 || last.at.end != self.out.trim_end().len() || last.y != self.last?.0.1 {
            return None;
        }
        let mark = match self.out.get(last.at.clone())? {
            "\u{338}" => '\u{338}',
            sign => mark_of(sign)?,
        };
        let mut signs = letters.chars();
        let (sign, None) = (signs.next()?, signs.next()) else {
            return None;
        };
        let middle = (last.from + last.to) / 2.;
        let on = (x - wide * 0.3..x + wide * 1.3).contains(&middle);
        let fits = sign.is_alphabetic() != (mark == '\u{338}');
        (on && fits && !sign.is_whitespace()).then(|| [sign, mark].into_iter().nfc().collect())
    }

    /// Is this letter on the page at this place already? Some programs print a word twice to make it
    /// bold, or to give it a shadow.
    fn is_there(&mut self, letters: &str, here: Point, size: f64, way: Way) -> bool {
        const FAR: usize = 300;
        if letters == " " && self.again.is_some() {
            return true;
        }
        let back = self.last.is_some_and(|(end, last)| {
            last.is_like(way) && way.see(here).0 < way.see(end).0 - size * 0.1
        });
        let is_same = |s: &Sign| {
            self.out.get(s.at.clone()) == Some(letters)
                && (s.from - here.0).abs() < size * 0.08
                && (s.y - here.1).abs() < size * 0.08
        };
        let next = self
            .again
            .filter(|i| self.signs.get(*i).is_some_and(is_same));
        let found = next.or_else(|| {
            let some = back && way.0 > 0.99;
            let from = self.signs.len().saturating_sub(FAR);
            let found = self.signs[from..]
                .iter()
                .rposition(is_same)
                .filter(|_| some)?;
            Some(from + found)
        });
        self.again = found.map(|i| i + 1);
        found.is_some()
    }

    /// Further to the right, does something else begin here? It can be the top of the next column,
    /// where a sentence can go on, or a heading in the middle below a short line.
    fn is_new_part(&self, (gap, up): (f64, f64), letters: &str, size: f64) -> bool {
        let last = self.out.trim_end().lines().next_back().unwrap_or("");
        let is_whole = last.ends_with(['.', '!', '?', ':', ';', '…', '。']);
        let larger = size - self.line.1;
        if letters.starts_with(char::is_lowercase) {
            false
        } else if up < 0.0 {
            up < -size * 1.5 && (is_whole || larger > size * 0.1)
        } else {
            // The cells of a table can have a few lines too.
            let is_short = last.split_whitespace().count() < 6;
            // A list ends where its next line would be higher up.
            let is_point = last
                .trim_start()
                .starts_with(['•', '◦', '▪', '–', '●', '○']);
            larger > size * 0.1 && up > size * 1.5
                || is_point && up > size * 0.5 && gap > size
                || up > size * 5.0 && (is_whole || is_short || larger.abs() > size * 0.05)
        }
    }

    /// Is this the first letter of a heading next to a note in the margin, or next to a box on the right?
    /// Both are printed before the heading, and stand in smaller letters.
    fn is_heading_beside(&self, gap: f64, letters: &str, size: f64) -> bool {
        let last = self.out.trim_end().lines().next_back().unwrap_or("");
        let in_words = |words: &str| words.chars().filter(|c| c.is_alphabetic()).count() > 2;
        letters.starts_with(char::is_uppercase)
            && size - self.line.1 > size * 0.2
            && in_words(last)
            && (gap > size || gap < -size)
    }

    /// Is the last letter the large first one of a paragraph, and is this the next one of its word?
    /// "A" and "I" can be words themselves.
    fn is_large_first(&self, letters: &str, up: f64, size: f64) -> bool {
        let last = self.out.trim_end().lines().next_back().unwrap_or("").trim();
        let mut signs = last.chars();
        let is_first = signs
            .next()
            .is_some_and(|c| c.is_uppercase() && !"AI".contains(c));
        is_first
            && signs.next().is_none()
            && letters.starts_with(char::is_lowercase)
            && self.line.1 > size * 2.2
            && up > size * 0.5
    }

    /// Can a box begin here, next to the last one? In a row of a table the last line can also be the rest
    /// of a sentence.
    fn is_next_box(&self, letters: &str) -> bool {
        let last = self.out.trim_end().lines().next_back().unwrap_or("");
        let begins = |words: &str| words.starts_with(|c: char| c.is_uppercase() || c.is_numeric());
        begins(letters) && (self.out.ends_with('\n') || begins(last))
    }

    /// Does this start right behind the last letter of the line, where something else is already?
    fn is_over(&self, x: f64, size: f64, way: Way) -> bool {
        (x - way.see(self.base).0).abs() < size * 0.15
    }

    /// "e^x−1" would be another number than "e^(x−1)".
    /// Write `sign` in front of the small letters that begin here.
    fn mark(&mut self, start: usize, sign: char) {
        self.out.insert(start, sign);
        for sign in self.signs.iter_mut().rev() {
            if sign.at.start < start {
                break;
            }
            sign.at = sign.at.start + 1..sign.at.end + 1;
        }
        for gap in self.gaps.iter_mut().filter(|g| g.0 >= start) {
            gap.0 += 1;
        }
    }

    /// "x_(n+1)" is another number than "xn+1", "H2O" and "x1" read well without a sign.
    fn end_below(&mut self) {
        let Some(start) = self.below.take() else {
            return;
        };
        let small = self.out.get(start..).map(str::trim_end);
        if let Some(long) = small.filter(|s| office::is_index(s)).map(str::len) {
            self.mark(start, '_');
            if fractions::has_steps(&self.out[start + 1..start + 1 + long]) {
                self.powers.push(start + 1..start + 1 + long);
            }
        }
    }

    fn end_power(&mut self) {
        if let Some(start) = self.unsure.take()
            && self
                .out
                .get(start..)
                .is_some_and(crate::office::is_variable)
        {
            self.mark(start, '^');
            self.power = Some(start + 1);
        }
        let Some(start) = self.power.take() else {
            return;
        };
        let Some(power) = self.out.get(start..).map(str::trim_end) else {
            return;
        };
        if fractions::has_steps(power) {
            self.powers.push(start..start + power.len());
        }
    }

    /// Put brackets around the powers that need them. Fractions have their own.
    fn write_powers(&mut self, found: &mut [Fraction], lines: &mut [(usize, f64, f64)]) {
        let mut powers = std::mem::take(&mut self.powers);
        powers.retain(|p| {
            !found
                .iter()
                .any(|f| f.at.start < p.end && p.start <= f.at.end)
        });
        for power in powers.iter().rev() {
            self.out.insert(power.end, ')');
            self.out.insert(power.start, '(');
        }
        let moved = |at: usize| {
            let begun = powers.partition_point(|p| p.start <= at);
            at + begun + powers.partition_point(|p| p.end <= at)
        };
        for fraction in found {
            fraction.at = moved(fraction.at.start)..moved(fraction.at.end);
        }
        for line in lines {
            line.0 = moved(line.0);
        }
        for gap in &mut self.gaps {
            gap.0 = moved(gap.0);
        }
    }

    /// Where a sign is, if it still belongs to the line. `gap` is how far it is from the last one.
    fn next_place(&self, gap: f64, (x, down): Point, size: f64, way: Way) -> Option<Place> {
        let (line, large) = self.line;
        let up = (way.see(line).1 - down) / large;
        // With both, the second one starts below or above the first.
        // Next to a slanted letter, the lower one stands a little further to the left.
        let slanted = self.place == Place::Raised
            && (0.0..0.6).contains(&((way.see(self.base).0 - x) / large));
        let both = self.place != Place::Line && (slanted || self.is_over(x, large, way));
        let next_to = both || (-0.8..0.3).contains(&(gap / large));
        let small = size < large * 0.9;
        if next_to && small && (0.12..0.8).contains(&up) {
            Some(Place::Raised)
        } else if next_to && small && (-0.5..-0.04).contains(&up) {
            Some(Place::Lowered)
        } else if self.place != Place::Line && up.abs() < 0.04 && gap > -large * 0.3 {
            Some(Place::Line)
        } else {
            None
        }
    }
}

/// A line with letters of one width.
struct Typed {
    /// Its first letter, in the text and on the page.
    at: usize,
    x: f64,
    y: f64,
    width: f64,
    /// Are there words in it, with narrow and wide letters? In most fonts all digits have one width
    /// too, and an address of a website has no words.
    is_sure: bool,
    is_number: bool,
}

impl Typed {
    fn of(text: &str, line: &[Sign]) -> Option<Self> {
        let read = |s: &Sign| text.get(s.at.clone()).unwrap_or("");
        let last = line.last()?;
        let width = last.to - last.from;
        let same = |s: &Sign| ((s.to - s.from) - width).abs() < width * 0.02 && s.size == last.size;
        // The number of the line can have another font.
        let begin = line.iter().rposition(|s| !same(s)).map_or(0, |i| i + 1);
        let digit = |s: &Sign| read(s).chars().all(|c| c.is_ascii_digit());
        let first = line.get(begin)?;
        let has = |signs: &str| line[begin..].iter().any(|s| signs.contains(read(s)));
        line[..begin].iter().all(digit).then(|| Self {
            at: first.at.start,
            x: first.from,
            y: first.y,
            width,
            is_number: line.iter().all(digit),
            is_sure: text[first.at.start..last.at.end].contains(' ')
                && has("fijlrt.,;:()[]'")
                && has("mwMW_=+<>#"),
        })
    }
}

/// Gaps in a program that are smaller than this aren't spaces.
const NO_SPACE: f64 = 0.45;

/// Is this a line of a program? LaTeX gives every letter of one the same room, so narrow letters
/// are apart: "p r i n t ( 1 )". Its spaces are wider than those of other text.
fn is_code(line: &str, gaps: &[(usize, f64)]) -> bool {
    if gaps.len() < 4 || !line.is_ascii() {
        return false;
    }
    let mut run = 0;
    gaps.windows(2).any(|two| {
        let [(from, first), (to, second)] = [two[0], two[1]];
        let one_letter = to == from + 2 && line.as_bytes()[from + 1].is_ascii_lowercase();
        run = if one_letter && first < 0.25 && second < NO_SPACE {
            run + 1
        } else {
            0
        };
        run >= 3
    })
}

/// A line of a program without the gaps that aren't spaces.
fn code(line: &str, gaps: &[(usize, f64)]) -> String {
    let mut out = String::with_capacity(line.len());
    let mut from = 0;
    for (at, _) in gaps.iter().filter(|g| g.1 < NO_SPACE) {
        out += &line[from..*at];
        from = at + 1;
    }
    out + &line[from..]
}

/// The words of a line such as "O S M O S I S", a heading with room between its letters. `gaps`
/// are the spaces that aren't in the PDF itself. `None` for all other lines.
fn spaced_out(line: &str, gaps: &[(usize, f64)]) -> Option<String> {
    let mut narrow: Vec<f64> = gaps.iter().map(|g| g.1).filter(|g| *g < 0.5).collect();
    if narrow.len() < 5 {
        return None;
    }
    narrow.sort_by(f64::total_cmp);
    // Words are further apart than their letters.
    let most = narrow[narrow.len() / 2] + 0.12;
    let (mut words, mut from) = (String::new(), 0);
    let (mut pieces, mut signs, mut letters) = (0, 0, 0);
    let ends = gaps.iter().copied().chain([(line.len(), f64::INFINITY)]);
    for (at, wide) in ends {
        let piece = &line[from..at];
        pieces += usize::from(!piece.trim().is_empty());
        signs += piece.chars().filter(|c| !c.is_whitespace()).count();
        letters += piece.chars().filter(|c| c.is_alphabetic()).count();
        words += piece;
        if wide > most && at < line.len() {
            words.push(' ');
        }
        from = (at + 1).min(line.len());
    }
    // Letters that are pushed together, such as "TO", make a piece of two. In a formula or a row
    // of a table there are other signs, or no word comes out.
    let alone = signs * 5 <= pieces * 7;
    let word = words.split_whitespace().any(|w| w.chars().count() >= 4);
    (letters >= 6 && letters * 5 >= signs * 4 && alone && word).then_some(words)
}

/// What stands between the pieces of a formula that came apart.
const EDGES: [char; 4] = ['\n', ' ', '^', '_'];

/// LaTeX hangs large signs from the top of the line, so where they are says little.
fn is_large(from: &str, &(_, y, size): &(usize, f64, f64), fraction: &Fraction) -> bool {
    from.starts_with(['∫', '∑', '∏', '(', '[', '{', '|', '∮'])
        && (y - fraction.y).abs() < size * 2.5
}

/// Do these small letters above the line mean something else there?
fn is_power(before: &str, letters: &str) -> bool {
    let (Some(last), Some(first)) = (before.chars().last(), letters.chars().next()) else {
        return false;
    };
    let high = office::piece(last).is_some();
    let on = last.is_alphanumeric() || high || matches!(last, ')' | ']' | '}' | '|');
    // The number of a source or a footnote stands behind these too.
    let behind = first.is_ascii_digit() && matches!(last, '.' | ',' | ';' | '%' | '"' | '”' | '’');
    let number = first.is_ascii_digit() || matches!(first, '+' | '-' | '−' | '–');
    // Behind a number it depends on all of them: see `office::is_variable`.
    let letter = first.is_alphabetic() && !last.is_numeric();
    // The number of an example: "x^(i)" would read as a function without it.
    behind || on && (number || letter || first == '(')
}

impl OutputDev for Text {
    fn output_character(
        &mut self,
        at: &Transform,
        width: f64,
        _: f64,
        size: f64,
        letters: &str,
    ) -> Result<(), OutputError> {
        let is_accent = Way::of(at).0 > 0.99 && mark_of(letters).is_some();
        if let Some(accent) = self.accent.take() {
            let near = size * at.m11.abs() * 0.02;
            if is_accent || (accent.at.m32 - at.m32).abs() > near {
                self.above.push(accent);
                self.moved = true;
            } else {
                let moved = std::mem::replace(&mut self.moved, accent.moved);
                self.put(&accent.at, accent.width, accent.size, &accent.sign);
                self.moved = moved;
            }
        }
        if is_accent {
            self.accent = Some(Accent {
                at: *at,
                width,
                size,
                sign: letters.to_string(),
                moved: self.moved,
                place: self.out.len(),
            });
            self.moved = false;
        } else {
            self.put(at, width, size, letters);
        }
        Ok(())
    }

    fn begin_page(
        &mut self,
        _: u32,
        _: &MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        self.moved = true;
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn stroke(
        &mut self,
        at: &Transform,
        _: &ColorSpace,
        _: &[f64],
        path: &Path,
    ) -> Result<(), OutputError> {
        self.draw(at, path);
        Ok(())
    }
    fn fill(
        &mut self,
        at: &Transform,
        _: &ColorSpace,
        _: &[f64],
        path: &Path,
    ) -> Result<(), OutputError> {
        self.draw(at, path);
        Ok(())
    }
}

/// What puts this accent on the letter in front of it.
fn mark_of(accent: &str) -> Option<char> {
    Some(match accent {
        "¯" | "\u{304}" => '\u{304}',
        "ˆ" | "\u{302}" => '\u{302}',
        "˜" | "\u{303}" => '\u{303}',
        "˙" | "\u{307}" => '\u{307}',
        "¨" | "\u{308}" => '\u{308}',
        "\u{20d7}" => '\u{20d7}',
        _ => return None,
    })
}

/// Is this a title that goes on in the next line? "Cell biology" and "Lecture 5" are two.
fn is_cut(line: &str, next: &str) -> bool {
    const IN_THE_MIDDLE: [&str; 24] = [
        "a", "an", "and", "at", "by", "for", "from", "in", "into", "is", "its", "of", "on", "or",
        "the", "their", "to", "vs", "vs.", "with", "&", "der", "und", "de",
    ];
    let last = line.split_whitespace().next_back().unwrap_or("");
    // "Hepatitis A" is whole.
    let is_open =
        last != "A" && IN_THE_MIDDLE.contains(&&*last.to_lowercase()) || last.ends_with(',');
    let goes_on = next.trim_start().starts_with(char::is_lowercase);
    // What a hyphen cuts is put together later.
    !last.ends_with(['.', '!', '?', ':', ';', '-', '\u{ad}', '\u{2010}'])
        && (goes_on || is_open)
        && !next.contains('@')
        && !next.contains("://")
        && !next.starts_with("www.")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Print these words with letters of 10 by 5, the page turned by this many degrees.
    fn turned(degrees: f64, words: &[(f64, f64, &str)]) -> String {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let mut text = Text::new();
        for &(x, y, word) in words {
            text.begin_word().unwrap();
            for (i, letter) in word.chars().enumerate() {
                let x = x + 5.0 * i as f64;
                let (right, up) = (x * cos - y * sin + 300.0, x * sin + y * cos + 400.0);
                let at = Transform::row_major(cos, sin, -sin, cos, right, up);
                text.output_character(&at, 0.5, 0.0, 10.0, &letter.to_string())
                    .unwrap();
            }
        }
        text.finish().trim().to_string()
    }

    /// Print these letters one by one, each this far from the last.
    fn one_by_one(letters: &[(f64, &str)]) -> String {
        let (mut text, mut x) = (Text::new(), 0.0);
        for (gap, letter) in letters {
            x += gap * 10.0;
            text.begin_word().unwrap();
            let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, 100.0);
            text.output_character(&at, 0.5, 0.0, 10.0, letter).unwrap();
            x += 5.0;
        }
        text.finish().trim().to_string()
    }

    #[test]
    fn what_is_printed_further_left_is_no_part_of_the_word() {
        let page = [(0., 50., "Title"), (200., 0., "3"), (0., 0., "BIO 101")];
        assert_eq!(turned(0., &page), "Title\n3\nBIO 101");
        let word = [(0., 0., "3"), (2., 0., "4")];
        assert_eq!(turned(0., &word), "34");
    }

    #[test]
    fn a_letter_above_a_number_is_a_power_unless_it_counts() {
        let print = |number: &str, above: &str, behind: &str| {
            let (mut text, mut x) = (Text::new(), 0.0);
            for (letters, y, size) in [(number, 0.0, 10.0), (above, 4.0, 7.0), (behind, 0.0, 10.0)]
            {
                text.begin_word().unwrap();
                for letter in letters.chars() {
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, 100.0 + y);
                    text.output_character(&at, 0.5, 0.0, size, &letter.to_string())
                        .unwrap();
                    x += 0.5 * size;
                }
            }
            text.finish().trim().to_string()
        };
        for (above, read) in [
            ("n", "2^n = 8"),
            ("kt", "2^kt = 8"),
            ("n+1", "2^(n+1) = 8"),
            ("nd", "2nd = 8"),
            ("e", "2e = 8"),
            ("ième", "2ième = 8"),
            ("a", "2a = 8"),
        ] {
            assert_eq!(print("2", above, " = 8"), read);
        }
        assert_eq!(print("10", "m", ""), "10^m");
    }

    #[test]
    fn a_power_can_have_its_own_power() {
        let print = |letters: &[(&str, f64, f64)]| {
            let (mut text, mut x) = (Text::new(), 0.0);
            for &(letters, y, size) in letters {
                text.begin_word().unwrap();
                for letter in letters.chars() {
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, 100.0 + y);
                    text.output_character(&at, 0.5, 0.0, size, &letter.to_string())
                        .unwrap();
                    x += 0.5 * size;
                }
            }
            text.finish().trim().to_string()
        };
        let whole = [("e", 0.0, 10.0), ("−x", 3.6, 7.0), ("2", 6.4, 5.0)];
        assert_eq!(print(&whole), "e^(−x^2)");
        let more = [("+y", 3.6, 7.0), ("3", 6.4, 5.0), (" = 0", 0.0, 10.0)];
        assert_eq!(print(&[&whole[..], &more].concat()), "e^(−x^2+y^3) = 0");
        // All of one size.
        let flat = [("x", 0.0, 10.0), ("12", 3.6, 7.0), (" = 0", 0.0, 10.0)];
        assert_eq!(print(&flat), "x^12 = 0");
    }

    #[test]
    fn a_heading_with_room_between_its_letters_has_words() {
        let spread = |words: &str, gap: f64, space: f64| {
            let mut wide = 0.0;
            let mut letters = vec![];
            for (i, letter) in words.char_indices() {
                if letter == ' ' {
                    wide = space;
                } else {
                    letters.push((gap + wide, &words[i..i + letter.len_utf8()]));
                    wide = 0.0;
                }
            }
            one_by_one(&letters)
        };
        assert_eq!(spread("THE CELL CYCLE", 0.2, 0.3), "THE CELL CYCLE");
        assert_eq!(
            spread("Chapter 10: Énergie", 0.12, 0.25),
            "Chapter 10: Énergie"
        );
        // "TO" is pushed together.
        let mut letters: Vec<(f64, &str)> = "P H O T O N S".split(' ').map(|l| (0.2, l)).collect();
        letters[4].0 = 0.05;
        assert_eq!(one_by_one(&letters), "PHOTONS");
        // A space of the PDF itself stays.
        letters.extend([(0.2, " "), (0.2, "I"), (0.2, "I")]);
        assert_eq!(one_by_one(&letters), "PHOTONS II");
        // The columns of a table, a formula, and answers to choose from.
        assert_eq!(spread("ABCDEFGH", 2.0, 0.0), "A B C D E F G H");
        assert_eq!(spread("a+b=c+d=e+f", 0.2, 0.0), "a + b = c + d = e + f");
        assert_eq!(spread("ABCDE", 0.3, 0.0), "A B C D E");
    }

    #[test]
    fn a_fraction_goes_on_the_line_it_belongs_to() {
        let mut text = Text::new();
        let mut print = |x: f64, y: f64, word: &str| {
            text.begin_word().unwrap();
            for (i, letter) in word.chars().enumerate() {
                let x = x + 5.0 * i as f64;
                let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, y);
                text.output_character(&at, 0.5, 0.0, 10.0, &letter.to_string())
                    .unwrap();
            }
        };
        print(0.0, 100.0, "v = ");
        print(20.0, 106.0, "a+b");
        print(25.0, 93.0, "c");
        print(40.0, 100.0, "and more");
        print(0.0, 60.0, "The next line");
        let path = Path {
            ops: vec![PathOp::Rect(20.0, 102.3, 15.0, 0.4)],
        };
        text.draw(&Transform::identity(), &path);
        assert_eq!(
            text.finish().trim(),
            "v = (a+b)/c and more\n\nThe next line"
        );
    }

    #[test]
    fn an_essay_with_double_spacing_has_no_empty_line_behind_every_line() {
        let print = |lines: &[f64]| {
            let (mut text, mut y) = (Text::new(), 700.0);
            for down in lines {
                y -= down;
                text.begin_word().unwrap();
                let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, 50.0, y);
                text.output_character(&at, 0.5, 0.0, 10.0, "a").unwrap();
            }
            text.finish().trim().to_string()
        };
        let essay = [0.0, 24.0, 24.0, 24.0, 24.0, 36.0, 24.0, 24.0, 24.0, 24.0];
        assert_eq!(print(&essay), "a\na\na\na\na\n\na\na\na\na\na");
        // Nothing says that these belong together.
        let boxes = [0.0, 24.0, 40.0, 31.0, 80.0, 24.0, 55.0, 31.0, 62.0, 18.0];
        assert_eq!(print(&boxes).matches("\n\n").count(), 9);
    }

    #[test]
    fn small_signs_above_the_line_are_numbers_of_sources_and_degrees() {
        let print = |words: &[(f64, f64, f64, &str)]| {
            let mut text = Text::new();
            for (x, y, size, word) in words {
                text.begin_word().unwrap();
                for (i, letter) in word.chars().enumerate() {
                    let x = x + size * 0.5 * i as f64;
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, *y);
                    text.output_character(&at, 0.5, 0.0, *size, &letter.to_string())
                        .unwrap();
                }
            }
            text.finish().trim().to_string()
        };
        let source = [(0.0, 100.0, 10.0, "by 49%"), (30.0, 104.0, 6.0, "10. ")];
        assert_eq!(print(&source), "by 49%^10.");
        let words = [(0.0, 100.0, 10.0, "cost."), (25.0, 104.0, 6.0, "11")];
        assert_eq!(print(&words), "cost.^11");
        let heat = [
            (0.0, 100.0, 10.0, "37 "),
            (15.0, 104.0, 6.0, "o"),
            (18.0, 100.0, 10.0, "C"),
        ];
        assert_eq!(print(&heat), "37 °C");
        let words = [(0.0, 100.0, 10.0, "n"), (5.0, 104.0, 6.0, "o")];
        assert_eq!(print(&words), "n^o");
    }

    #[test]
    fn a_power_above_an_index_stays_on_the_line() {
        let print = |words: &[(f64, f64, f64, &str)]| {
            let mut text = Text::new();
            for (x, y, size, word) in words {
                text.begin_word().unwrap();
                for (i, letter) in word.chars().enumerate() {
                    let x = x + size * 0.5 * i as f64;
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, *y);
                    text.output_character(&at, 0.5, 0.0, *size, &letter.to_string())
                        .unwrap();
                }
            }
            text.finish().trim().to_string()
        };
        let latex = [
            (0.0, 100.0, 10.0, "b"),
            (5.0, 104.0, 6.0, "t−1"),
            (5.0, 97.0, 6.0, "2"),
            (15.0, 100.0, 10.0, "=1"),
        ];
        assert_eq!(print(&latex), "b^(t−1)_2 =1");
        let word = [
            (0.0, 100.0, 10.0, "b"),
            (5.0, 97.0, 6.0, "max "),
            (5.0, 104.0, 6.0, "2"),
            (18.0, 100.0, 10.0, "=1"),
        ];
        assert_eq!(print(&word), "bmax^2 =1");
        let example = [(0.0, 100.0, 10.0, "x"), (5.0, 104.0, 6.0, "(i)")];
        assert_eq!(print(&example), "x^(i)");
        let charge = [(0.0, 100.0, 10.0, "Ca"), (10.0, 104.0, 6.0, "2+")];
        assert_eq!(print(&charge), "Ca^2+");
        // Below the line, only where it would be another number without a mark.
        let below = |one, small, next| {
            print(&[
                (0.0, 100.0, 10.0, one),
                (20.0, 97.0, 6.0, small),
                (29.0, 100.0, 10.0, next),
            ])
        };
        assert_eq!(below("1010", "2", " = 10"), "1010_2 = 10");
        assert_eq!(
            print(&[
                (0.0, 100.0, 10.0, "log"),
                (15.0, 97.0, 6.0, "2"),
                (18.0, 100.0, 10.0, "8")
            ]),
            "log_2 8"
        );
        assert_eq!(
            print(&[
                (0.0, 100.0, 10.0, "lim"),
                (15.0, 97.0, 6.0, "x→0"),
                (24.0, 100.0, 10.0, " x")
            ]),
            "lim_(x→0) x"
        );
        assert_eq!(
            print(&[
                (0.0, 100.0, 10.0, "H"),
                (5.0, 97.0, 6.0, "2"),
                (8.0, 100.0, 10.0, "O")
            ]),
            "H2O"
        );
        assert_eq!(below("in F", "n−1", " = 1"), "in F_(n−1) = 1");
        assert_eq!(below("rate", "−1", " = 1"), "rate_−1 = 1");
        assert_eq!(below("in x", "max", " = 1"), "in xmax = 1");
    }

    #[test]
    fn a_program_has_its_words() {
        let line = "S e r i a l . p r i n t ( 1 0 ) ; i n t\n";
        let mut gaps: Vec<(usize, f64)> = (0..19).map(|i| (2 * i + 1, 0.13)).collect();
        gaps[16].1 = 0.7;
        assert!(is_code(line, &gaps));
        assert_eq!(code(line, &gaps), "Serial.print(10); int\n");
        let formula = "a b + c d = 1\n";
        let gaps: Vec<(usize, f64)> = (0..6).map(|i| (2 * i + 1, 0.17)).collect();
        assert!(!is_code(formula, &gaps));
    }

    #[test]
    fn a_word_that_is_printed_twice_is_there_once() {
        let print = |words: &[(f64, &str)]| {
            let mut text = Text::new();
            for (x, word) in words {
                text.begin_word().unwrap();
                for (i, letter) in word.chars().enumerate() {
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x + 5.0 * i as f64, 100.0);
                    text.output_character(&at, 0.5, 0.0, 10.0, &letter.to_string())
                        .unwrap();
                }
            }
            text.finish().trim().to_string()
        };
        assert_eq!(
            print(&[(0.0, "Cell wall"), (0.4, "Cell wall"), (45.0, ", all")]),
            "Cell wall, all"
        );
        assert_eq!(
            print(&[(0.0, "a"), (0.3, "a"), (5.0, "l"), (5.3, "l"), (10.0, "l")]),
            "all"
        );
    }

    #[test]
    fn a_program_keeps_what_is_further_in() {
        let print = |width: fn(char) -> f64| {
            let mut text = Text::new();
            for (x, y, line) in [
                (50.0, 100.0, "def f(m):"),
                (70.0, 88.0, "if m > 1:"),
                (90.0, 76.0, "m = 2"),
                (50.0, 64.0, "f(3)"),
            ] {
                text.begin_word().unwrap();
                let mut x = x;
                for c in line.chars() {
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, y);
                    text.output_character(&at, width(c), 0.0, 10.0, &c.to_string())
                        .unwrap();
                    x += width(c) * 10.0;
                }
            }
            text.finish().trim().to_string()
        };
        let program = print(|_| 0.5);
        assert_eq!(program, "def f(m):\n    if m > 1:\n        m = 2\nf(3)");
        let text = print(|c| if c == 'm' { 0.8 } else { 0.4 });
        assert_eq!(text, "def f(m):\nif m > 1:\nm = 2\nf(3)");
    }

    #[test]
    fn a_sum_in_larger_text_is_no_power() {
        let mut text = Text::new();
        for (x, y, size, sign) in [
            (0.0, 100.0, 12.0, "="),
            (12.0, 111.0, 10.0, "∑"),
            (15.0, 88.0, 8.0, "k"),
            (24.0, 100.0, 12.0, "a"),
        ] {
            text.begin_word().unwrap();
            let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, y);
            text.output_character(&at, 0.5, 0.0, size, sign).unwrap();
        }
        assert_eq!(text.finish().trim(), "= ∑_k a");
    }

    #[test]
    fn an_accent_is_on_its_letter() {
        let print = |signs: &[(f64, f64, &str)]| {
            let mut text = Text::new();
            for (x, wide, sign) in signs {
                text.begin_word().unwrap();
                let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, *x, 100.0);
                text.output_character(&at, *wide, 0.0, 10.0, sign).unwrap();
            }
            text.finish().trim().to_string()
        };
        // LaTeX prints the accent first, and goes back for the letter.
        let accent = |mark, letter| print(&[(0.0, 0.5, mark), (0.2, 0.5, letter), (5.4, 0.5, "=")]);
        assert_eq!(accent("ˆ", "p"), "p\u{302}=");
        assert_eq!(accent("¯", "x"), "x\u{304}=");
        assert_eq!(accent("¨", "o"), "ö=");
        assert_eq!(
            print(&[(0.0, 0.5, "w"), (8.0, 0.0, "\u{338}"), (8.0, 0.7, "=")]),
            "w ≠"
        );
        assert_eq!(print(&[(0.0, 0.7, "\u{338}"), (0.0, 0.7, "∈")]), "∉");
        // A power that is typed as such.
        assert_eq!(
            print(&[(0.0, 0.5, "2"), (5.0, 0.5, "ˆ"), (10.0, 0.5, "n")]),
            "2ˆn"
        );
    }

    #[test]
    fn a_fraction_behind_gaps_does_not_lose_the_page() {
        let mut text = Text::new();
        let mut print = |x: f64, y: f64, letter: &str| {
            text.begin_word().unwrap();
            let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, y);
            text.output_character(&at, 0.5, 0.0, 10.0, letter).unwrap();
        };
        // The gaps between these letters become spaces.
        for i in 0..7 {
            print(7.0 * f64::from(i), 100.0, if i < 6 { "α" } else { "(" });
        }
        print(49.0, 106.0, "δ");
        print(49.0, 93.0, "β");
        print(56.0, 100.0, "γ");
        let path = Path {
            ops: vec![PathOp::Rect(49.0, 102.3, 5.0, 0.4)],
        };
        text.draw(&Transform::identity(), &path);
        assert_eq!(text.finish().trim(), "α α α α α α (δ/β γ");
    }

    #[test]
    fn a_word_that_may_be_split_stays_whole() {
        assert_eq!(
            turned(0.0, &[(0.0, 0.0, "soft "), (20.0, 0.0, "ware")]),
            "software"
        );
        assert_eq!(
            turned(0.0, &[(0.0, 0.0, "soft "), (25.0, 0.0, "ware")]),
            "soft ware"
        );
        // Every hyphen of some PDFs.
        assert_eq!(turned(0.0, &[(0.0, 0.0, "well\u{ad}known")]), "well-known");
    }

    #[test]
    fn stretched_lines_have_one_space_between_their_words() {
        let words = ["the", " ", "cell", " ", "wall"];
        let gaps = [0.0, 0.0, 0.3, 0.0, 0.3];
        let mut letters = vec![];
        for (word, gap) in words.iter().zip(gaps) {
            for (at, _) in word.char_indices() {
                letters.push((if at == 0 { gap } else { 0.0 }, &word[at..=at]));
            }
        }
        assert_eq!(one_by_one(&letters), "the cell wall");
        // The next column of a table.
        letters.extend([(0.0, " "), (3.0, "7")]);
        assert_eq!(one_by_one(&letters), "the cell wall  7");
    }

    #[test]
    fn text_that_is_printed_sideways_keeps_its_words_and_lines() {
        let words = [
            (0.0, 0.0, "Boiling"),
            (38.0, 0.0, "points"),
            (0.0, -14.0, "Propane"),
            (60.0, -14.0, "-42"),
        ];
        for degrees in [0.0, 90.0, 180.0, 270.0, 30.0] {
            assert_eq!(
                turned(degrees, &words),
                "Boiling points\nPropane -42",
                "{degrees}"
            );
        }
    }

    #[test]
    fn a_heading_next_to_a_note_in_the_margin_starts_a_new_part() {
        let print = |words: &[(f64, f64, f64, &str)]| {
            let mut text = Text::new();
            for &(x, y, size, word) in words {
                text.begin_word().unwrap();
                for (i, letter) in word.chars().enumerate() {
                    let x = x + size * 0.5 * i as f64;
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, y);
                    text.output_character(&at, 0.5, 0.0, size, &letter.to_string())
                        .unwrap();
                }
            }
            text.finish().trim().to_string()
        };
        let note = [(0.0, 100.0, 9.0, "Key term")];
        let then = |x: f64, y: f64, word| print(&[&note[..], &[(x, y, 18.0, word)]].concat());
        assert_eq!(then(150.0, 86.0, "Circulation"), "Key term\n\nCirculation");
        // A large word on the same line belongs to it.
        assert_eq!(then(40.0, 100.0, "DNA"), "Key term DNA");
        // The box on the right is printed first.
        let boxed = [
            (200.0, 110.0, 9.0, "Remember"),
            (200.0, 98.0, 9.0, "one way."),
            (0.0, 108.0, 18.0, "Vessels"),
        ];
        assert_eq!(print(&boxed), "Remember\none way.\n\nVessels");
    }

    #[test]
    fn the_next_column_and_a_heading_in_the_middle_start_a_new_part() {
        let column = [
            (0.0, 200.0, "Forces"),
            (0.0, 186.0, "Friction"),
            (0.0, 172.0, "slows a"),
            (0.0, 158.0, "block."),
            (0.0, 144.0, "F = ma"),
        ];
        let then = |x: f64, y: f64, word| turned(0.0, &[&column[..], &[(x, y, word)]].concat());
        assert!(then(200.0, 200.0, "Energy").ends_with("F = ma\n\nEnergy"));
        // A sentence goes on, and so does a row of a table.
        assert!(then(200.0, 200.0, "energy").ends_with("F = ma\nenergy"));
        assert!(then(200.0, 172.0, "Energy").ends_with("F = ma\nEnergy"));
        // A larger title begins the box beside a small one.
        let print = |size: f64| {
            let mut text = Text::new();
            for (x, y, size, word) in [
                (0.0, 50.0, size, "Mitosis"),
                (0.0, 30.0, 10.0, "Two cells"),
                (200.0, 50.0, size, "Meiosis"),
            ] {
                text.begin_word().unwrap();
                for (i, letter) in word.chars().enumerate() {
                    let x = x + size * 0.5 * i as f64;
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x, y);
                    text.output_character(&at, 0.5, 0.0, size, &letter.to_string())
                        .unwrap();
                }
            }
            text.finish()
        };
        assert!(print(13.0).ends_with("Two cells\n\nMeiosis"));
        assert!(print(10.0).ends_with("Two cells\nMeiosis"));
        let list = |sign: &str| {
            let point = format!("{sign} Two cells");
            let words = [
                (0.0, 50.0, "Mitosis"),
                (0.0, 38.0, point.as_str()),
                (200.0, 50.0, "Meiosis"),
            ];
            turned(0.0, &words)
        };
        assert_eq!(list("•"), "Mitosis\n• Two cells\n\nMeiosis");
        // The next cell of a table.
        assert_eq!(list("or"), "Mitosis\nor Two cells Meiosis");
        let middle = [(0.0, 50.0, "Short."), (90.0, 20.0, "Cells")];
        assert_eq!(turned(0.0, &middle), "Short.\n\nCells");
    }

    #[test]
    fn boxes_side_by_side_with_titles_in_bold_stay_apart() {
        let boxes = |left: [&str; 2], right: [&str; 2]| {
            let words = [
                (0.0, 50.0, left[0]),
                (0.0, 37.0, left[1]),
                (200.0, 50.0, right[0]),
                (200.0, 37.0, right[1]),
            ];
            turned(0.0, &words)
        };
        let solid = ["Solid", "Particles vibrate"];
        assert_eq!(
            boxes(solid, ["Gas", "Particles move"]),
            "Solid\nParticles vibrate\n\nGas\nParticles move"
        );
        // Cells of a table, where a line ends because it is full.
        assert_eq!(
            boxes(["Amylase", "Enzyme"], ["Starch from", "Potatoes"]),
            "Amylase\nEnzyme\nStarch from\nPotatoes"
        );
        assert_eq!(
            boxes(["Mouth,", "pancreas"], ["Starch", "Sugar"]),
            "Mouth,\npancreas Starch\nSugar"
        );
        // Names and texts of cards, and the years of a timeline.
        let cards = |names: [&str; 2]| {
            let words = [
                (0.0, 50.0, names[0]),
                (0.0, 30.0, "Covers surfaces"),
                (200.0, 50.0, names[1]),
                (200.0, 30.0, "Sends signals"),
            ];
            turned(0.0, &words)
        };
        for [one, other] in [["Epithelial", "Nervous"], ["1789", "1793"]] {
            assert_eq!(
                cards([one, other]),
                format!("{one}\n\nCovers surfaces\n\n{other}\n\nSends signals")
            );
        }
    }

    #[test]
    fn a_large_first_letter_belongs_to_its_word() {
        let page = |first: &str, rest: &str| {
            let mut text = Text::new();
            for (x, y, size, words) in [
                (0.0, 100.0, 40.0, first),
                (22.0, 124.0, 10.0, rest),
                (22.0, 112.0, 10.0, "out of light"),
            ] {
                text.begin_word().unwrap();
                for (i, letter) in words.chars().enumerate() {
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, x + size * 0.5 * i as f64, y);
                    text.output_character(&at, 0.5, 0.0, size, &letter.to_string())
                        .unwrap();
                }
            }
            text.finish().trim().to_string()
        };
        assert_eq!(
            page("P", "lants make sugar"),
            "Plants make sugar\nout of light"
        );
        assert!(!page("P", "Water moves").starts_with("PW"));
        assert!(!page("A", "cell makes sugar").starts_with("Ac"));
    }

    #[test]
    fn a_line_that_begins_behind_the_last_one_is_a_line() {
        let list = [
            (0.0, 50.0, "1. Cell"),
            (40.0, 36.0, "a. Wall"),
            (40.0, 22.0, "b. Core"),
        ];
        assert_eq!(turned(0.0, &list), "1. Cell\na. Wall\nb. Core");
    }

    #[test]
    fn headings_side_by_side_go_to_their_own_texts() {
        let heads = [(0.0, 60.0, "Ions"), (200.0, 60.0, "Charge")];
        let first = [(0.0, 42.0, "An atom that"), (0.0, 30.0, "lost some")];
        let second = [(200.0, 42.0, "Protons minus"), (200.0, 30.0, "electrons")];
        let all = [heads, first, second].concat();
        let wanted = "Ions\n\nAn atom that\nlost some\n\nCharge\n\nProtons minus\nelectrons";
        assert_eq!(turned(0.0, &all), wanted);
        // What comes below both of them belongs to neither.
        let below = [(0.0, 5.0, "Then both are behind it")];
        let page = turned(0.0, &[all.as_slice(), &below].concat());
        assert!(page.starts_with(wanted) && page.contains("electrons\n\nThen"));
        // The first row of a table looks the same, but more rows come after it.
        let next = [(0.0, 10.0, "Metals"), (200.0, 10.0, "Plus")];
        assert!(turned(0.0, &[all.as_slice(), &next].concat()).starts_with("Ions Charge"));
        // So do short texts.
        let short = [heads[0], heads[1], first[0], second[0]];
        assert!(turned(0.0, &short).starts_with("Ions Charge"));
        // Two columns that go on, each with its own sentence.
        let text = [(0.0, 60.0, "and so on."), heads[1]];
        let page = turned(0.0, &[text, first, second].concat());
        assert!(page.starts_with("and so on. Charge"));
    }

    #[test]
    fn a_title_that_is_printed_last_comes_first() {
        let page = |lines: &[(f64, f64, &str)]| {
            let mut text = Text::new();
            for (y, size, words) in lines {
                text.begin_word().unwrap();
                for (i, letter) in words.chars().enumerate() {
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, size * 0.5 * i as f64, *y);
                    text.output_character(&at, 0.5, 0.0, *size, &letter.to_string())
                        .unwrap();
                }
            }
            text.finish().trim().to_string()
        };
        let slide = [
            (100.0, 10.0, "Inside is −70 mV"),
            (200.0, 20.0, "Resting potential"),
            (60.0, 10.0, "Pumps keep it so"),
        ];
        let wanted = "Resting potential\n\nInside is −70 mV\n\nPumps keep it so";
        assert_eq!(page(&slide), wanted);
        // Nothing comes behind it.
        assert!(page(&[slide[0], slide[2], slide[1]]).starts_with("Resting potential\n\nInside"));
        // A large number further down is no title.
        let other = [
            (200.0, 10.0, "People"),
            (150.0, 30.0, "8 billion"),
            (100.0, 10.0, "live"),
        ];
        assert!(page(&other).starts_with("People"));
    }

    #[test]
    fn a_title_of_two_lines_is_one() {
        let page = |lines: &[(f64, f64, &str)]| {
            let mut text = Text::new();
            for (y, size, words) in lines {
                text.begin_word().unwrap();
                for (i, letter) in words.chars().enumerate() {
                    let at = Transform::row_major(1.0, 0.0, 0.0, 1.0, size * 0.5 * i as f64, *y);
                    text.output_character(&at, 0.5, 0.0, *size, &letter.to_string())
                        .unwrap();
                }
            }
            text.finish().trim().to_string()
        };
        let slide = |one, two| {
            page(&[
                (200.0, 20.0, one),
                (176.0, 20.0, two),
                (130.0, 10.0, "Air goes one way"),
            ])
        };
        for (one, two) in [
            ("The lungs of a bird and", "how they work"),
            ("The Structure of the", "Cell Membrane"),
            ("WHAT IS IN THE", "CELL"),
        ] {
            let wanted = format!("{one} {two}\n\nAir goes one way");
            assert_eq!(slide(one, two), wanted);
        }
        for (one, two) in [
            ("Cell biology", "Lecture 5"),
            ("Hepatitis A", "Symptoms"),
            ("What is life?", "a first look"),
        ] {
            assert!(
                slide(one, two).starts_with(&format!("{one}\n{two}")),
                "{one}"
            );
        }
        // Letters as large as those below it are a text.
        let text = [
            (200.0, 10.0, "The fog comes and"),
            (188.0, 10.0, "sits looking"),
            (176.0, 10.0, "over the harbor"),
        ];
        assert!(page(&text).starts_with("The fog comes and\nsits"));
    }

    #[test]
    fn text_next_to_a_picture_starts_a_new_line() {
        let mut text = Text::new();
        for (at, letter) in [
            (Transform::row_major(1.0, 0.0, 0.0, 1.0, 100.0, 100.0), "a"),
            (Transform::row_major(0.0, 1.0, -1.0, 0.0, 105.0, 100.0), "b"),
        ] {
            text.begin_word().unwrap();
            text.output_character(&at, 0.5, 0.0, 10.0, letter).unwrap();
        }
        assert_eq!(text.out.split_whitespace().collect::<Vec<_>>(), ["a", "b"]);
    }
}
