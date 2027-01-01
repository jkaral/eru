//! A sum checks itself as well: when the handwriting reader hesitated between 1.0 and 1.6, and only
//! with 1.6 the answer behind the "=" is right, 1.6 is on the page. Like `balance.rs` does for
//! equations, this only chooses between signs the reader thought of. And it never touches the answer,
//! so a student who got a sum wrong keeps the answer they wrote.

use std::ops::Range;

use crate::balance::{CLEARLY, Doubt};

/// An answer with fewer digits than this comes out by accident too often.
const DIGITS: usize = 3;

/// Put right the digits that the answers in `text` settle. Returns what changed.
pub fn settle(text: &mut String, doubts: &[Doubt]) -> Vec<Range<usize>> {
    let digits: Vec<&Doubt> = doubts
        .iter()
        .filter(|d| d.sign.is_ascii_digit() && text.as_bytes()[d.at].is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return vec![];
    }
    let mut places = vec![];
    for place in pairs(&signs(text)) {
        let sum = &text[place.clone()];
        let Some((false, answer)) = work_out(sum) else {
            continue;
        };
        let mut ways: Vec<&Doubt> = digits
            .iter()
            .copied()
            .filter(|d| place.contains(&d.at) && !answer.contains(&(d.at - place.start)))
            .filter(|d| work_out(&with(sum, d, place.start)).is_some_and(|w| w.0))
            .collect();
        ways.sort_by(|a, b| b.chance.total_cmp(&a.chance));
        let next = ways.get(1).map_or(0.0, |d| d.chance);
        if let Some(d) = ways.first() {
            println!(
                "~~ {} -> {} {:.3} {}",
                sum.replace("\n", " "),
                d.sign,
                d.chance,
                d.at - place.start
            );
        }
        if let Some(best) = ways.first().filter(|d| d.chance > next * CLEARLY) {
            *text = with(text, best, 0);
            places.push(best.at..best.at + 1);
        }
    }
    places
}

fn with(text: &str, doubt: &Doubt, start: usize) -> String {
    let at = doubt.at - start;
    format!("{}{}{}", &text[..at], doubt.sign, &text[at + 1..])
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum What {
    /// A number and how many digits it has: all that count, and behind the point.
    Number(f64, usize, usize),
    Plus,
    Minus,
    Times,
    Over,
    Power,
    Open,
    Close,
    Fraction,
    Root,
    Sin,
    Cos,
    Tan,
    /// "g", "mol CO2": counts as 1.
    Unit,
    Equals,
    Line,
    Point,
    Other,
}

#[derive(Debug, Clone)]
struct Sign {
    what: What,
    at: Range<usize>,
}

/// Units that stand without `\text` around them.
const UNITS: &str = "mol mmol g kg mg m cm mm km s min h L mL ml l N J kJ W kW V Pa kPa Hz";

fn signs(text: &str) -> Vec<Sign> {
    let mut signs: Vec<Sign> = vec![];
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let (at, rest) = (i, &text[i..]);
        i += c.len_utf8();
        let after_unit = signs.last().is_some_and(|s| s.what == What::Unit);
        let what = match c {
            ' ' | '$' | '&' | '\u{a0}' | '✓' => continue,
            '\n' => What::Line,
            '0'..='9' => {
                let (number, length) = number(rest);
                i = at + length;
                number
            }
            '+' => What::Plus,
            '-' | '−' | '–' => What::Minus,
            '·' | '×' | '*' | '⋅' => What::Times,
            '/' | '÷' => What::Over,
            '.' => What::Point,
            '^' => What::Power,
            '(' | '[' | '{' => What::Open,
            ')' | ']' | '}' => What::Close,
            '=' | '≈' => What::Equals,
            '%' | '°'
                if signs
                    .last()
                    .is_some_and(|s| matches!(s.what, What::Number(..))) =>
            {
                continue;
            }
            'π' => What::Number(std::f64::consts::PI, 9, 9),
            '\\' => {
                let length = rest[1..]
                    .find(|c: char| !c.is_ascii_alphabetic())
                    .unwrap_or(rest.len() - 1);
                i = at + 1 + length;
                match &rest[1..1 + length] {
                    "" => {
                        let next = rest[1..].chars().next();
                        i += next.map_or(0, char::len_utf8);
                        match next {
                            Some('\\') => What::Line,
                            Some(',' | ';' | ':' | '!' | ' ' | '%') => continue,
                            _ => What::Other,
                        }
                    }
                    "left" | "right" | "quad" | "qquad" | "displaystyle" => continue,
                    "text" | "mathrm" | "mathbf" => match rest[1 + length..].find('}') {
                        Some(end) if rest[1 + length..].starts_with('{') => {
                            i = at + 1 + length + end + 1;
                            i += raised(&text[i..]);
                            What::Unit
                        }
                        _ => What::Other,
                    },
                    "frac" | "dfrac" | "tfrac" => What::Fraction,
                    "sqrt" if !rest[1 + length..].starts_with('[') => What::Root,
                    "cdot" | "times" => What::Times,
                    "div" => What::Over,
                    "approx" | "simeq" => What::Equals,
                    "pi" => What::Number(std::f64::consts::PI, 9, 9),
                    "sin" => What::Sin,
                    "cos" => What::Cos,
                    "tan" => What::Tan,
                    _ => What::Other,
                }
            }
            c if c.is_ascii_alphabetic() => {
                let word = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || after_unit && "_{}".contains(c)))
                    .unwrap_or(rest.len());
                // "C_3H_6}{1}": what closes a fraction doesn't belong to it.
                let word = balanced(&rest[..word]);
                i = at + word.len();
                if UNITS.split(' ').any(|u| u == word) || after_unit && c.is_ascii_uppercase() {
                    i += raised(&text[i..]);
                    What::Unit
                } else {
                    What::Other
                }
            }
            _ => What::Other,
        };
        signs.push(Sign { what, at: at..i });
    }
    signs
}

