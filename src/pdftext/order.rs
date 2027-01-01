//! The order in which a page prints its signs. Some programs that fix up a PDF print a part of them on
//! their own, before all the others: the large signs of the formulas ("∑", "∫" and high brackets), or every
//! "l", "i" and "t". The page looks right, but its text begins with a heap of them, and they are missing where
//! they belong. So this puts them back before `layout.rs` reads the page.

use pdf_extract::{ColorSpace, MediaBox, OutputDev, OutputError, Path, Transform};

use unicode_normalization::UnicodeNormalization;

use super::layout::Text;

/// Signs that are this close in the order of the PDF were printed together.
const NEAR: usize = 10;

#[derive(Clone)]
pub(super) struct Printed {
    pub(super) at: Transform,
    pub(super) width: f64,
    pub(super) size: f64,
    pub(super) letters: String,
    /// How many signs were printed before it, without spaces.
    pub(super) number: usize,
    /// Whether the PDF put it there itself.
    pub(super) moved: bool,
}

impl Printed {
    /// How large it is on the page.
    pub(super) fn tall(&self) -> f64 {
        self.size
            * (self.at.m11 * self.at.m22 - self.at.m12 * self.at.m21)
                .abs()
                .sqrt()
    }

    pub(super) fn from(&self) -> f64 {
        self.at.m31
    }

    pub(super) fn to(&self) -> f64 {
        self.from() + self.width * self.tall()
    }

    pub(super) fn y(&self) -> f64 {
        self.at.m32
    }

    pub(super) fn is_blank(&self) -> bool {
        self.letters.trim().is_empty()
    }

    pub(super) fn is_upright(&self) -> bool {
        self.at.m11 > 0.0 && self.at.m12.abs() < self.at.m11 * 0.01 && self.tall() > 0.0
    }

    /// Is it one that hangs down from its place, as large signs of formulas do?
    pub(super) fn is_large(&self) -> bool {
        let is = |c| "∑∏∐∫∬∮⋃⋂√()[]{}|⟨⟩".contains(c) || crate::office::piece(c).is_some();
        let mut signs = self.letters.chars();
        signs.next().is_some_and(is) && signs.next().is_none()
    }

    /// How far it is from another one on the line. Less than nothing if one is above the other.
    pub(super) fn gap(&self, other: &Self) -> f64 {
        (self.from() - other.to()).max(other.from() - self.to())
    }

    /// Does this one stand next to a large sign?
    pub(super) fn is_beside(&self, large: &Self) -> bool {
        let size = large.tall();
        let gap = self.gap(large);
        let down = large.y() - self.y();
        gap < size * 1.5 && (-size * 0.5..size * 3.0).contains(&down)
    }
}

/// Keeps what is printed until the whole page is there.
#[derive(Default)]
pub struct Page {
    text: Text,
    signs: Vec<Printed>,
    printed: usize,
    moved: bool,
}

impl Page {
    pub fn finish(mut self) -> Result<String, OutputError> {
        // Slides are often printed on a page that is turned.
        let way = way(&self.signs);
        for sign in &mut self.signs {
            sign.at = turned(&sign.at, way);
        }
        for mut sign in in_order(self.signs) {
            sign.at = turned(&sign.at, (way.0, -way.1));
            if sign.moved {
                self.text.begin_word()?;
            }
            self.text
                .output_character(&sign.at, sign.width, 0.0, sign.size, &sign.letters)?;
        }
        Ok(self.text.finish())
    }
}

/// Where nearly all lines of a page go: (1, 0) to the right, (0, 1) up.
fn way(signs: &[Printed]) -> (f64, f64) {
    let is = |sign: &Printed, (x, y): (f64, f64)| {
        let at = &sign.at;
        at.m11 * x + at.m12 * y > 0.0
            && (at.m11 * y - at.m12 * x).abs() < (at.m11 * x + at.m12 * y) * 0.01
    };
    let turns = [(0.0, 1.0), (0.0, -1.0), (-1.0, 0.0)];
    let many =
        |way: &(f64, f64)| signs.iter().filter(|s| is(s, *way)).count() * 5 > signs.len() * 4;
    turns.into_iter().find(many).unwrap_or((1.0, 0.0))
}

