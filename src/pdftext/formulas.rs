//! Formulas that a program prints font by font: first "28.6 = 9.7 10", then "G K", and then "Δ ⇒". The
//! equations of Word do that in a PDF. This finds such a part of the page, and puts its signs in the order
//! in which people read them: along the line, with the small ones behind what they stand on, and the
//! upper part of a fraction before the lower one.

use super::order::Printed;

/// Smaller than this, next to the others, is an exponent or an index.
const SMALL: f64 = 0.85;
/// How far the parts of a fraction are from its line, next to the size of the letters.
const FAR: f64 = 1.5;
/// What is further away on a line isn't part of the formula.
const COLUMN: f64 = 4.0;

/// Signs that stand on the line itself, and not in a part of a fraction.
const SAYS: &str = "=≈≃≅∼<>≤≥⇒→∝≡≠⇔";

pub fn in_order(mut signs: Vec<Printed>) -> Vec<Printed> {
    for (from, to) in blocks(&signs) {
        if !is_formula(&signs[from..=to]) || has_more(&signs, from, to) {
            continue;
        }
        let part = &signs[from..=to];
        let all: Vec<usize> = (0..part.len()).filter(|i| !part[*i].is_blank()).collect();
        let order = read(part, all, 0);
        let mut new: Vec<Printed> = vec![];
        let mut last = None;
        for (i, y) in order {
            let mut sign = part[i].clone();
            sign.at.m32 = y;
            sign.moved |= last.is_some_and(|last| last + 1 != i);
            last = Some(i);
            new.push(sign);
        }
        // Without the spaces in between, as in a PDF from LaTeX.
        if way(new.iter()) >= way(part.iter().filter(|s| !s.is_blank())) {
            continue;
        }
        let blank = part.iter().filter(|s| s.is_blank()).cloned();
        let blank: Vec<Printed> = blank.collect();
        let count = new.len() + blank.len();
        if count != part.len() {
            continue;
        }
        for (sign, new) in signs[from..=to]
            .iter_mut()
            .zip(new.into_iter().map(Some).chain(blank.iter().map(|_| None)))
        {
            match new {
                Some(new) => *sign = new,
                None => sign.letters.clear(),
            }
        }
    }
    signs.retain(|s| !s.letters.is_empty());
    let mut number = 0;
    for sign in &mut signs {
        sign.number = number;
        number += usize::from(!sign.is_blank());
    }
    signs
}

/// How far the eye goes from each sign to the next one. It is less in the order in which people read.
fn way<'a>(signs: impl Iterator<Item = &'a Printed>) -> f64 {
    let mut way = 0.0;
    let mut last: Option<&Printed> = None;
    for sign in signs {
        if let Some(last) = last {
            way += (sign.from() - last.to()).abs() + (sign.y() - last.y()).abs();
        }
        last = Some(sign);
    }
    way
}

/// Where such formulas begin and end among the signs: on a line of theirs, what stands further to the left
/// was printed later, and nothing of other lines in between.
fn blocks(signs: &[Printed]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = vec![];
    let lines = super::order::lines(signs);
    // Columns, and the numbers of pages and formulas, are far away.
    let far = |a: &usize, b: &usize| signs[*b].from() - signs[*a].to() < signs[*a].tall() * COLUMN;
    let lines = lines
        .iter()
        .flat_map(|l| l.chunk_by(far))
        .map(<[usize]>::to_vec);
    for line in lines {
        let size = signs[line[0]].tall();
        let y = signs[line[0]].y();
        let gap = |w: &[usize]| (signs[w[1]].from() - signs[w[0]].to()) / size;
        // Two texts on top of each other.
        if line.windows(2).any(|w| gap(w) < -0.25) {
            continue;
        }
        let is_near = |i: usize| signs[i].is_blank() || (signs[i].y() - y).abs() < size * FAR;
        let mut printed = line.clone();
        printed.sort_unstable();
        // Parts of the line that were printed without anything of other lines in between.
        for part in printed.chunk_by(|a, b| b - a < 400 && (*a..*b).all(is_near)) {
            let is_back = part
                .windows(2)
                .filter(|w| signs[w[1]].from() < signs[w[0]].from() - size * 0.1);
            if part.len() == line.len() && is_back.count() > 0 {
                out.push((part[0], part[part.len() - 1]));
            }
        }
    }
    // What was printed right before or after it, and is above or below it. The next part may belong to it too.
    let mut whole = joined(out);
    for _ in 0..3 {
        let before = whole.clone();
        for block in &mut whole {
            *block = with_near(signs, *block);
        }
        whole = joined(whole);
        if whole == before {
            break;
        }
    }
    whole.retain(|(from, to)| {
        signs[*from..=*to]
            .iter()
            .all(|s| s.is_blank() || s.is_upright())
    });
    whole
}

