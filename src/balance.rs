//! Chemical equations check themselves: both sides have the same atoms. When the handwriting reader
//! hesitated between two signs, as between C₃H₆ and C₃H₈ or between SO₂ and 5O₂, and only one of them
//! makes the equation come out, that one is on the page.
//!
//! An equation is never changed where the reader was sure, so what the student got wrong stays
//! as they wrote it. Every change keeps the length of the text.

use std::collections::BTreeMap;
use std::ops::Range;

/// Another sign the reader thought of for the one at `at` (bytes in the text).
#[derive(Debug, Clone, PartialEq)]
pub struct Doubt {
    pub at: usize,
    pub sign: char,
    /// How likely the reader found it, next to the sign it chose: 1 is as likely.
    pub chance: f32,
}

/// Signs the reader found less likely than this weren't worth a thought.
pub const WORTH: f32 = 0.01;
/// The most signs that change in one equation. With three, a page that is hard to read can turn into
/// another equation that comes out too.
const MOST: usize = 2;
/// Only this many doubts of an equation are tried, the likeliest first.
const TRIED: usize = 24;
/// Two ways to make an equation come out are told apart when one is this much likelier.
pub const CLEARLY: f32 = 5.0;

/// What the reader thought of in place of `piece`, which begins at `from`: one other sign of the same
/// length. `others` are the pieces it could have written, and how likely next to this one.
pub fn doubts(
    piece: &[u8],
    from: usize,
    others: impl Iterator<Item = (Vec<u8>, f32)>,
) -> Vec<Doubt> {
    let Ok(piece) = std::str::from_utf8(piece) else {
        return vec![];
    };
    let word = piece.trim_start();
    let from = from + piece.len() - word.len();
    let mut found: Vec<Doubt> = vec![];
    for (other, chance) in others {
        let Ok(other) = std::str::from_utf8(&other).map(str::trim_start) else {
            continue;
        };
        // A "5" looks like an "S". The reader writes a space first, and then the number.
        let (at, sign) = if word.starts_with('S') && (other.is_empty() || other == "5") {
            (from, '5')
        } else if word.len() == other.len() {
            let mut differ = word
                .char_indices()
                .zip(other.chars())
                .filter(|(a, b)| a.1 != *b);
            match (differ.next(), differ.next()) {
                (Some(((i, old), new)), None)
                    if old.len_utf8() == new.len_utf8()
                        && plain(old).is_ascii_alphanumeric()
                        && plain(new).is_ascii_alphanumeric() =>
                {
                    (from + i, new)
                }
                _ => continue,
            }
        } else {
            continue;
        };
        match found.iter_mut().find(|d| (d.at, d.sign) == (at, sign)) {
            Some(d) => d.chance += chance,
            None => found.push(Doubt { at, sign, chance }),
        }
    }
    found
}

/// Put right what `doubts` and the other side of each equation settle. Returns what changed.
pub fn settle(text: &mut String, doubts: &[Doubt]) -> Vec<Range<usize>> {
    let signs = signs(text);
    let mut changed: Vec<Doubt> = vec![];
    for line in signs.split(|s| s.sign == '\n') {
        for at in equations(line) {
            let found = put_right(&line[at], doubts).unwrap_or_default();
            changed.extend(found.into_iter().cloned());
        }
        let twos = twos(line);
        let fixed = with(line, &twos.iter().collect::<Vec<_>>());
        for at in equations(&fixed) {
            if read_equation(&fixed[at.clone()]).is_some_and(|e| e.left == e.right) {
                let here = |d: &Doubt| line[at.clone()].iter().any(|s| s.at == d.at);
                changed.extend(twos.iter().filter(|d| here(d)).cloned());
            }
        }
    }
    let mut places = vec![];
    for d in changed {
        let place = d.at..d.at + d.sign.len_utf8();
        text.replace_range(place.clone(), d.sign.encode_utf8(&mut [0; 4]));
        places.push(place);
    }
    places
}

/// A "z" in front of a formula, as in "z HCl", is how some write a 2.
fn twos(line: &[Sign]) -> Vec<Doubt> {
    let is_two = |i: usize| {
        line[i].sign == 'z'
            && (i == 0 || !line[i - 1].sign.is_alphanumeric())
            && line[i + 1..]
                .iter()
                .find(|s| s.sign != ' ')
                .is_some_and(|s| s.sign.is_ascii_uppercase())
    };
    (0..line.len())
        .filter(|&i| is_two(i))
        .map(|i| Doubt {
            at: line[i].at,
            sign: '2',
            chance: 1.0,
        })
        .collect()
}