/// The same place on the page after turning it, so that lines that go this way go to the right.
fn turned(at: &Transform, (x, y): (f64, f64)) -> Transform {
    let turn = |a: f64, b: f64| (a * x + b * y, b * x - a * y);
    let (one, two, place) = (
        turn(at.m11, at.m12),
        turn(at.m21, at.m22),
        turn(at.m31, at.m32),
    );
    Transform::row_major(one.0, one.1, two.0, two.1, place.0, place.1)
}

/// Where a sign goes: behind the one with this number, and then from left to right.
type Home = (usize, f64);

/// How far words are from each other, next to the size of their letters.
const WORDS: f64 = 0.75;

/// Fewer signs than this stand alone on a line that was printed without them.
const FEW: usize = 3;

/// The stroke of "≠" belongs to the sign that it goes through, wherever it was printed. Without it a
/// formula says the opposite.
fn strike(signs: &mut Vec<Printed>) {
    const STROKE: char = '\u{338}';
    let is_stroke = |s: &Printed| s.letters.contains(STROKE) && s.letters.chars().count() == 1;
    let mut struck = vec![];
    for (i, stroke) in signs.iter().enumerate().filter(|(_, s)| is_stroke(s)) {
        let size = stroke.tall();
        let far = |s: &Printed| (s.from() - stroke.from()).abs() / size;
        let is_below = |s: &Printed| {
            let mut letters = s.letters.chars();
            let is_sign = letters.next().is_some_and(|c| {
                !c.is_alphanumeric() && !c.is_whitespace() && !"()[]{},.".contains(c)
            });
            is_sign
                && letters.next().is_none()
                && !is_stroke(s)
                && (s.y() - stroke.y()).abs() < size * 0.05
                && far(s) < 0.3
        };
        let on = (0..signs.len()).filter(|n| is_below(&signs[*n]));
        if let Some(on) = on.min_by(|a, b| far(&signs[*a]).total_cmp(&far(&signs[*b]))) {
            struck.push((i, on));
        }
    }
    for (_, on) in &struck {
        let sign = &mut signs[*on];
        // Some PDFs say already that it is "≠".
        if !sign.letters.nfd().any(|c| c == STROKE) {
            sign.letters = sign.letters.chars().chain([STROKE]).nfc().collect();
        }
    }
    for (i, _) in struck.iter().rev() {
        signs.remove(*i);
    }
}

fn in_order(signs: Vec<Printed>) -> Vec<Printed> {
    // Once more behind it, for the letters that were put back by then.
    let signs = back_in_place(super::formulas::in_order(signs));
    super::formulas::in_order(signs)
}