/// The beginning of `word` up to a brace that closes nothing in it.
fn balanced(word: &str) -> &str {
    let mut open = 0;
    for (i, c) in word.char_indices() {
        match c {
            '{' if i > 0 && word.as_bytes()[i - 1] == b'_' => open += 1,
            '{' => return &word[..i],
            '}' if open == 0 => return &word[..i],
            '}' => open -= 1,
            _ => {}
        }
    }
    word
}

/// How long the power behind a unit is: "^2", "^{-1}".
fn raised(rest: &str) -> usize {
    let Some(power) = rest.strip_prefix('^') else {
        return 0;
    };
    match power.chars().next() {
        Some('{') => power.find('}').map_or(0, |end| end + 2),
        Some(c) if c.is_ascii_digit() => 2,
        _ => 0,
    }
}

/// The number that `rest` begins with, and its length.
fn number(rest: &str) -> (What, usize) {
    let b = rest.as_bytes();
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut length = digits(0);
    let before = length;
    // "1,000"
    while b.get(length) == Some(&b',') && digits(length + 1) == 3 && before < 4 {
        length += 4;
    }
    let whole = length;
    if b.get(length) == Some(&b'.') && digits(length + 1) > 0 {
        length += 1 + digits(length + 1);
    }
    let text = rest[..length].replace(',', "");
    let count = text.trim_start_matches(['0', '.']).replace('.', "").len();
    let behind = length.saturating_sub(whole + 1);
    // "1.2.3" and "3rd" are no numbers.
    let more = b.get(length) == Some(&b'.') && digits(length + 1) > 0;
    match text.parse() {
        Ok(n) if !more => (What::Number(n, count, behind), length),
        _ => (What::Other, length),
    }
}

/// Where "a = b" stands, for every "=". A line that begins with "=" goes on from the one before.
fn pairs(signs: &[Sign]) -> Vec<Range<usize>> {
    let mut sides: Vec<(Range<usize>, bool)> = vec![];
    let mut from = 0;
    for (i, s) in signs.iter().enumerate() {
        let next = signs[i + 1..].iter().find(|s| s.what != What::Line);
        let ends = s.what == What::Line && next.is_none_or(|n| n.what != What::Equals);
        if ends || s.what == What::Equals {
            sides.push((from..i, s.what == What::Equals));
            from = i + 1;
        }
    }
    sides.push((from..signs.len(), false));
    let place = |side: &Range<usize>| {
        let side: Vec<&Sign> = signs[side.clone()]
            .iter()
            .filter(|s| s.what != What::Line)
            .collect();
        // "a) 2 + 3", "1. 2 + 3"
        let numbered = match side[..] {
            [_, mark, _, ..] => matches!(mark.what, What::Close | What::Point),
            _ => false,
        };
        let side = &side[if numbered { 2 } else { 0 }..];
        Some(side.first()?.at.start..side.last()?.at.end)
    };
    sides
        .windows(2)
        .filter(|w| w[0].1)
        .filter_map(|w| Some(place(&w[0].0)?.start..place(&w[1].0)?.end))
        .collect()
}