/// The doubts that make an equation come out which doesn't, if there is one clear way.
fn put_right<'a>(equation: &[Sign], doubts: &'a [Doubt]) -> Option<Vec<&'a Doubt>> {
    if read_equation(equation).is_none_or(|e| e.left == e.right) {
        return None;
    }
    let mut here: Vec<&Doubt> = doubts
        .iter()
        .filter(|d| equation.iter().any(|s| s.at == d.at))
        .collect();
    here.sort_by(|a, b| b.chance.total_cmp(&a.chance));
    here.truncate(TRIED);
    let mut ways: Vec<(f32, Vec<&Doubt>)> = vec![];
    let mut open: Vec<(usize, Vec<&Doubt>)> = vec![(0, vec![])];
    while let Some((from, chosen)) = open.pop() {
        if !chosen.is_empty() && settles(&with(equation, &chosen), &chosen) {
            ways.push((chosen.iter().map(|d| d.chance).product(), chosen));
            continue;
        }
        if chosen.len() < MOST {
            for (i, d) in here.iter().enumerate().skip(from) {
                if chosen.iter().all(|c| c.at != d.at) {
                    open.push((i + 1, chosen.iter().copied().chain([*d]).collect()));
                }
            }
        }
    }
    ways.sort_by(|a, b| b.0.total_cmp(&a.0));
    let next = ways.get(1).map_or(0.0, |w| w.0);
    let Some((chance, best)) = ways.into_iter().next() else {
        return no_sulfur(equation, &here);
    };
    (chance > next * CLEARLY).then_some(best)
}

/// Sulfur on one side only is a 5, also when the student didn't balance the rest.
fn no_sulfur<'a>(equation: &[Sign], here: &[&'a Doubt]) -> Option<Vec<&'a Doubt>> {
    let has = |atoms: &Atoms| atoms.contains_key("S");
    let fives: Vec<&Doubt> = here
        .iter()
        .copied()
        .filter(|d| d.sign == '5' && equation.iter().any(|s| s.at == d.at && s.sign == 'S'))
        .collect();
    let before = read_equation(equation)?;
    let after = read_equation(&with(equation, &fives))?;
    (has(&before.left) != has(&before.right) && !has(&after.left) && !has(&after.right))
        .then_some(fives)
}

/// Does the equation come out with these signs, and is that no accident? Numbers in front of a
/// formula are there to make it come out. A formula itself has to agree with more than two elements:
/// "Fe + Fe2O3 → Fe3O3" comes out too.
fn settles(equation: &[Sign], chosen: &[&Doubt]) -> bool {
    let in_front = |d: &&Doubt| {
        let at = equation.iter().position(|s| s.at == d.at).unwrap_or(0);
        let before = equation[..at].iter().rev().map(|s| s.sign);
        let before = before.into_iter().find(|c| !c.is_ascii_digit());
        equation[at].sign.is_ascii_digit() && !before.is_some_and(|c| c.is_alphabetic() || c == ')')
    };
    read_equation(equation)
        .is_some_and(|e| e.left == e.right && (e.left.len() > 2 || chosen.iter().all(in_front)))
}

/// One sign of a formula without what LaTeX puts around it, and where it stands in the text.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sign {
    sign: char,
    at: usize,
}

const ARROW: char = '→';
/// Something that can't be part of an equation.
const OTHER: char = '\0';

fn plain(c: char) -> char {
    match c {
        '₀'..='₉' => char::from(b'0' + (c as u32 - '₀' as u32) as u8),
        '⟶' | '⇌' | '=' | '⇄' | '↔' => ARROW,
        '\u{a0}' | '\u{2009}' => ' ',
        c => c,
    }
}