fn back_in_place(mut signs: Vec<Printed>) -> Vec<Printed> {
    strike(&mut signs);
    let mut homes: Vec<Option<Home>> = vec![None; signs.len()];
    let lines = lines(&signs);
    for line in &lines {
        put_together(&signs, line, &mut homes);
    }
    for (i, (home, y)) in large(&signs, &lines) {
        if homes[i].is_none() {
            // What it stands next to can have been put back too.
            let at = homes[home.0].map_or(home.0, |(behind, _)| behind);
            homes[i] = Some((at, home.1));
            // On the line, where `layout.rs` sees that it belongs to it.
            signs[i].at.m32 = y;
        }
    }
    let mut shadows = vec![];
    for (i, home, y) in points(&signs, &lines, &homes) {
        // Some points have a shadow, which is one more of them.
        let is_twice = |o: usize| {
            let (a, b): (&Printed, &Printed) = (&signs[i], &signs[o]);
            homes[o] == Some(home) && a.letters == b.letters && a.gap(b) < -a.tall() * 0.2
        };
        if (0..i).rev().any(is_twice) {
            shadows.push(i);
            continue;
        }
        homes[i] = Some(home);
        signs[i].at.m32 = y;
    }
    for i in shadows {
        signs[i].letters.clear();
    }
    if homes.iter().all(Option::is_none) {
        return signs;
    }
    take_along(&signs, &lines, &mut homes);
    let mut out: Vec<(Home, Printed)> = Vec::with_capacity(signs.len());
    let (mut jumps, mut is_gone) = (false, false);
    for (i, mut sign) in signs.into_iter().enumerate() {
        // The space behind it was printed with it.
        if is_gone && sign.is_blank() {
            continue;
        }
        is_gone = homes[i].is_some();
        sign.moved |= is_gone || jumps;
        jumps = is_gone;
        out.push((homes[i].unwrap_or((i, f64::NEG_INFINITY)), sign));
    }
    out.sort_by(|(a, _), (b, _)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // The one behind a sign that was put back doesn't follow on what was printed before it.
    for i in 1..out.len() {
        let was_put = out[i - 1].0.1 > f64::NEG_INFINITY;
        out[i].1.moved |= was_put;
    }
    // Without the spaces that are left over from another line.
    let mut signs: Vec<Printed> = out.into_iter().map(|(_, sign)| sign).collect();
    let on_line = |blank: &Printed, sign: Option<&Printed>| {
        sign.is_some_and(|s| (s.y() - blank.y()).abs() < s.tall())
    };
    let mut is_here = vec![true; signs.len()];
    let mut start = 0;
    for part in signs.chunk_by(|a, b| a.is_blank() == b.is_blank()) {
        let end = start + part.len();
        if part[0].is_blank() {
            let (last, next) = (start.checked_sub(1).map(|i| &signs[i]), signs.get(end));
            for (i, blank) in part.iter().enumerate() {
                is_here[start + i] = on_line(blank, last) || on_line(blank, next);
            }
        }
        start = end;
    }
    let mut is_here = is_here.into_iter();
    signs.retain(|_| is_here.next().unwrap_or(true));
    signs
}

/// The signs that stand on one line and are equally large, from left to right.
pub(super) fn lines(signs: &[Printed]) -> Vec<Vec<usize>> {
    let is_one = |i: &usize| !signs[*i].is_blank() && signs[*i].is_upright();
    let mut all: Vec<usize> = (0..signs.len()).filter(is_one).collect();
    all.sort_by(|a, b| signs[*b].y().total_cmp(&signs[*a].y()));
    let mut lines: Vec<Vec<usize>> = vec![];
    for i in all {
        let (y, size) = (signs[i].y(), signs[i].tall());
        let mut near = lines.iter_mut().rev().take(6);
        let fits = |line: &&mut Vec<usize>| {
            let (first, large) = (signs[line[0]].y(), signs[line[0]].tall());
            (first - y).abs() < size * 0.05 && (large - size).abs() < size * 0.08
        };
        match near.find(fits) {
            Some(line) => line.push(i),
            None => lines.push(vec![i]),
        }
    }
    for line in &mut lines {
        line.sort_by(|a, b| signs[*a].from().total_cmp(&signs[*b].from()));
    }
    lines
}

/// Letters of one word, or words next to each other, that were printed at different times.
fn put_together(signs: &[Printed], line: &[usize], homes: &mut [Option<Home>]) {
    let gap = |a: usize, b: usize| (signs[b].from() - signs[a].to()) / signs[a].tall();
    let mut printed = line.to_vec();
    printed.sort_unstable();
    // Some print a formula once for each of its fonts: "( ) sin( )" first, and then "It=I ωt".
    let together = |a: &usize, b: &usize| {
        let (a, b) = (&signs[*a], &signs[*b]);
        b.number - a.number <= NEAR && b.from() > a.from() - a.tall() * 0.3
    };
    let times: Vec<Vec<usize>> = printed.chunk_by(together).map(<[usize]>::to_vec).collect();
    if times.len() < 2 {
        return;
    }
    let of = |i: &usize| times.iter().position(|t| t.contains(i)).unwrap_or(0);
    let parts: Vec<&[usize]> = line.chunk_by(|a, b| gap(*a, *b) < WORDS).collect();
    for (n, part) in parts.iter().enumerate() {
        // Two texts on top of each other, or one that is printed twice to look bold.
        if part.windows(2).any(|w| gap(w[0], w[1]) < -0.25) {
            continue;
        }
        let Some(mut most) = part.iter().map(of).max_by_key(|t| (times[*t].len(), *t)) else {
            continue;
        };
        // "→" has room on both sides.
        if times[most].len() <= FEW
            && let (Some(left), Some(right)) = (n.checked_sub(1), parts.get(n + 1))
            && let (Some(left), Some(right)) = (parts[left].last(), right.first())
            && of(left) == of(right)
            && times[of(left)].len() > FEW * 2
        {
            most = of(left);
        }
        // The end of a proof, on the right of its last line.
        if let [only] = part
            && matches!(signs[*only].letters.as_str(), "□" | "■" | "◻" | "∎" | "▢")
            && let Some(left) = n.checked_sub(1).and_then(|n| parts[n].last())
        {
            most = of(left);
        }
        // A point of a list, in front of its line.
        if let [only] = part
            && n == 0
            && !signs[*only]
                .letters
                .contains(|c: char| c.is_alphanumeric() || "=|∥".contains(c))
            && let Some(right) = parts.get(1).and_then(|p| p.first())
            && gap(*only, *right) < 3.0
            && times[of(right)].len() > FEW * 2
        {
            most = of(right);
        }
        let is_column = |time: usize| {
            let first = |t: usize| part.iter().position(|i| of(i) == t).unwrap_or(0);
            let second = first(time).max(first(most));
            second > 0
                && gap(part[second - 1], part[second]) > 0.3
                && begins_column(signs, part[second])
        };
        for i in part.iter().filter(|i| of(i) != most && !is_column(of(i))) {
            let (from, number) = (signs[*i].from(), signs[*i].number);
            let most = &times[most];
            let before = most.iter().rev().find(|m| signs[**m].from() < from);
            // Were many signs of other lines printed after the one before it?
            let others = |b: &usize| {
                let between = signs[*b].number.min(number)..signs[*b].number.max(number);
                let here = line.iter().filter(|l| between.contains(&signs[**l].number));
                between.len() - here.count()
            };
            let is_far = before.is_none_or(|b| others(b) > NEAR);
            let is_between = most
                .iter()
                .any(|m| (signs[*m].from() < from) != (signs[*m].number < number));
            let behind = before.copied().unwrap_or(most[0].saturating_sub(1));
            let behind = past_small(signs, behind, *i);
            if is_far || is_between {
                homes[*i] = Some((behind, signs[*i].from()));
            }
        }
    }
}

/// Is there a line right above or below that begins at the same place, as in a cell of a table?
fn begins_column(signs: &[Printed], first: usize) -> bool {
    let sign = &signs[first];
    let size = sign.tall();
    let near = first.saturating_sub(150)..(first + 150).min(signs.len());
    near.into_iter().any(|i| {
        let other = &signs[i];
        let far = (other.y() - sign.y()).abs() / size;
        let last = signs[..i].iter().rfind(|s| !s.is_blank());
        !other.is_blank()
            && (other.from() - sign.from()).abs() < size * 0.02
            && (0.8..2.0).contains(&far)
            && last.is_none_or(|l| (l.y() - other.y()).abs() > size * 0.5)
    })
}

/// Small letters behind a sign stay on it, and those that belong to what is put there come after that.
fn past_small(signs: &[Printed], mut behind: usize, put: usize) -> usize {
    let put = &signs[put];
    let size = put.tall();
    let is_small = |i: usize| {
        let sign = &signs[i];
        sign.is_blank() || sign.tall() < size * 0.85 && (sign.y() - put.y()).abs() < size
    };
    while behind + 1 < signs.len()
        && is_small(behind + 1)
        && signs[behind + 1].to() < put.from() + size * 0.1
    {
        behind += 1;
    }
    while behind > 0 && is_small(behind) && signs[behind].from() > put.to() - size * 0.1 {
        behind -= 1;
    }
    behind
}

/// Small letters go where the one goes that they belong to: the n of "Rⁿ".
fn take_along(signs: &[Printed], lines: &[Vec<usize>], homes: &mut [Option<Home>]) {
    let is_on = |i: usize, large: usize| {
        let (small, large) = (&signs[i], &signs[large]);
        let size = large.tall();
        let gap = (small.from() - large.to()).max(large.from() - small.to());
        small.tall() < size * 0.85 && gap < size * 0.2 && (small.y() - large.y()).abs() < size
    };
    let follows = |i: usize, last: usize| {
        let (sign, last) = (&signs[i], &signs[last]);
        (sign.from() - last.to()).abs() < last.tall() * 0.2
            && (sign.y() - last.y()).abs() < last.tall() * 0.05
    };
    let all: Vec<usize> = (0..signs.len()).filter(|i| !signs[*i].is_blank()).collect();
    // The one they stand on, for those that were taken along.
    let mut on: Vec<Option<usize>> = vec![None; signs.len()];
    for w in all.windows(2) {
        let (last, i) = (w[0], w[1]);
        let large = on[last].unwrap_or(last);
        if homes[i].is_none()
            && let Some((behind, _)) = homes[last]
            && (is_on(i, large) || on[last].is_some() && follows(i, last))
        {
            homes[i] = Some((behind, signs[i].from()));
            on[i] = Some(large);
        }
    }
    // Those that were printed with other small ones, before or after the signs they stand on.
    for (n, i) in all.iter().enumerate() {
        let is_beside = |o: usize| is_on(*i, o) || follows(*i, o) || follows(o, *i);
        let (last, next) = (n.checked_sub(1).map(|n| all[n]), all.get(n + 1).copied());
        if homes[*i].is_some() || last.into_iter().chain(next).any(is_beside) {
            continue;
        }
        if let Some(large) = lines
            .iter()
            .filter_map(|line| stands(signs, *i, line))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|l| l.1)
        {
            homes[*i] = Some((homes[large].map_or(large, |(b, _)| b), signs[*i].from()));
            on[*i] = Some(large);
        }
    }
    for w in all.windows(3).rev() {
        let (i, next) = (w[1], w[2]);
        if homes[i].is_none()
            && on[next].is_none()
            && let Some((behind, _)) = homes[next]
            && is_on(i, next)
            && !is_on(i, w[0])
        {
            homes[i] = Some((behind, signs[i].from()));
        }
    }
}