/// This part of the page with what was printed right before or after it, and is above or below it.
fn with_near(signs: &[Printed], (from, to): (usize, usize)) -> (usize, usize) {
    let inside = || signs[from..=to].iter().filter(|s| !s.is_blank());
    let size = inside().map(Printed::tall).fold(0.0, f64::max);
    let edge = |of: fn(&Printed) -> f64, best: fn(f64, f64) -> f64| {
        inside().map(of).reduce(best).unwrap_or(0.0)
    };
    let (left, right) = (edge(Printed::from, f64::min), edge(Printed::to, f64::max));
    let (low, high) = (edge(Printed::y, f64::min), edge(Printed::y, f64::max));
    let belongs = |s: &Printed| {
        let room = if s.is_large() { size * 0.9 } else { size * 0.3 };
        s.is_upright()
            && s.tall() < size * 1.5
            && s.to() > left - room
            && s.from() < right + room
            && s.y() > low - size * 0.9
            && s.y() < high + size * 0.9
    };
    let (mut first, mut last) = (from, to);
    while let Some(i) = (0..first)
        .rev()
        .take(3)
        .find(|i| !signs[*i].is_blank())
        .filter(|i| belongs(&signs[*i]))
    {
        first = i;
    }
    while let Some(i) = (last + 1..signs.len())
        .take(3)
        .find(|i| !signs[*i].is_blank())
        .filter(|i| belongs(&signs[*i]))
    {
        last = i;
    }
    (first, last)
}

/// Are there signs of a formula in it, or small ones? The cells of a table are printed one by one too.
fn is_formula(part: &[Printed]) -> bool {
    let signs = || part.iter().filter(|s| !s.is_blank());
    let size = signs().map(Printed::tall).fold(0.0, f64::max);
    signs().any(|s| {
        s.tall() < size * SMALL
            || s.letters
                .contains(|c| SAYS.contains(c) || "+−×·⋅∑∏∫√∂".contains(c))
    })
}

/// Was one of its small signs printed somewhere else?
fn has_more(signs: &[Printed], from: usize, to: usize) -> bool {
    let inside = || signs[from..=to].iter().filter(|s| !s.is_blank());
    let size = inside().map(Printed::tall).fold(0.0, f64::max);
    let is_here = |s: &Printed| {
        !s.is_blank()
            && s.is_upright()
            && s.tall() < size * SMALL
            && inside().any(|i| {
                i.tall() > size * SMALL
                    && i.gap(s) < size * 0.1
                    && (-0.4..0.6).contains(&((s.y() - i.y()) / size))
            })
    };
    let near =
        |far: usize| (from.saturating_sub(far)..from).chain(to + 1..(to + far).min(signs.len()));
    near(400).any(|i| is_here(&signs[i]))
}

/// Parts that overlap or follow right behind each other on the page are one.
fn joined(mut all: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    all.sort_unstable();
    let mut whole: Vec<(usize, usize)> = vec![];
    for (from, to) in all {
        match whole.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => whole.push((from, to)),
        }
    }
    whole
}