fn signs(text: &str) -> Vec<Sign> {
    let mut signs: Vec<Sign> = vec![];
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let (at, rest) = (i, &text[i..]);
        i += c.len_utf8();
        let sign = if let Some(command) = rest.strip_prefix('\\') {
            let name = command
                .find(|c: char| !c.is_ascii_alphabetic())
                .unwrap_or(command.len());
            i = at + 1 + name;
            match &command[..name] {
                "" => {
                    i += command.chars().next().map_or(0, char::len_utf8);
                    match command.chars().next() {
                        Some('\\') => '\n',
                        Some(',' | ';' | ' ' | ':' | '!') => ' ',
                        _ => OTHER,
                    }
                }
                "text" | "mathrm" | "mathbf" | "ce" | "rm" => continue,
                "quad" | "qquad" => ' ',
                "rightarrow" | "to" | "longrightarrow" | "rightleftharpoons" | "Rightarrow"
                | "leftrightarrow" => ARROW,
                _ => OTHER,
            }
        } else if rest.starts_with("->") {
            i = at + 2;
            ARROW
        } else if let Some(tag) = ["<sub>", "</sub>"].iter().find(|t| rest.starts_with(**t)) {
            i = at + tag.len();
            continue;
        } else if rest.starts_with("}{") || c == '&' {
            // Between the two halves of a fraction, and the columns of a table.
            ' '
        } else if "$_{}*".contains(c) {
            continue;
        } else {
            plain(c)
        };
        signs.push(Sign { sign, at });
    }
    signs
}

/// The signs with the chosen doubts in place.
fn with(signs: &[Sign], chosen: &[&Doubt]) -> Vec<Sign> {
    signs
        .iter()
        .map(|s| match chosen.iter().find(|d| d.at == s.at) {
            Some(d) => Sign {
                sign: plain(d.sign),
                at: s.at,
            },
            None => *s,
        })
        .collect()
}

/// Where whole equations stand in a line: "2. C3H8 + 5O2 → 3CO2 + 4H2O".
fn equations(line: &[Sign]) -> Vec<Range<usize>> {
    let mut found = vec![];
    let mut from = 0;
    while from < line.len() {
        let starts = from == 0 || !(line[from - 1].sign.is_alphanumeric());
        let end = starts
            .then(|| equation(&line[from..]))
            .flatten()
            .map(|e| from + e.length);
        match end {
            Some(end) => {
                found.push(from..end);
                from = end;
            }
            None => from += 1,
        }
    }
    found
}

/// Atoms by element, in thousandths, so that 7.5 O2 can be counted.
type Atoms = BTreeMap<String, i64>;

struct Equation {
    left: Atoms,
    right: Atoms,
    length: usize,
}

/// The equation, when all of `signs` is one.
fn read_equation(signs: &[Sign]) -> Option<Equation> {
    equation(signs).filter(|e| e.length == signs.len())
}

/// Read the equation that `signs` begins with.
fn equation(signs: &[Sign]) -> Option<Equation> {
    let mut read = Read { signs, at: 0 };
    let (left, before) = read.side()?;
    read.spaces();
    if read.next()? != ARROW {
        return None;
    }
    let (right, after) = read.side()?;
    let length = read.at;
    // "= 3CO2 = ..." or "+ 890 kJ" goes on: what stands here isn't all of it.
    read.spaces();
    let more = matches!(read.peek(), Some('+' | ARROW | '^' | '/' | '·' | OTHER));
    let elements = left
        .keys()
        .chain(right.keys())
        .collect::<std::collections::BTreeSet<_>>();
    // "V = IF" has letters of elements too.
    let chemistry = before + after > 2
        && elements.len() > 1
        && signs[..length].iter().any(|s| s.sign.is_ascii_digit());
    (chemistry && !more).then_some(Equation {
        left,
        right,
        length,
    })
}

struct Read<'a> {
    signs: &'a [Sign],
    at: usize,
}