/// The sign of a line on which a small one stands, as a power or an index, and how well it fits there.
fn stands(signs: &[Printed], small: usize, line: &[usize]) -> Option<(f64, usize)> {
    let small = &signs[small];
    let first = &signs[*line.first()?];
    let size = first.tall();
    let up = (small.y() - first.y()) / size;
    if small.tall() > size * 0.85 || !(0.1..0.7).contains(&up) && !(-0.5..-0.05).contains(&up) {
        return None;
    }
    let gap = |i: usize| (small.from() - signs[i].to()) / size;
    let last = line.iter().copied().rfind(|i| gap(*i) > -0.25)?;
    // Is there room for it?
    let is_over = |i: &usize| {
        signs[*i].to() > small.from() + size * 0.25 && signs[*i].from() < small.to() - size * 0.1
    };
    (gap(last) < 0.25 && !line.iter().any(is_over)).then_some((gap(last).abs() + up.abs(), last))
}

/// Large signs that were printed on their own, where they belong, and how high that line is.
fn large(signs: &[Printed], lines: &[Vec<usize>]) -> Vec<(usize, (Home, f64))> {
    let is_word = |i: &usize| !signs[*i].is_blank() && !signs[*i].is_large();
    let mut found = vec![];
    for (i, sign) in signs.iter().enumerate() {
        if !sign.is_large() || !sign.is_upright() {
            continue;
        }
        let before = (0..i).rev().find(is_word);
        let next = (i + 1..signs.len()).find(is_word);
        if before
            .into_iter()
            .chain(next)
            .any(|n| signs[n].is_beside(sign))
        {
            continue;
        }
        let places = lines
            .iter()
            .filter_map(|line| Some((place(signs, sign, line)?, signs[line[0]].y())));
        let best = places.min_by(|a, b| a.0.0.total_cmp(&b.0.0));
        if let Some(((_, behind), y)) = best
            && signs[behind].number.abs_diff(sign.number) > NEAR
        {
            found.push((i, ((behind, sign.from()), y)));
        }
    }
    found
}