/// Is "a = b" right, and where is the answer? None when that can't be worked out, or says too little.
fn work_out(sum: &str) -> Option<(bool, Range<usize>)> {
    let signs: Vec<Sign> = signs(sum)
        .into_iter()
        .filter(|s| s.what != What::Line)
        .collect();
    let equals = signs.iter().position(|s| s.what == What::Equals)?;
    let (left, right) = (&signs[..equals], &signs[equals + 1..]);
    // One side is the answer: a number, maybe with a unit.
    let answer = |side: &[Sign]| match side {
        [first, units @ ..]
            if units
                .iter()
                .all(|s| matches!(s.what, What::Unit | What::Over)) =>
        {
            match first.what {
                What::Number(n, count, behind) if count >= DIGITS => Some((n, behind)),
                _ => None,
            }
        }
        _ => None,
    };
    let ((n, behind), sum, answer) = match (answer(left), answer(right)) {
        (None, Some(n)) => (n, left, right),
        (Some(n), None) => (n, right, left),
        _ => return None,
    };
    // Rounded, or cut off.
    let last = 10f64.powi(-(behind as i32));
    let is_near = |value: f64| (-0.501 * last..last).contains(&((value - n) * n.signum()));
    let place = answer[0].at.clone();
    let mut known = false;
    for degrees in [true, false] {
        let mut read = Read {
            signs: sum,
            at: 0,
            degrees,
            worked: false,
        };
        let Some(value) = read.sum().filter(|v| v.is_finite()) else {
            continue;
        };
        if read.at < sum.len() || !read.worked {
            continue;
        }
        if is_near(value) {
            return Some((true, place));
        }
        known = true;
    }
    known.then_some((false, place))
}

struct Read<'a> {
    signs: &'a [Sign],
    at: usize,
    degrees: bool,
    /// Something was added, multiplied or so.
    worked: bool,
}