impl Read<'_> {
    fn peek(&self) -> Option<char> {
        self.signs.get(self.at).map(|s| s.sign)
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        Some(c)
    }

    fn spaces(&mut self) {
        while self.peek() == Some(' ') {
            self.at += 1;
        }
    }

    /// "3CO2 + 4H2O", and how many of them there are.
    fn side(&mut self) -> Option<(Atoms, usize)> {
        let (mut all, mut terms) = (Atoms::new(), 0);
        loop {
            self.spaces();
            let times = self.number(true).unwrap_or(1000);
            self.spaces();
            for (element, n) in self.formula()? {
                *all.entry(element).or_default() += n.checked_mul(times)?;
            }
            self.state();
            terms += 1;
            let end = self.at;
            self.spaces();
            if self.peek() != Some('+') {
                self.at = end;
                return Some((all, terms));
            }
            self.at += 1;
        }
    }

    /// Skip "(aq)" behind a formula.
    fn state(&mut self) {
        let from = self.at;
        self.spaces();
        let rest: String = self.signs[self.at..]
            .iter()
            .take(4)
            .map(|s| s.sign)
            .collect();
        match ["(s)", "(l)", "(g)", "(aq)"]
            .iter()
            .find(|s| rest.starts_with(**s))
        {
            Some(state) => self.at += state.len(),
            None => self.at = from,
        }
    }

    /// A number, in thousandths when it can have a point.
    fn number(&mut self, point: bool) -> Option<i64> {
        let from = self.at;
        while self.peek().is_some_and(|c| {
            c.is_ascii_digit()
                || point
                    && c == '.'
                    && self.at > from
                    && self
                        .signs
                        .get(self.at + 1)
                        .is_some_and(|s| s.sign.is_ascii_digit())
        }) {
            self.at += 1;
        }
        let text: String = self.signs[from..self.at].iter().map(|s| s.sign).collect();
        if point {
            let n: f64 = text.parse().ok()?;
            (n < 1000.0).then_some((n * 1000.0).round() as i64)
        } else {
            text.parse().ok().filter(|n| *n < 1000)
        }
    }

    /// "Ca(OH)2": its atoms. The next sign doesn't belong to a word.
    fn formula(&mut self) -> Option<Atoms> {
        let atoms = self.group(0)?;
        let ends = !self
            .peek()
            .is_some_and(|c| c.is_alphanumeric() || "^/·".contains(c));
        ends.then_some(atoms)
    }

    fn group(&mut self, depth: usize) -> Option<Atoms> {
        let mut all = Atoms::new();
        loop {
            let part = match self.peek() {
                Some('(') if depth < 3 => {
                    let from = self.at;
                    self.at += 1;
                    match self.group(depth + 1).filter(|_| self.next() == Some(')')) {
                        Some(part) => part,
                        // "(aq)", "(from the air)"
                        None => {
                            self.at = from;
                            break;
                        }
                    }
                }
                Some(c) if c.is_ascii_uppercase() => {
                    self.at += 1;
                    let mut name = c.to_string();
                    if let Some(small) = self.peek().filter(char::is_ascii_lowercase) {
                        name.push(small);
                        self.at += 1;
                    }
                    if !ELEMENTS.split(' ').any(|e| e == name) {
                        return None;
                    }
                    Atoms::from([(name, 1)])
                }
                _ => break,
            };
            let times = self.number(false).unwrap_or(1);
            for (element, n) in part {
                *all.entry(element).or_default() += n.checked_mul(times)?;
            }
        }
        (!all.is_empty()).then_some(all)
    }
}

const ELEMENTS: &str = "H He Li Be B C N O F Ne Na Mg Al Si P S Cl Ar K Ca Sc Ti V Cr Mn Fe Co Ni \
    Cu Zn Ga Ge As Se Br Kr Rb Sr Y Zr Nb Mo Tc Ru Rh Pd Ag Cd In Sn Sb Te I Xe Cs Ba La Ce Pr Nd \
    Pm Sm Eu Gd Tb Dy Ho Er Tm Yb Lu Hf Ta W Re Os Ir Pt Au Hg Tl Pb Bi Po At Rn Fr Ra Ac Th Pa U \
    Np Pu Am Cm Bk Cf Es Fm Md No Lr";

#[cfg(test)]
mod tests {
    use super::*;

    /// Settle `text`, where the reader hesitated: "SO2: 5" is the first "S" of that, or a 5.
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
    fn the_other_side_settles_a_doubt() {
        // As read on a real page of chemistry: 8 and 5 were the second guesses.
        let doubts = [("H_6 +", 2, '8', 0.05), ("SO_2", 0, '5', 0.19)];
        for (read, right) in [
            (
                "2. $C_3H_6 + SO_2 = 3CO_2 + 4H_2O$",
                "2. $C_3H_8 + 5O_2 = 3CO_2 + 4H_2O$",
            ),
            (
                r"1. $1 \, C_3H_6 + SO_2 \rightarrow 3CO_2 + 4H_2O$",
                r"1. $1 \, C_3H_8 + 5O_2 \rightarrow 3CO_2 + 4H_2O$",
            ),
        ] {
            assert_eq!(settled(read, &doubts), right);
        }
        for (read, doubt, right) in [
            ("N2 + 8H2 -> 2NH3", ("8H", 0, '3', 0.1), "N2 + 3H2 -> 2NH3"),
            (
                "C₃H₆ + 5O₂ → 3CO₂ + 4H₂O",
                ("₆", 0, '₈', 0.1),
                "C₃H₈ + 5O₂ → 3CO₂ + 4H₂O",
            ),
            (
                r"$\text{Ca(OH)}_2 + 7\text{HCl (aq)} \to \text{CaCl}_2 + 2\text{H}_2\text{O}$",
                ("7", 0, '2', 0.1),
                r"$\text{Ca(OH)}_2 + 2\text{HCl (aq)} \to \text{CaCl}_2 + 2\text{H}_2\text{O}$",
            ),
            (
                "(C6H6 + 1.5 O2 → 6CO2 + 3H2O)",
                ("1.5", 0, '7', 0.1),
                "(C6H6 + 7.5 O2 → 6CO2 + 3H2O)",
            ),
        ] {
            assert_eq!(settled(read, &[doubt]), right);
        }
    }