/// The points of a list that were printed before all of its lines, and the places in front of those.
fn points(
    signs: &[Printed],
    lines: &[Vec<usize>],
    homes: &[Option<Home>],
) -> Vec<(usize, Home, f64)> {
    let mut found = vec![];
    for (i, point) in signs.iter().enumerate() {
        let is_point = matches!(
            point.letters.trim(),
            "•" | "●"
                | "○"
                | "◦"
                | "▶"
                | "►"
                | "▸"
                | "■"
                | "□"
                | "▪"
                | "▫"
                | "◆"
                | "➢"
                | "✓"
        );
        if !is_point || !point.is_upright() || homes[i].is_some() {
            continue;
        }
        let is_in_front = |k: &usize| {
            let (sign, size) = (&signs[*k], signs[*k].tall());
            *k != i
                && point.tall() < size * 1.3
                && (sign.y() - point.y()).abs() < size * 0.4
                && (-size * 0.2..size * 3.0).contains(&(sign.from() - point.to()))
        };
        // Its line can begin with an accent, or with a word in another font that was printed later.
        let mut next = signs[i + 1..].iter().filter(|s| !s.is_blank()).take(3);
        if next.any(|s| {
            let size = s.tall().max(point.tall());
            s.letters != point.letters
                && (s.y() - point.y()).abs() < size
                && (0.0..size * 8.0).contains(&(s.from() - point.from()))
        }) {
            continue;
        }
        let firsts = lines.iter().filter_map(|l| l.iter().find(|k| **k != i));
        let near = firsts.filter(|k| is_in_front(k)).min_by(|a, b| {
            let far = |k: usize| (signs[k].y() - point.y()).abs();
            far(**a).total_cmp(&far(**b))
        });
        // Behind what was printed before the line.
        if let Some(&first) = near.filter(|k| **k > 0 && homes[**k].is_none()) {
            found.push((i, (first - 1, f64::INFINITY), signs[first].y()));
        }
    }
    found
}