/// These signs in the order in which they are read, and how high each of them stands.
fn read(signs: &[Printed], all: Vec<usize>, deep: usize) -> Vec<(usize, f64)> {
    let size = |i: usize| signs[i].tall();
    let words = || all.iter().filter(|i| !signs[**i].is_large());
    let largest = words().map(|i| size(*i)).fold(0.0, f64::max);
    if largest == 0.0 || deep > 4 {
        let mut all = all;
        all.sort_by(|a, b| signs[*a].from().total_cmp(&signs[*b].from()));
        return all.into_iter().map(|i| (i, signs[i].y())).collect();
    }
    let (large, small): (Vec<usize>, Vec<usize>) =
        all.iter().partition(|i| size(**i) >= largest * SMALL);
    let mut rows: Vec<Row> = vec![];
    for i in large.iter().copied().filter(|i| !signs[*i].is_large()) {
        let y = signs[i].y();
        match rows.iter_mut().find(|r| (r.y - y).abs() < largest * 0.1) {
            Some(row) => row.signs.push(i),
            None => rows.push(Row { y, signs: vec![i] }),
        }
    }
    // High brackets hang down from the line.
    let brackets = large.into_iter().filter(|i| signs[*i].is_large());
    let (tall, brackets): (Vec<usize>, Vec<usize>) = brackets.partition(|i| is_piece(&signs[*i]));
    let mut brackets: Vec<Vec<usize>> = brackets.into_iter().map(|i| vec![i]).collect();
    brackets.extend(tall_ones(signs, tall, largest));
    // What stands right behind a tall one is raised less far from the line than it looks.
    let mut is_tall = vec![false; signs.len()];
    let says = |r: &Row| {
        r.signs
            .iter()
            .any(|i| signs[*i].letters.contains(|c| SAYS.contains(c)))
    };
    for bracket in brackets {
        let sign = &signs[bracket[0]];
        let y = middle(signs, &bracket, largest);
        let is_high = bracket.len() > 1 || sign.tall() > largest * 1.25;
        let far = |r: &Row| {
            let others = r.signs.iter().map(|o| sign.gap(&signs[*o]));
            let beside = others.fold(f64::INFINITY, f64::min);
            // Nothing stands behind a bracket, so it is on another line.
            let is_through = beside < -largest * 0.2;
            // A tall one stands around a fraction, so the rest of its line is in the middle.
            let is_between = is_high && says(r) && (r.y - y).abs() < largest * 0.8;
            let more = if is_through { largest * 9.0 } else { 0.0 };
            let less = if is_between { largest * 0.8 } else { 0.0 };
            (r.y - y).abs() + beside.max(0.0) + more - less
        };
        if let Some(row) = rows.iter_mut().min_by(|a, b| far(a).total_cmp(&far(b))) {
            for i in bracket.iter().filter(|_| bracket.len() > 1) {
                is_tall[*i] = true;
            }
            row.signs.extend(bracket);
        }
    }
    for row in &mut rows {
        row.signs
            .sort_by(|a, b| signs[*a].from().total_cmp(&signs[*b].from()));
    }
    rows.sort_by(|a, b| b.y.total_cmp(&a.y));
    // The small ones behind each of the others, and those in front of all.
    let mut behind: Vec<Vec<usize>> = vec![vec![]; signs.len()];
    let mut alone = vec![];
    let mut down = vec![0.0; signs.len()];
    for run in runs(signs, small, largest) {
        let (first, last) = (&signs[run[0]], &signs[run[run.len() - 1]]);
        let bases = rows
            .iter()
            .flat_map(|r| (0..r.signs.len()).map(move |n| (r, n)));
        // The nearest one, and of two above each other the one it stands on.
        let far = |(row, n): (&Row, usize)| {
            let base = &signs[row.signs[n]];
            let up = (first.y() - row.y) / largest;
            let is_above = first.from() < base.to() && last.to() > base.from();
            if base.is_large() && is_above && up.abs() < FAR * 1.5 {
                return Some((base_of(signs, row, n, last), up.abs() * 0.3));
            }
            let beside = (first.from() - base.to()).max(0.0) / largest;
            // The limits of an integral are right behind its ends.
            let is_integral = base.letters.contains(['∫', '∬', '∮']);
            if is_integral && base.from() < first.from() && beside < 0.3 && up.abs() < FAR {
                return Some((row.signs[n], beside * 0.5));
            }
            if is_tall[row.signs[n]]
                && base.from() < first.from()
                && beside < 0.15
                && !is_above
                && up > 0.0
                && up < FAR
            {
                // Behind the last piece of it.
                return Some((row.signs[n], beside - n as f64 * 1e-6));
            }
            if up.abs() > FAR {
                return None;
            }
            // What is below "lim" or "sup" belongs behind the word.
            if is_above && up < -0.45 {
                return Some((base_of(signs, row, n, last), up.abs()));
            }
            if base.from() >= first.from() || base.to() > first.from() + largest * 0.25 {
                return None;
            }
            let high = if up > 0.0 {
                (up - 0.4).abs() * 3.0
            } else {
                (up + 0.2).abs() * 4.0
            };
            Some((row.signs[n], beside + high))
        };
        match bases.filter_map(far).min_by(|a, b| a.1.total_cmp(&b.1)) {
            Some((base, _)) => {
                if is_tall[base]
                    && let Some(row) = rows.iter().find(|r| r.signs.contains(&base))
                {
                    let up = row.y + largest * 0.45 - first.y();
                    for i in &run {
                        down[*i] = up.min(0.0);
                    }
                }
                behind[base].extend(run);
            }
            None => alone.extend(run),
        }
    }
    let mut is_main: Vec<bool> = {
        let any = rows.iter().any(says);
        let middle = (rows.len() == 3).then_some(1);
        (0..rows.len())
            .map(|n| {
                let near = |m: usize| m != n && (rows[m].y - rows[n].y).abs() < largest * FAR;
                match (any, middle) {
                    (true, _) => {
                        says(&rows[n]) || !(0..rows.len()).any(|m| near(m) && says(&rows[m]))
                    }
                    (false, Some(middle)) => n == middle || !near(middle),
                    _ => true,
                }
            })
            .collect()
    };
    // The parts of a fraction have nothing above or below them on the line. Other lines do.
    let is_large = |i: usize| signs[i].is_large();
    let over = |a: usize, b: usize| {
        let of =
            |r: &Row| -> Vec<usize> { r.signs.iter().copied().filter(|i| !is_large(*i)).collect() };
        let (a, b) = (of(&rows[a]), of(&rows[b]));
        a.iter().any(|a| {
            b.iter().any(|b| {
                let narrow =
                    (signs[*a].to() - signs[*a].from()).min(signs[*b].to() - signs[*b].from());
                -signs[*a].gap(&signs[*b]) > narrow * 0.4
            })
        })
    };
    for n in 0..rows.len() {
        let near = |m: &usize| is_main[*m] && (rows[*m].y - rows[n].y).abs() < largest * FAR;
        if !is_main[n] {
            let nearest = (0..rows.len()).filter(near).min_by(|a, b| {
                let far = |m: usize| (rows[m].y - rows[n].y).abs();
                far(*a).total_cmp(&far(*b))
            });
            is_main[n] = nearest.is_none_or(|m| over(n, m));
        }
    }
    let mains: Vec<usize> = (0..rows.len()).filter(|n| is_main[*n]).collect();
    let main_of = |n: usize| {
        let far = |m: &usize| (rows[*m].y - rows[n].y).abs();
        mains
            .iter()
            .copied()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
    };
    let mut out = read_small(signs, alone, deep);
    for main in &mains {
        let others: Vec<&Row> = (0..rows.len())
            .filter(|n| !is_main[*n] && main_of(*n) == Some(*main))
            .map(|n| &rows[n])
            .collect();
        let mut done = vec![0; others.len()];
        let row = &rows[*main];
        for next in row.signs.iter().copied().map(Some).chain([None]) {
            // The parts of fractions that stand before this sign.
            for (row, done) in others.iter().zip(&mut done) {
                while let Some(i) = row.signs.get(*done).copied() {
                    if next.is_some_and(|next| signs[next].from() < signs[i].from()) {
                        break;
                    }
                    *done += 1;
                    out.push((i, row.height(signs, i)));
                    out.extend(read_small(signs, std::mem::take(&mut behind[i]), deep));
                }
            }
            if let Some(i) = next {
                out.push((i, row.height(signs, i)));
                out.extend(read_small(signs, std::mem::take(&mut behind[i]), deep));
            }
        }
    }
    for (i, y) in &mut out {
        *y += down[*i];
    }
    out
}