    #[test]
    fn a_z_in_front_of_a_formula_is_a_2() {
        assert_eq!(
            settled(
                r"\mathrm{H_2SO_4} + z\,\mathrm{NaOH} \rightarrow \mathrm{Na_2SO_4} + z\,\mathrm{H_2O}",
                &[]
            ),
            r"\mathrm{H_2SO_4} + 2\,\mathrm{NaOH} \rightarrow \mathrm{Na_2SO_4} + 2\,\mathrm{H_2O}"
        );
        // What has to be found out stays a letter.
        for asked in ["x HCl + z NaOH → z NaCl + z H2O", "N2 + z H2 → 2NH3"] {
            assert_eq!(settled(asked, &[]), asked);
        }
    }

    #[test]
    fn what_the_student_wrote_stays() {
        // Without a doubt nothing changes, and neither does what comes out already.
        assert_eq!(
            settled("C3H6 + 5O2 → 3CO2 + 4H2O", &[]),
            "C3H6 + 5O2 → 3CO2 + 4H2O"
        );
        for (read, doubt) in [
            ("C3H8 + 5O2 → 3CO2 + 4H2O", ("H8", 1, '6', 0.9)),
            ("2C3H6 + 9O2 → 6CO2 + 6H2O", ("H6", 1, '8', 0.9)),
            // Not balanced yet, and no sign would change that.
            ("C3H8 + O2 → CO2 + H2O", ("H8", 1, '6', 0.9)),
            // It would come out, but by accident.
            ("Fe + Fe2O3 → Fe2O3", ("→ Fe2", "→ Fe".len(), '3', 0.9)),
            // Not chemistry, or not all of it.
            ("F = K", ("K", 0, 'F', 0.9)),
            ("5O2 + 1 = 6O2", ("6", 0, '5', 0.9)),
            ("H2 + O2 = H2O2 + 188 kJ", ("H2O", 1, '4', 0.9)),
            ("C3H6 + 5O2 → 3CO2 + 4H2O + energy", ("H6", 1, '8', 0.9)),
        ] {
            assert_eq!(settled(read, &[doubt]), read);
        }
        // The student's own mistake, with a 5 that looked like an S.
        assert_eq!(
            settled("C3H6 + SO2 → 3CO2 + 4H2O", &[("SO2", 0, '5', 0.1)]),
            "C3H6 + 5O2 → 3CO2 + 4H2O"
        );
        let real = "S + O2 → SO2";
        assert_eq!(settled(real, &[("SO2", 0, '5', 0.9)]), real);
        // Two ways that are about as likely: 1N2, or 6H2 and 4NH3.
        let read = "2N2 + 3H2 → 2NH3";
        let ways = [
            ("2N2", 0, '1', 0.1),
            ("3H2", 0, '6', 0.5),
            ("2NH3", 0, '4', 0.5),
        ];
        assert_eq!(settled(read, &ways), read);
        let clear = [ways[0], ways[1], ("2NH3", 0, '4', 0.03)];
        assert_eq!(settled(read, &clear), "1N2 + 3H2 → 2NH3");
    }

    #[test]
    fn finds_what_the_reader_hesitated_over() {
        let found = |piece: &str, others: &[(&str, f32)]| -> Vec<(usize, char)> {
            let others = others.iter().map(|(o, c)| (o.as_bytes().to_vec(), *c));
            let found = doubts(piece.as_bytes(), 10, others);
            found.into_iter().map(|d| (d.at, d.sign)).collect()
        };
        assert_eq!(
            found("6", &[("8", 0.1), ("4", 0.1)]),
            [(10, '8'), (10, '4')]
        );
        assert_eq!(
            found(" SO", &[(" ", 0.2), (" CO", 0.1)]),
            [(11, '5'), (11, 'C')]
        );
        assert_eq!(found("₆", &[("₈", 0.1), ("8", 0.1)]), [(10, '₈')]);
        assert_eq!(found("6", &[("}", 0.1), ("12", 0.1), (" \\", 0.1)]), []);
    }
}