/// How badly a large sign fits on a line, and which sign it follows there.
fn place(signs: &[Printed], sign: &Printed, line: &[usize]) -> Option<(f64, usize)> {
    let (size, y) = (sign.tall(), signs[*line.first()?].y());
    let down = (sign.y() - y) / size;
    // Small ones stand on the line themselves.
    let off = if down.abs() < 0.05 {
        0.0
    } else {
        (down - 1.0).abs()
    };
    if off > 0.9 || signs[line[0]].tall() < size * 0.85 {
        return None;
    }
    let words = || line.iter().copied().filter(|i| !signs[*i].is_large());
    let (from, to) = (sign.from() + size * 0.2, sign.to() - size * 0.2);
    let before = words().rev().find(|i| signs[*i].to() <= from);
    let next = words().find(|i| signs[*i].from() >= to);
    let is_over = |i: usize| signs[i].to() > from && signs[i].from() < to;
    if words().any(is_over) {
        return None;
    }
    let left = before.map_or(f64::INFINITY, |i| sign.from() - signs[i].to());
    let right = next.map_or(f64::INFINITY, |i| signs[i].from() - sign.to());
    let gap = left.min(right) / size;
    if gap > 1.5 {
        return None;
    }
    let Some(mut behind) = before else {
        // First on its line. What stands above and below it is small, and follows it.
        let mut next = next?;
        let small = |i: usize| {
            let n = &signs[i];
            n.is_blank() || n.tall() < size * 0.85 && n.is_beside(sign)
        };
        while next > 0 && small(next - 1) {
            next -= 1;
        }
        return Some((off + gap, next.saturating_sub(1)));
    };
    // A fraction or a power before it.
    while let Some(n) = signs.get(behind + 1) {
        let is_part = n.to() <= from && n.from() >= signs[behind].from() - size * 4.0;
        let is_on = n.tall() >= size * 0.85 || (n.y() - y).abs() < size * 0.6;
        if !is_part || !is_on || (n.y() - y).abs() > size * 1.5 {
            break;
        }
        behind += 1;
    }
    Some((off + gap, behind))
}