impl Read<'_> {
    fn peek(&self) -> Option<What> {
        self.signs.get(self.at).map(|s| s.what)
    }

    fn take(&mut self, what: What) -> bool {
        let is = self.peek() == Some(what);
        self.at += usize::from(is);
        is
    }

    fn sum(&mut self) -> Option<f64> {
        let mut all = self.product()?;
        loop {
            if self.take(What::Plus) {
                all += self.product()?;
            } else if self.take(What::Minus) {
                all -= self.product()?;
            } else {
                return Some(all);
            }
            self.worked = true;
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut all = self.power()?;
        loop {
            if self.take(What::Times) {
                all *= self.power()?;
            } else if self.take(What::Over) {
                all /= self.power()?;
            } else if self.take(What::Unit) {
                continue;
            } else if matches!(
                self.peek(),
                Some(What::Open | What::Fraction | What::Root | What::Sin | What::Cos | What::Tan)
            ) {
                all *= self.power()?;
            } else {
                return Some(all);
            }
            self.worked = true;
        }
    }

    fn power(&mut self) -> Option<f64> {
        if self.take(What::Minus) {
            return Some(-self.power()?);
        }
        let base = self.one()?;
        if self.take(What::Power) {
            self.worked = true;
            return Some(base.powf(self.one()?));
        }
        Some(base)
    }

    fn group(&mut self) -> Option<f64> {
        let n = self.take(What::Open).then(|| self.sum())??;
        self.take(What::Close).then_some(n)
    }

    fn one(&mut self) -> Option<f64> {
        let what = self.peek()?;
        if what == What::Open {
            return self.group();
        }
        self.at += 1;
        let angle = |n: f64, degrees| if degrees { n.to_radians() } else { n };
        match what {
            What::Number(n, ..) => Some(n),
            What::Unit => Some(1.0),
            What::Fraction => {
                self.worked = true;
                Some(self.group()? / self.group()?)
            }
            What::Root => {
                self.worked = true;
                Some(self.group()?.sqrt())
            }
            What::Sin | What::Cos | What::Tan => {
                self.worked = true;
                // "sin^2" and "sin^{-1}" are something else.
                let n = angle(self.one()?, self.degrees);
                Some(match what {
                    What::Sin => n.sin(),
                    What::Cos => n.cos(),
                    _ => n.tan(),
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comes_out(sum: &str) -> Option<bool> {
        Some(work_out(sum)?.0)
    }

    #[test]
    fn works_out_sums_as_they_are_written() {
        for right in [
            r"\frac{1.6 \, \text{mol} \, CH_4}{1} \cdot \frac{2 \, \text{mol} \, H_2O}{1 \, \text{mol} \, C_{1}H_{4}} \cdot \frac{18.02 \, \text{g} \, H_2O}{\text{mol} \, H_2O} = 57.66 \, \text{g} \, H_2O",
            r"180 - (72 + 51.283) = 56.717",
            r"\frac{\sin (56.717) \cdot 9}{\sin (72)} = 7.9109200",
            r"\frac{3.86 - 0.4}{2}$$ $$= 1.73",
            r"\frac{3.5}{5.6} \cdot 100 = 62.5\%",
            r"\sqrt{2} ≈ 1.41",
            r"0.5 \cdot 2.5 \text{ kg} \cdot (3.0 \text{ m/s})^2 = 11.25 J",
            "2^{10} = 1,024",
            "9.81 m/s^2 × 2.50 s = 24.5 m/s",
        ] {
            assert_eq!(comes_out(right), Some(true), "{right}");
        }
        assert_eq!(comes_out("12.5 + 2 = 14.6"), Some(false));
        for unknown in [
            "x + 2 = 14.5",
            "2 + 2 = 5",
            "14.5 = 14.6",
            "C = 7.9103261",
            r"\sin^{-1}(0.5) = 30.5",
            "1.2.3 + 4 = 5.55",
            "2F + 3 = 13.5",
            r"v_1 + 2 = 5.55",
        ] {
            assert_eq!(comes_out(unknown), None, "{unknown}");
        }
    }

    fn settled(text: &str, hesitated: &[(&str, usize, char, f32)]) -> String {
        let doubts: Vec<Doubt> = hesitated
            .iter()
            .map(|(near, i, sign, chance)| Doubt {
                at: text.find(near).unwrap() + i,
                sign: *sign,
                chance: *chance,
            })
            .collect();
        let mut text = text.to_string();
        settle(&mut text, &doubts);
        text
    }

    #[test]
    fn the_answer_settles_a_doubt() {
        // The likeliest second guess is a 9, and a 6 is right.
        let read = r"a) $\frac{1.0 \, \text{mol} \, CH_4}{1} \cdot \frac{2 \, \text{mol} \, H_2O}{1 \, \text{mol} \, CH_4} \cdot \frac{18.02 \, \text{g}}{\text{mol}} = 57.66 \, \text{g} \, H_2O$ ✓";
        assert_eq!(
            settled(read, &[("1.0", 2, '9', 0.5), ("1.0", 2, '6', 0.1)]),
            read.replace("1.0", "1.6")
        );
        let lines = "$$\na = \\frac{3.86 - 0.7}{2}\n$$\n\n$$\n= 1.73\n$$\n";
        assert_eq!(
            settled(lines, &[("0.7", 2, '4', 0.1), ("0.7", 2, '1', 0.4)]),
            lines.replace("0.7", "0.4")
        );
    }

    #[test]
    fn what_the_student_wrote_stays() {
        // Their own mistake, a sum that is right, and two ways that are as likely.
        for (read, doubts) in [
            ("12.5 × 8 = 105", &[("105", 2, '0', 0.9)][..]),
            ("12.5 + 2 = 14.5", &[("12.5", 3, '6', 0.9)]),
            (
                "12.5 + 2.5 = 16.0",
                &[("12.5", 1, '3', 0.2), ("2.5 =", 0, '3', 0.1)],
            ),
        ] {
            assert_eq!(settled(read, doubts), read);
        }
    }
}