fn read_small(signs: &[Printed], all: Vec<usize>, deep: usize) -> Vec<(usize, f64)> {
    if all.is_empty() {
        vec![]
    } else {
        read(signs, all, deep + 1)
    }
}

/// Small signs that stand next to each other, such as "k=1".
fn runs(signs: &[Printed], mut all: Vec<usize>, largest: f64) -> Vec<Vec<usize>> {
    all.sort_by(|a, b| signs[*a].from().total_cmp(&signs[*b].from()));
    let mut runs: Vec<Vec<usize>> = vec![];
    for i in all {
        let sign = &signs[i];
        let fits = |run: &&mut Vec<usize>| {
            let last = &signs[run[run.len() - 1]];
            (last.y() - sign.y()).abs() < largest * 0.05 && last.gap(sign) < largest * 0.25
        };
        match runs.iter_mut().rev().take(6).find(fits) {
            Some(run) => run.push(i),
            None => runs.push(vec![i]),
        }
    }
    runs
}

/// The last letter of the word that has this sign above or below it.
fn base_of(signs: &[Printed], row: &Row, mut n: usize, below: &Printed) -> usize {
    while let Some(next) = row.signs.get(n + 1).map(|i| &signs[*i]) {
        let sign = &signs[row.signs[n]];
        let is_word = |s: &Printed| s.letters.chars().all(char::is_alphabetic);
        let is_next = is_word(sign) && is_word(next) && next.gap(sign) < sign.tall() * 0.15;
        if !is_next || next.from() > below.to() + sign.tall() {
            break;
        }
        n += 1;
    }
    row.signs[n]
}