impl OutputDev for Page {
    fn output_character(
        &mut self,
        at: &Transform,
        width: f64,
        _: f64,
        size: f64,
        letters: &str,
    ) -> Result<(), OutputError> {
        self.printed += usize::from(!letters.trim().is_empty());
        self.signs.push(Printed {
            at: *at,
            width,
            size,
            letters: letters.into(),
            number: self.printed,
            moved: std::mem::take(&mut self.moved),
        });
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
        color: &ColorSpace,
        parts: &[f64],
        path: &Path,
    ) -> Result<(), OutputError> {
        self.text.stroke(at, color, parts, path)
    }
    fn fill(
        &mut self,
        at: &Transform,
        color: &ColorSpace,
        parts: &[f64],
        path: &Path,
    ) -> Result<(), OutputError> {
        self.text.fill(at, color, parts, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words as (from the left, from below, size, letters), in the order of the PDF. Every letter is half
    /// as wide as it is high.
    fn read(words: &[(f64, f64, f64, &str)]) -> String {
        let mut page = Page::default();
        for (x, y, size, letters) in words {
            page.begin_word().unwrap();
            for (i, c) in letters.chars().enumerate() {
                let at = Transform::row_major(1., 0., 0., 1., x + i as f64 * size * 0.5, *y);
                page.output_character(&at, 0.5, 0., *size, &c.to_string())
                    .unwrap();
            }
        }
        let text = page.finish().unwrap();
        let lines = text.lines().filter(|l| !l.is_empty());
        lines.collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn a_formula_of_word_is_read_from_left_to_right() {
        // Word prints such a formula font by font, and the small signs first.
        let text = read(&[
            (50., 740., 12., "The energy of the capacitor is"),
            (103., 707., 7., "2"),
            (60., 700., 12., "="),
            (50., 700., 12., "U"),
            (91., 700., 12., "CV"),
            (110., 700., 12., "="),
            (122., 700., 12., "8"),
            (76., 707., 12., "1"),
            (76., 693., 12., "2"),
        ]);
        assert!(text.ends_with("U = 1\n2 CV^2 = 8"), "{text}");
    }

    #[test]
    fn brackets_go_around_their_part() {
        let text = read(&[
            (50., 740., 14., "We need to solve"),
            (52., 699., 15., "("),
            (86.5, 699., 15., ")"),
            (95.5, 699., 15., "("),
            (132.5, 699., 15., ")"),
            (161., 706., 7., "6"),
            (106., 700., 12., "2"),
            (126., 700., 12., "x"),
            (60., 700., 12., "1"),
            (80., 700., 12., "x"),
            (154., 700., 12., "9"),
            (70., 700., 12., "−"),
            (116., 700., 12., "−"),
            (143., 700., 12., "="),
        ]);
        let text = text.replace(' ', "");
        assert!(text.ends_with("(1−x)(2−x)=9^6"), "{text}");
    }

    #[test]
    fn high_brackets_stand_around_a_fraction() {
        // Each of them is printed in three pieces.
        let text = read(&[
            (50., 740., 12., "The energy is"),
            (92.5, 715., 7., "2"),
            (76., 707., 12., "V"),
            (76., 691., 12., "R"),
            (50., 700., 12., "U"),
            (110., 700., 12., "8"),
            (69., 707., 12., "\u{f8eb}"),
            (86., 707., 12., "\u{f8f6}"),
            (69., 697., 12., "\u{f8ec}"),
            (86., 697., 12., "\u{f8f7}"),
            (69., 689., 12., "\u{f8ed}"),
            (86., 689., 12., "\u{f8f8}"),
            (60., 700., 12., "="),
            (100., 700., 12., "="),
        ]);
        let is_end = |c: char| matches!(c, '\u{f8eb}' | '\u{f8f6}');
        let text: String = text
            .chars()
            .filter(|c| is_end(*c) || crate::office::piece(*c).is_none() && !c.is_whitespace())
            .map(|c| if is_end(c) { '|' } else { c })
            .collect();
        assert!(text.ends_with("U=|VR|^2=8"), "{text:?}");
    }

    #[test]
    fn an_integral_has_its_limits_and_the_fraction_before_it_none() {
        let text = read(&[
            (50., 740., 12., "The average of the current is"),
            (92., 709., 7., "T"),
            (87.5, 694., 7., "0"),
            (70., 707.5, 12., "1"),
            (50., 700., 12., "I"),
            (98., 700., 12., "x dt"),
            (70., 691., 12., "T"),
            (79., 696., 18., "∫"),
            (60., 700., 12., "="),
        ]);
        assert!(text.ends_with("I = 1\nT ∫_0^T x dt"), "{text:?}");
    }

    #[test]
    fn limits_and_lines_stay_where_they_are() {
        let text = read(&[
            (50., 740., 10., "Here is the first line"),
            (50., 728., 10., "and here is the second one."),
            (110., 700., 10., "u."),
            (50., 700., 10., "sup"),
            (52., 693., 7., "x>1"),
            (75., 700., 10., "f ="),
        ]);
        assert!(
            text.contains("first line\nand here is the second one."),
            "{text}"
        );
        assert!(text.contains("f = u."), "{text}");
    }

    #[test]
    fn large_signs_are_in_their_formulas() {
        // LaTeX prints them from their upper end down.
        let text = read(&[
            (115., 409.5, 10., "∑"),
            (115., 209.5, 10., "∑"),
            (50., 700., 10., "The first lemma of this lecture"),
            (50., 400., 10., "The sum"),
            (100., 400., 10., "= "),
            (122., 400., 10., "ak is known."),
            (50., 300., 10., "Another one is longer"),
            (50., 200., 10., "The total"),
            (100., 200., 10., "= "),
            (122., 200., 10., "bk is not."),
        ]);
        assert!(text.contains("The sum = ∑ ak is known."), "{text}");
        assert!(text.contains("The total = ∑ bk is not."), "{text}");
        assert!(text.starts_with("The first lemma"), "{text}");
    }

    #[test]
    fn a_page_that_is_turned_is_read_the_same() {
        let words = [
            (50., 720., "The first line of this page."),
            (95., 700., "0"),
            (55., 700., "("),
            (65., 700., ")"),
            (85., 700., ">"),
            (50., 700., "f"),
            (60., 700., "u"),
        ];
        let read = |way: (f64, f64)| {
            let mut page = Page::default();
            for (x, y, letters) in &words {
                for (i, c) in letters.chars().enumerate() {
                    let at = Transform::row_major(1., 0., 0., 1., x + i as f64 * 5., *y);
                    page.output_character(&turned(&at, way), 0.5, 0., 10., &c.to_string())
                        .unwrap();
                }
            }
            page.finish().unwrap()
        };
        assert_eq!(read((0., 1.)).trim(), read((1., 0.)).trim());
        assert!(read((0., -1.)).contains("f(u)"), "{}", read((0., -1.)));
    }

    #[test]
    fn a_stroke_goes_through_its_sign() {
        let text = read(&[
            (110., 700., 10., "\u{338}"),
            (50., 720., 10., "The first line of the page."),
            (50., 700., 10., "Here u(x)"),
            (110., 700., 10., "="),
            (120., 700., 10., "0 holds."),
        ]);
        assert!(text.ends_with("Here u(x) ≠ 0 holds."), "{text}");
    }

    #[test]
    fn points_and_the_ends_of_proofs_are_on_their_lines() {
        let text = read(&[
            (50., 700., 10., "•"),
            (50., 685., 10., "•"),
            (300., 670., 10., "□"),
            (65., 715., 10., "Two things to know:"),
            (65., 700., 10., "It is even for all n."),
            (65., 685., 10., "It is never zero."),
            (65., 670., 10., "And this is why."),
        ]);
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        assert_eq!(lines[1], "• It is even for all n.");
        assert_eq!(lines[2], "• It is never zero.");
        assert_eq!(lines[3], "And this is why. □");
    }

    #[test]
    fn small_points_are_in_front_of_their_lines() {
        let text = read(&[
            (38., 701., 8., "▶"),
            (39., 700.5, 8., "▶"),
            (38., 681., 8., "▶"),
            (38., 661., 8., "▶"),
            (20., 730., 14., "Permutations"),
            (50., 700., 11., "How many ways are there?"),
            (50., 680., 11., "There are n! of them."),
            (50., 660., 11., "All are equally likely."),
        ]);
        assert_eq!(
            text,
            "Permutations\n▶ How many ways are there?\n▶ There are n! of them.\n▶ All are equally likely."
        );
    }

    #[test]
    fn letters_are_in_their_words() {
        let text = read(&[
            (65., 700., 10., "l"),
            (55., 650., 10., "h"),
            (50., 700., 10., "Gen"),
            (70., 700., 10., "ty and more"),
            (50., 675., 10., "goes on here"),
            (50., 650., 10., "T"),
            (60., 650., 10., "ree words"),
        ]);
        assert_eq!(text, "Genlty and more\ngoes on here\nThree words");
    }

    #[test]
    fn a_formula_that_is_printed_by_font_reads_from_left_to_right() {
        let text = read(&[
            (50., 720., 10., "the voltage is"),
            (55., 700., 10., "("),
            (65., 700., 10., ")"),
            (90., 700., 10., "sin("),
            (115., 700., 10., ")"),
            (50., 700., 10., "V"),
            (60., 700., 10., "t"),
            (110., 700., 10., "t"),
            (75., 700., 10., "="),
            (50., 680., 10., "at any time"),
        ]);
        assert_eq!(text, "the voltage is\nV(t) = sin(t)\nat any time");
    }

    #[test]
    fn two_columns_stay_apart() {
        let text = read(&[
            (50., 700., 10., "left one"),
            (50., 688., 10., "left two"),
            (50., 676., 10., "left three"),
            (200., 700., 10., "right one"),
            (200., 688., 10., "right two"),
        ]);
        let at = |words| text.find(words).unwrap();
        assert!(at("left three") < at("right one"), "{text}");
        assert!(at("right one") < at("right two"), "{text}");
    }

    #[test]
    fn a_table_with_little_room_keeps_its_cells() {
        // The name of the row is halfway down, on the same line as a part of the cell beside it.
        let cells = [
            (50., 690., 10., "Amylase"),
            (89., 700., 10., "breaks starch down"),
            (89., 690., 10., "into maltose in the"),
            (89., 680., 10., "mouth"),
        ];
        let mut late = cells.to_vec();
        late.rotate_left(1);
        for words in [&cells[..], &late] {
            let text = read(words);
            let lines: Vec<&str> = text.lines().map(str::trim).collect();
            assert!(lines.contains(&"into maltose in the"), "{text}");
        }
    }
}