/// A bracket as high as a fraction is printed in pieces: its upper end, its lower end, and more.
fn is_piece(sign: &Printed) -> bool {
    let piece = |c| crate::office::piece(c).is_some();
    sign.letters.chars().all(piece)
}

/// The pieces of each bracket.
fn tall_ones(signs: &[Printed], mut pieces: Vec<usize>, largest: f64) -> Vec<Vec<usize>> {
    // From the upper end down. That one stands for all of it.
    pieces.sort_by(|a, b| signs[*b].y().total_cmp(&signs[*a].y()));
    let mut all: Vec<Vec<usize>> = vec![];
    for i in pieces {
        let fits = |bracket: &&mut Vec<usize>| {
            let same = (signs[bracket[0]].from() - signs[i].from()).abs() < largest * 0.1;
            same && bracket
                .iter()
                .any(|o| (signs[*o].y() - signs[i].y()).abs() < largest * 1.5)
        };
        match all.iter_mut().find(fits) {
            Some(bracket) => bracket.push(i),
            None => all.push(vec![i]),
        }
    }
    all
}

/// How high the line of a bracket is.
fn middle(signs: &[Printed], bracket: &[usize], largest: f64) -> f64 {
    if bracket.len() < 2 {
        // A larger sign goes down further.
        let sign = &signs[bracket[0]];
        return sign.y() + (sign.tall() - largest).max(0.0) * 0.25;
    }
    let ends = [bracket[0], bracket[bracket.len() - 1]];
    ends.iter().map(|i| signs[*i].y()).sum::<f64>() / 2.0 + largest * 0.1
}

/// Signs on one line.
struct Row {
    y: f64,
    signs: Vec<usize>,
}

impl Row {
    fn height(&self, signs: &[Printed], i: usize) -> f64 {
        if signs[i].is_large() {
            self.y
        } else {
            signs[i].y()
        }
    }
}
