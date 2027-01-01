//! Finds what the word index can't: chemical formulas, however they are written, words inside
//! text without spaces between them (Chinese, Japanese, Thai) or with endings stuck to them
//! (Korean) or beginnings (Arabic, Hebrew), and notebooks by their name.

mod aloud;
mod amounts;
pub mod asking;
mod centuries;
mod chemicals;
mod circles;
mod counted;
mod dates;
mod decades;
mod equations;
mod eras;
mod functions;
mod glued;
mod greek_pairs;
mod inverses;
mod isotopes;
mod joined;
mod labels;
mod magnitudes;
mod marks;
mod money;
mod number_words;
mod oxidation;
mod places;
mod plus_signs;
mod primes;
mod relations;
mod sections;
pub mod short_names;
mod signed;
mod spoken;
mod topped;
mod whole;

use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::db::{self, COMMON, Db, SearchHit};
use crate::office::IN_PICTURES;
use crate::typed::without_properties;

pub use whole::{whole, whole_snippet};

/// AI apps sometimes send whole paragraphs. The first things in them say enough.
const MOST: usize = 32;
/// How many notebooks one search finds by their name.
const NAMED: usize = 3;
/// How much more a match counts on a page the student wrote, as for words.
const OWN: f64 = 1.5;

/// Something to look for in the text of every page.
#[derive(Debug, PartialEq)]
enum Piece {
    /// "h2so4", without what LaTeX puts around it. "^14c" is an isotope.
    Formula(String),
    /// "sin" of "arcsin", which the page writes as "sin⁻¹".
    Inverse(String),
    /// "12.3" of "section 12.3", which the page writes as "§12.3".
    Section(String),
    /// "ka" or "vmax", which the page writes as K_a or $V_{max}$.
    Below(String),
    /// "x̄", which the page can write as `\bar{x}`.
    Topped(topped::Topped),
    /// "united states" of someone who typed "U.S.".
    Named(&'static str),
    /// "1800s", which the page writes as "19th century".
    Century(centuries::Century),
    /// "nlogn", which the page writes as "n log n".
    Function(functions::Function),
    /// "q3", which the page writes as "Question 3".
    Isotope(isotopes::Isotope),
    Label(labels::Label),
    /// "iron(II)", which the page writes as "Fe²⁺".
    Ion(oxidation::Ion),
    /// "5 amps", which the page writes as "5 A".
    Amount(amounts::Amount),
    /// "data base", which the page writes as "database".
    Joined(joined::Joined),
    /// "2nd law", which the page writes as "second law", or "photosystem 2" as "Photosystem II".
    Counted(counted::Counted),
    /// "f'(x)", which the page writes as "f′(x)".
    Primed(primes::Primed),
    /// Letters of a language without spaces, as they are on the page.
    Letters(String),
    /// "14 July 1789", which the page writes as "14/07/1789".
    Date(dates::Date),
    /// "dna", which stands in "DNAは" without a space.
    Beside(String),
    /// An Arabic or Hebrew word, whatever is stuck to the front of it.
    Glued(String),
    /// "500 BC", which the page writes as "500 BCE".
    Year(eras::Year),
    /// "c++", which is only a C to the word index.
    PlusSigns(String),
    /// "delta G", which the page writes as "ΔG".
    GreekPair(greek_pairs::Pair),
    /// A Greek letter, its capital, or its English name. `museum` is not μ.
    Greek(&'static str),
    /// "5 choose 2", which the page writes as "⁵C₂".
    Mark(marks::Mark),
    Said(aloud::Said),
    /// "momentum", which the page writes as "p = mv". The number is its place in the list.
    Equation(usize),
    /// ∞, √ or ∫: the sign, its LaTeX command, or what people call it in a search. The number is its
    /// place in `SIGNS`.
    Sign(usize),
    /// "100 dollars", which the page writes as "$100".
    Sum(money::Sum),
    /// Ω, % or °C, which someone asked for by name. The number is its place in `UNITS`.
    Unit(usize),
    /// "negative 5", which the page writes as "−5".
    Signed(signed::Signed),
    /// "1950s", which the page writes as "the 50s" or "the fifties".
    Decade(decades::Decade),
    /// "h2o" for someone who typed "h20", or the other way around, and the place of what they typed
    /// among the pieces of the search.
    Swapped(String, usize),
    /// "usa", which the page writes as U.S.A. or USA.
    Initials(String),
    /// "pi r^2", which the page writes as πr², or "sqrt 2" as √2.
    Term(circles::Term),
    /// "3x3", written 3×3, 3 x 3 or `3 \times 3`.
    Size(String, String),
    /// ½, 1/2 or `\frac{1}{2}`, by the sign.
    Fraction(char),
    /// "p < .05", which the page writes as "p < 0.05".
    Relation(relations::Relation),
    /// "dy/dx", which the page writes as `\frac{dy}{dx}`, or "2/5" as ⅖.
    Over(String, String),
    /// "5 million", which the page writes as "5,000,000", or "3e8" as 3 × 10⁸.
    Magnitude(magnitudes::Magnitude),
    /// "10000", which the page writes as "10,000" or "10 000", unlike the search. The word index
    /// finds the way it was typed.
    Number {
        digits: String,
        typed: Grouping,
    },
}

/// What a big number has between every three digits.
#[derive(Debug, PartialEq, Clone, Copy)]
enum Grouping {
    None,
    Commas,
    Spaces,
}

impl Grouping {
    fn of(number: &str) -> Self {
        match number.chars().find(|c| !c.is_ascii_digit()) {
            None => Self::None,
            Some(',') => Self::Commas,
            Some(_) => Self::Spaces,
        }
    }
}

/// The spaces people and programs write between them: also those that never end a line.
const NARROW: [char; 4] = [' ', '\u{a0}', '\u{2009}', '\u{202f}'];

/// The fractions that have a sign of their own.
const FRACTIONS: [(char, char, char); 7] = [
    ('½', '1', '2'),
    ('⅓', '1', '3'),
    ('⅔', '2', '3'),
    ('¼', '1', '4'),
    ('¾', '3', '4'),
    ('⅕', '1', '5'),
    ('⅛', '1', '8'),
];

/// The English name, then the letter and its capital, and other signs for the same: "µ" on a
/// keyboard isn't the Greek "μ". Omicron and upsilon look like o and u, so nobody writes them.
const GREEK: &[(&str, &[char])] = &[
    ("alpha", &['α', 'Α']),
    ("beta", &['β', 'Β', 'ϐ']),
    ("gamma", &['γ', 'Γ']),
    ("delta", &['δ', 'Δ', '∆']),
    ("epsilon", &['ε', 'Ε', 'ϵ']),
    ("zeta", &['ζ', 'Ζ']),
    ("eta", &['η', 'Η']),
    ("theta", &['θ', 'Θ', 'ϑ']),
    ("iota", &['ι', 'Ι']),
    ("kappa", &['κ', 'Κ', 'ϰ']),
    ("lambda", &['λ', 'Λ']),
    ("mu", &['μ', 'Μ', 'µ']),
    ("nu", &['ν', 'Ν']),
    ("xi", &['ξ', 'Ξ']),
    ("pi", &['π', 'Π', 'ϖ']),
    ("rho", &['ρ', 'Ρ', 'ϱ']),
    ("sigma", &['σ', 'Σ', 'ς']),
    ("tau", &['τ', 'Τ']),
    ("phi", &['φ', 'Φ', 'ϕ']),
    ("chi", &['χ', 'Χ']),
    ("psi", &['ψ', 'Ψ']),
    ("omega", &['ω', 'Ω', '\u{2126}']),
];

/// The signs of maths, their LaTeX commands, and the words that ask for them. The page has to have
/// the sign or the command: the word index finds the words.
const SIGNS: &[(&[char], &[&str], &[&str])] = &[
    (&['∞'], &["infty"], &["infinity"]),
    (&['√'], &["sqrt"], &["sqrt", "square root"]),
    (&['∫'], &["int"], &["integral", "integrals"]),
    (&['∑'], &["sum"], &["sum"]),
    (&['∑', 'Σ'], &["sum"], &["summation", "sigma notation"]),
    (&['∏'], &["prod"], &[]),
    (&['∂'], &["partial"], &["partial derivative"]),
    (&['∇'], &["nabla"], &["nabla", "gradient"]),
    (&[], &["lim"], &["limit", "limits"]),
    (&['±'], &["pm"], &["plus or minus", "plus minus"]),
    (&['≠'], &["neq", "ne"], &["not equal"]),
    (
        &['≤', '⩽'],
        &["leq", "le", "leqslant"],
        &["less than or equal"],
    ),
    (
        &['≥', '⩾'],
        &["geq", "ge", "geqslant"],
        &["greater than or equal"],
    ),
    (&['≈'], &["approx"], &["approximately equal"]),
    (&['∈'], &["in"], &["element of"]),
    (&['∉'], &["notin"], &["not an element of"]),
    (&['ℝ'], &["mathbb{R}"], &["real number"]),
    (&['ℤ'], &["mathbb{Z}"], &["integer"]),
    (&['ℕ'], &["mathbb{N}"], &["natural number"]),
    (&['ℚ'], &["mathbb{Q}"], &["rational number"]),
    (&['ℂ'], &["mathbb{C}"], &["complex number"]),
    (&['∬'], &["iint"], &["double integral"]),
    (&['∭'], &["iiint"], &["triple integral"]),
    (
        &['∮'],
        &["oint"],
        &["contour integral", "closed integral", "line integral"],
    ),
    (&['∛'], &["sqrt[3]"], &["cube root"]),
    (&['∥', '‖'], &["parallel"], &["parallel"]),
    (&['⊂'], &["subset"], &["subset"]),
    (&['⊆'], &["subseteq"], &["subset"]),
    (
        &['∪'],
        &["cup"],
        &["union of sets", "set union", "? union ?"],
    ),
    (&['∩'], &["cap"], &["intersection", "? intersect ?"]),
    (&['∅'], &["emptyset", "varnothing"], &["empty set"]),
    (
        &['∀'],
        &["forall"],
        &["universal quantifier", "for all ?", "for every ?"],
    ),
    (
        &['∃'],
        &["exists"],
        &["there exists", "existential quantifier"],
    ),
    (&['⊥'], &["perp"], &["perpendicular", "orthogonal"]),
    (
        &['⇌'],
        &["rightleftharpoons"],
        &["equilibrium arrow", "reversible reaction"],
    ),
    (
        &['⇒'],
        &["implies", "Rightarrow"],
        &["implies", "implication"],
    ),
    (
        &['⇔'],
        &["iff", "Leftrightarrow"],
        &["if and only if", "iff"],
    ),
    (&['¬'], &["neg", "lnot"], &["negation"]),
    (&['∝'], &["propto"], &["proportional"]),
    (&['≡'], &["equiv"], &["congruent"]),
];

/// Units and signs that people ask for by name, as the page has them. Unlike a sign, they don't
/// ask for their names: "Ω" is omega too.
const UNITS: &[(&[&str], &[&str])] = &[
    (&["Ω", "\u{2126}", "\\Omega"], &["ohm", "ohms"]),
    (&["%"], &["percent", "per cent"]),
    (
        &[
            "°C",
            "° C",
            "℃",
            "^\\circ C",
            "^{\\circ}C",
            "^\\circ\\text{C}",
        ],
        &["celsius"],
    ),
    (&["Å", "\u{212b}"], &["angstrom", "angstroms"]),
    (
        &["µm", "μm", "\\mu m"],
        &["micrometer", "micrometers", "micrometre", "micrometres"],
    ),
    (&["≈", "\\approx"], &["approximately"]),
    (&["∴", "\\therefore"], &["therefore"]),
    (&["!"], &["factorial", "factorials"]),
];

/// Where a unit stands. "Ångström" is a name, and "50 µmol" are no micrometers.
fn unit_at(text: &str, unit: usize) -> Option<(usize, usize)> {
    let is_letter = |c: char| c.is_alphabetic();
    UNITS.get(unit)?.0.iter().find_map(|sign| {
        let mut places = text
            .match_indices(sign)
            .map(|(at, _)| (at, at + sign.len()));
        places.find(|(at, end)| match *sign {
            "!" => is_factorial(&text[..*at], &text[*end..]),
            _ => !(sign.ends_with(is_letter) && text[*end..].starts_with(is_letter)),
        })
    })
}

/// "n!", "5!" and "(n-1)!". "Exam on May 5!", "Study (a lot)!" and "x != 3" are none.
fn is_factorial(before: &str, after: &str) -> bool {
    if after.starts_with(['=', '!', '[', '(']) {
        return false;
    }
    let inside = before
        .strip_suffix(')')
        .and_then(|inside| Some(inside.rsplit_once('(')?.1));
    if let Some(inside) = inside {
        let mut words = inside.split(|c: char| !c.is_alphanumeric());
        let is_short = |w: &str| w.chars().count() < 2 || w.bytes().all(|b| b.is_ascii_digit());
        return !inside.is_empty() && words.all(is_short);
    }
    let number = before.trim_end_matches(|c: char| c.is_ascii_digit());
    let rest = match number.len() == before.len() {
        true => before.strip_suffix(|c: char| c.is_ascii_alphabetic()),
        false => Some(number),
    };
    // Behind a word, a number is one only when the sum goes on.
    let goes_on = after
        .trim_start()
        .starts_with(['=', '/', '*', '·', '×', '+', '-', '}', ')']);
    rest.is_some_and(|rest| {
        let words = rest.trim_end();
        !rest.ends_with(|c: char| c.is_alphanumeric() || "'’".contains(c))
            && (goes_on
                || words.is_empty()
                || !words.ends_with(char::is_alphabetic)
                || before.ends_with(|c: char| "nkmrNKMR".contains(c)))
    })
}

/// A formula with one "o" as a zero, or one zero as an "o": the keys and the signs look the same.
fn swapped(formula: &str) -> impl Iterator<Item = String> {
    let places = formula.match_indices(['o', '0']);
    places.filter_map(|(at, c)| {
        let other = if c == "o" { "0" } else { "o" };
        let new = format!("{}{other}{}", &formula[..at], &formula[at + 1..]);
        let is_formula = new.starts_with(|c: char| c.is_ascii_alphabetic())
            && new.contains(|c: char| c.is_ascii_digit());
        is_formula.then_some(new)
    })
}

/// Where a sign or one of its commands stands.
fn sign_at(text: &str, sign: usize) -> Option<(usize, usize)> {
    let (signs, commands, _) = SIGNS.get(sign)?;
    if let Some((at, c)) = text.char_indices().find(|(_, c)| signs.contains(c)) {
        return Some((at, at + c.len_utf8()));
    }
    text.match_indices('\\').find_map(|(at, _)| {
        let name = &text[at + 1..];
        let end = name.find(|c: char| !c.is_ascii_alphabetic());
        let name = &name[..end.unwrap_or(name.len())];
        let whole = commands.iter().find(|command| {
            // "mathbb{R}" is a sign, and "mathbb" alone isn't.
            command.contains(|c: char| !c.is_ascii_alphabetic())
                && text[at + 1..].starts_with(**command)
        });
        let is_one = whole.or_else(|| commands.iter().find(|command| **command == name))?;
        Some((at, at + 1 + is_one.len()))
    })
}

/// One side of a fraction without what LaTeX puts around it: `{\Delta y}` and "Δy" are "deltay".
fn bare_side(side: &str) -> String {
    let mut out = String::new();
    for c in side.chars() {
        match GREEK.iter().find(|(_, signs)| signs.contains(&c)) {
            Some((name, _)) => out += name,
            None if c == '∂' => out += "partial",
            // "d²y" as "d2y"
            None if is_raised(c) => out.extend(c.nfkd()),
            None if c.is_alphanumeric() => out.extend(c.to_lowercase()),
            None if "{}\\_ $,^".contains(c) => {}
            // "x^2" and "x+1" keep what makes them different.
            None => out.push(c),
        }
    }
    out
}

/// Where one thing stands over another: `\frac{a}{b}`, or a sign such as ⅖.
fn over_at(text: &str, above: &str, below: &str) -> Option<(usize, usize)> {
    let latex = text.match_indices("frac{").find_map(|(at, start)| {
        let (first, end) = in_braces(text, at + start.len() - 1)?;
        let (second, end) = in_braces(text, end)?;
        let same = bare_side(first) == above && bare_side(second) == below;
        let from = text[..at].rfind('\\')?;
        same.then_some((from, end))
    });
    let sign = latex.or_else(|| {
        let signs = text.char_indices().filter(|(_, c)| matches!(c, '⅐'..='⅞'));
        let mut same = signs.filter(|(_, c)| {
            let typed: String = c.nfkd().collect();
            typed.split_once('\u{2044}') == Some((above, below))
        });
        same.next().map(|(at, c)| (at, at + c.len_utf8()))
    });
    sign.or_else(|| {
        // "π/2" and "d²y/dx²" on one line. Without these signs, the word index finds it.
        let is_side = |c: char| c.is_alphanumeric() || "∂^".contains(c);
        text.match_indices('/').find_map(|(at, _)| {
            let (before, after) = (&text[..at], &text[at + 1..]);
            let from = before.trim_end_matches(is_side).len();
            let end = text.len() - after.trim_start_matches(is_side).len();
            let same =
                bare_side(&before[from..]) == above && bare_side(&text[at + 1..end]) == below;
            (same && !(before[..from].ends_with('/') || text[end..].starts_with('/')))
                .then_some((from, end))
        })
    })
}

/// What is between the brackets that open here, and where it goes on behind them.
fn in_braces(text: &str, at: usize) -> Option<(&str, usize)> {
    let inside = text.get(at..)?.strip_prefix('{')?;
    let mut open = 1;
    for (i, c) in inside.char_indices() {
        open += i32::from(c == '{') - i32::from(c == '}');
        if open == 0 {
            return Some((&inside[..i], at + 1 + i + 1));
        }
    }
    None
}

/// "1/2 mv^2" as "    mv^2".
fn without_fractions(query: &str) -> String {
    let is_digit = |c: char| c.is_ascii_digit();
    let mut out = query.to_string();
    for (at, _) in query.match_indices('/') {
        let from = query[..at].trim_end_matches(is_digit).len();
        let to = query.len() - query[at + 1..].trim_start_matches(is_digit).len();
        let is_apart = !query[..from].ends_with(['.', ',']) && !query[to..].starts_with(['.', ',']);
        if from < at && to > at + 1 && is_apart {
            out.replace_range(from..to, &" ".repeat(to - from));
        }
    }
    out
}

/// "USA" and "PhD" are short for something, "us" and "Us" aren't.
fn has_capitals(word: &str) -> bool {
    word.bytes().filter(u8::is_ascii_uppercase).count() >= 2
}

/// Where the first letters of words stand, with points or in capitals: U.S.A., Ph.D., USA.
fn initials_at(text: &str, letters: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    text.split(|c: char| !(c.is_alphanumeric() || c == '.'))
        .map(|word| {
            // The pieces of a text lie in it one behind the other.
            let at = from + text[from..].find(word).unwrap_or(0);
            from = at + word.len();
            (at, word)
        })
        .find(|(_, word)| {
            let same = word
                .bytes()
                .filter(|b| *b != b'.')
                .map(|b| b.to_ascii_lowercase())
                .eq(letters.bytes());
            same && (has_capitals(word) || word.trim_end_matches('.').contains('.'))
        })
        .map(|(at, word)| (at, at + word.len()))
}

/// The sizes in a text, "3x4" or "m × n", with where each one stands. "2x" is no size, and neither
/// is "2 x 3" in the middle of longer numbers or words.
fn sizes(text: &str) -> impl Iterator<Item = ((usize, usize), &str, &str)> {
    let signs = text.char_indices().filter_map(|(at, c)| match c {
        '×' | 'x' | 'X' => Some((at, at + c.len_utf8())),
        '\\' if text[at..].starts_with("\\times") => Some((at, at + "\\times".len())),
        _ => None,
    });
    let is_side = |side: &str| {
        let is_number = side.bytes().all(|b| b.is_ascii_digit());
        !side.is_empty() && side.len() <= 5 && is_number
            || matches!(side, "m" | "n" | "p" | "k" | "M" | "N")
    };
    let is_letter = |c: char| c.is_alphanumeric();
    signs.filter_map(move |(from, to)| {
        let before = text[..from].trim_end_matches(' ');
        let after = text[to..].trim_start_matches(' ');
        // "3x 3" is three times x.
        if (before.len() == from) != (after.len() == text.len() - to) {
            return None;
        }
        let a = &before[before.trim_end_matches(is_letter).len()..];
        let b = &after[..after.len() - after.trim_start_matches(is_letter).len()];
        let place = (before.len() - a.len(), text.len() - after.len() + b.len());
        let goes_on = |c: char| ".,".contains(c);
        let alone = !before[..place.0].ends_with(goes_on);
        (is_side(a) && is_side(b) && alone).then_some((place, a, b))
    })
}

impl Piece {
    fn all_in(query: &str) -> Vec<Piece> {
        let mut out = vec![];
        let mut add = |piece| {
            if out.len() < MOST && !out.contains(&piece) {
                out.push(piece);
            }
        };
        for word in squeezed(query).split(|c: char| !c.is_ascii_alphanumeric()) {
            let has = |test: fn(&char) -> bool| word.chars().any(|c| test(&c));
            if word.starts_with(|c: char| c.is_ascii_alphabetic())
                && has(char::is_ascii_digit)
                && word.len() <= 24
            {
                add(Piece::Formula(word.into()));
            }
        }
        // In "E=mc2" people leave out the "^". Elsewhere "o2" is oxygen.
        if query.contains('=') {
            let typed = squeezed(query);
            for word in typed.split(|c: char| !(c.is_ascii_alphanumeric() || c == '^')) {
                let letters = word.trim_end_matches(|c: char| c.is_ascii_digit());
                let power = &word[letters.len()..];
                let is_word = letters.bytes().all(|b| b.is_ascii_lowercase());
                if power.len() == 1 && !letters.is_empty() && is_word {
                    add(Piece::Formula(format!("{letters}^{power}")));
                }
            }
        }
        for word in query.split(|c: char| !(c.is_alphanumeric() || "_{}".contains(c))) {
            let short = squeezed(word);
            let is_word = short.bytes().all(|b| b.is_ascii_alphabetic());
            // "an" is a word, "a_n" isn't.
            let is_common = !word.contains('_') && COMMON.contains(&short.as_str());
            if is_word && (2..=6).contains(&short.len()) && !is_common {
                add(Piece::Below(short));
            }
        }
        for found in centuries::asked(query) {
            add(Piece::Century(found));
        }
        for (_, other) in short_names::others(query) {
            // "H2O" is looked for as a formula.
            if other.contains(' ') || !other.contains(|c: char| c.is_ascii_digit()) {
                add(Piece::Named(other));
            }
        }
        for function in functions::asked(query) {
            add(Piece::Function(function));
        }
        for label in labels::asked(query) {
            add(Piece::Label(label));
        }
        for found in eras::asked(query) {
            add(Piece::Year(found));
        }
        for amount in amounts::asked(&number_words::with_digits(query)) {
            add(Piece::Amount(amount));
        }
        // "10^23" and "s^-1". The word index only sees a 10 and a 23 somewhere on the page.
        for word in squeezed(query).split(|c: char| !(c.is_alphanumeric() || "^+-".contains(c))) {
            let sides = word.split_once('^');
            if sides.is_some_and(|(a, b)| !a.is_empty() && b.contains(char::is_alphanumeric)) {
                add(Piece::Formula(word.into()));
            }
            // "a^2+b^2" can have spaces on the page. "10^-3" and "Ca^2+" are one thing.
            let parts: Vec<&str> = word.split(['+', '-']).collect();
            let powers = parts.iter().filter(|part| {
                part.split_once('^')
                    .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
            });
            if powers.clone().count() > 1 {
                powers.for_each(|part| add(Piece::Formula(part.to_string())));
            }
        }
        let short = squeezed(query);
        let words = short.split(|c: char| !(c.is_alphanumeric() || "^-".contains(c)));
        let written: Vec<String> = words.filter_map(isotope_of).collect();
        let named = isotopes::asked(query, &written);
        // One with a name is looked for both ways.
        let has_name = |i: &String| named.iter().any(|one| one.formula() == *i);
        for isotope in written.into_iter().filter(|i| !has_name(i)) {
            add(Piece::Formula(isotope));
        }
        named.into_iter().for_each(|i| add(Piece::Isotope(i)));
        raised(query).for_each(|power| add(Piece::Formula(power)));
        // "2.5" is one number. The 2 of "1/2 mv^2" are no millivolts.
        let short = without_fractions(&short);
        let tokens: Vec<&str> = short
            .split(|c: char| !(c.is_alphanumeric() || c == '.' || c == ','))
            .map(|w| w.trim_matches(['.', ',']))
            .filter(|w| !w.is_empty())
            .collect();
        for (i, token) in tokens.iter().enumerate() {
            if let Some(amount) = amount_of(token) {
                add(Piece::Formula(amount));
            }
            // "37C": no keyboard has the "°" where people look for it. "14C" is an isotope.
            if let Some(number) = token.strip_suffix(['c', 'f'])
                && !number.is_empty()
                && number.chars().all(is_digit_or_point)
                && isotope_of(token).is_none()
            {
                add(Piece::Formula(format!(
                    "{number}°{}",
                    &token[number.len()..]
                )));
            }
            if token.chars().all(is_digit_or_point)
                && let Some(unit) = tokens.get(i + 1).copied().filter(|u| is_unit(u))
            {
                add(Piece::Formula(format!("{token}{unit}")));
            }
            // "10k ohm" and "10 k ohm"
            let thousand = match token.strip_suffix('k') {
                Some("") => i.checked_sub(1).map(|before| tokens[before]),
                number => number,
            };
            if let Some(number) = thousand
                && number.chars().all(is_digit_or_point)
                && tokens.get(i + 1).is_some_and(|unit| is_ohm(unit))
            {
                add(Piece::Formula(format!("{number}kω")));
            }
        }
        for found in counted::asked(query) {
            add(Piece::Counted(found));
        }
        for found in dates::asked(query) {
            add(Piece::Date(found));
        }
        for run in query.split(|c| !without_spaces(c)) {
            // Nobody writes the question the way the page does, so every two letters count too.
            let letters: Vec<char> = run.chars().collect();
            if !letters.is_empty() {
                add(Piece::Letters(run.into()));
            }
            for two in letters.windows(2) {
                add(Piece::Letters(two.iter().collect()));
            }
        }
        for found in relations::asked(query) {
            add(Piece::Relation(found));
        }
        for word in other_keyboard(query) {
            add(Piece::Letters(word));
        }
        // Obsidian's tags: "#exam" isn't every page about an exam.
        for word in query.split(char::is_whitespace) {
            let tag = word.strip_prefix('#').unwrap_or_default();
            if tag.starts_with(char::is_alphabetic) {
                add(Piece::Letters(word.into()));
            }
        }
        // The word index knows no vowel signs: to it, "पौधे" and "पौधों" are the same.
        for found in sections::asked(query) {
            add(Piece::Section(found));
        }
        for found in inverses::asked(query) {
            add(Piece::Inverse(found));
        }
        for word in db::words(query).filter(|w| w.contains(is_vowel_sign)) {
            add(Piece::Letters(word.into()));
        }
        let topped = topped::asked(query).into_iter();
        topped.for_each(|letter| add(Piece::Topped(letter)));
        for found in decades::asked(query) {
            add(Piece::Decade(found));
        }
        glued::words(query).for_each(|word| add(Piece::Glued(word)));
        for word in query.split(|c: char| !c.is_ascii_alphabetic()) {
            if let Some((name, _)) = GREEK.iter().find(|(n, _)| word.eq_ignore_ascii_case(n)) {
                add(Piece::Greek(name));
            }
        }
        for found in signed::asked(query) {
            add(Piece::Signed(found));
        }
        for (_, c) in signs(query) {
            if let Some((name, _)) = GREEK.iter().find(|(_, signs)| signs.contains(&c)) {
                add(Piece::Greek(name));
            }
        }
        for found in oxidation::asked(query) {
            add(Piece::Ion(found));
        }
        for found in plus_signs::asked(query) {
            add(Piece::PlusSigns(found));
        }
        for sign in (0..SIGNS.len()).filter(|i| sign_at(query, *i).is_some()) {
            add(Piece::Sign(sign));
        }
        for word in query.split(|c: char| !(c.is_alphanumeric() || c == '.')) {
            let letters: String = word.chars().filter(|c| *c != '.').collect();
            let dotted = word.trim_end_matches('.').contains('.')
                && word.split('.').all(|part| part.len() <= 2);
            if (2..=6).contains(&letters.len())
                && letters.bytes().all(|b| b.is_ascii_alphabetic())
                && (dotted || has_capitals(&letters))
            {
                add(Piece::Initials(letters.to_ascii_lowercase()));
            }
        }
        for found in joined::asked(query) {
            add(Piece::Joined(found));
        }
        for found in circles::asked(query) {
            add(Piece::Term(found));
        }
        for found in primes::asked(query) {
            add(Piece::Primed(found));
        }
        for sign in plus_signs::between(query) {
            add(Piece::Letters(sign.into()));
        }
        for (_, a, b) in sizes(query) {
            add(Piece::Size(a.to_lowercase(), b.to_lowercase()));
        }
        for word in query.split(char::is_whitespace) {
            // Of "f(x)/g(x)" nobody knows where the brackets end.
            let word = word.trim_matches(|c: char| ".,;:?!$\"".contains(c));
            if let Some((above, below)) = word.split_once('/')
                && !(below.contains('/') || word.contains(['(', ')', '\\']))
            {
                let (above, below) = (bare_side(above), bare_side(below));
                let is_side = |s: &str| (1..=12).contains(&s.len());
                if is_side(&above) && is_side(&below) {
                    add(Piece::Over(above, below));
                }
            }
        }
        for found in greek_pairs::asked(query) {
            add(Piece::GreekPair(found));
        }
        for (sign, ..) in FRACTIONS {
            if fraction_at(query, sign).is_some() {
                add(Piece::Fraction(sign));
            }
        }
        for found in aloud::asked(query) {
            add(Piece::Said(found));
        }
        for (_, typed) in numbers(query) {
            let digits: String = typed.chars().filter(char::is_ascii_digit).collect();
            if digits.len() > 3 {
                let typed = Grouping::of(typed);
                add(Piece::Number { digits, typed });
            }
        }
        for found in money::asked(query) {
            add(Piece::Sum(found));
        }
        for found in magnitudes::asked(query) {
            add(Piece::Magnitude(found));
        }
        for word in query
            .nfkc()
            .collect::<String>()
            .split(|c: char| !c.is_ascii_alphanumeric())
        {
            let word = word.to_ascii_lowercase();
            if word.len() >= 2 && !COMMON.contains(&word.as_str()) {
                add(Piece::Beside(word));
            }
        }
        // Last, so that they take no other piece's place.
        let others: Vec<Piece> = (out.iter().enumerate())
            .filter_map(|(i, piece)| match piece {
                Piece::Formula(f) if f.bytes().all(|b| b.is_ascii_alphanumeric()) => Some((i, f)),
                _ => None,
            })
            .flat_map(|(i, f)| swapped(f).map(move |f| Piece::Swapped(f, i)))
            .collect();
        out.extend(others.into_iter().take(MOST));
        out
    }

    /// The signs a search asks for in words.
    fn named(query: &str) -> Vec<Piece> {
        let words: Vec<String> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect();
        // "A union B" and "for all x" are about any two sets and any number.
        let any = |w: &String| {
            let is_letter = w.len() == 1 && w.bytes().all(|b| b.is_ascii_alphabetic());
            if is_letter { "?".into() } else { w.clone() }
        };
        let any: Vec<String> = words.iter().map(any).collect();
        let words = format!(" {} ", words.join(" "));
        let any = format!(" {} ", any.join(" "));
        let is_named = |names: &[&str]| {
            names.iter().any(|n| {
                let words = if n.contains('?') { &any } else { &words };
                marks::has(words, n)
            })
        };
        let named = (0..SIGNS.len()).filter(|i| is_named(SIGNS[*i].2));
        let units = (0..UNITS.len()).filter(|i| is_named(UNITS[*i].1));
        named
            .map(Piece::Sign)
            .chain(units.map(Piece::Unit))
            .chain(marks::asked(&words).into_iter().map(Piece::Mark))
            .chain(equations::asked(&words).map(Piece::Equation))
            .chain(marks::quantities(&words).flat_map(Piece::all_in))
            .chain(
                chemicals::asked(query)
                    .into_iter()
                    .map(|f| Piece::Formula(f.into())),
            )
            .collect()
    }

    fn is_in(&self, text: &str, squeezed: &str) -> bool {
        match self {
            Piece::Formula(f) => find_formula_or_ion(squeezed, f).is_some(),
            Piece::Swapped(f, _) => find_formula(squeezed, f).is_some(),
            Piece::Signed(asked) => signed::find(text, asked).is_some(),
            Piece::Unit(unit) => unit_at(text, *unit).is_some(),
            Piece::Date(asked) => dates::find(text, asked).is_some(),
            Piece::Named(name) => short_names::find(text, name).is_some(),
            Piece::Below(word) => squeezed.contains(word) && below_at(text, word).is_some(),
            Piece::Counted(asked) => counted::find(text, asked).is_some(),
            Piece::Century(asked) => centuries::find(text, asked).is_some(),
            Piece::Letters(l) => text.contains(l),
            Piece::Sum(asked) => money::find(text, asked).is_some(),
            Piece::Beside(word) => beside_at(text, word).is_some(),
            Piece::Year(asked) => eras::find(text, asked).is_some(),
            Piece::Decade(asked) => decades::find(text, asked).is_some(),
            Piece::Glued(word) => glued::find(text, word).is_some(),
            Piece::Relation(asked) => relations::find(text, asked).is_some(),
            Piece::PlusSigns(asked) => plus_signs::find(text, asked).is_some(),
            Piece::Greek(name) => greek_at(text, name).is_some(),
            Piece::Inverse(asked) => inverses::find(text, asked).is_some(),
            Piece::Section(asked) => sections::find(text, asked).is_some(),
            Piece::Topped(letter) => topped::find(text, *letter).is_some(),
            Piece::Sign(sign) => sign_at(text, *sign).is_some(),
            Piece::Ion(asked) => oxidation::find(text, asked).is_some(),
            Piece::Function(f) => functions::find(text, *f).is_some(),
            Piece::Isotope(one) => {
                isotopes::find(text, one).is_some()
                    || find_isotope(squeezed, &one.formula()[1..]).is_some()
            }
            Piece::Label(label) => labels::find(text, label).is_some(),
            Piece::Joined(asked) => joined::find(text, asked).is_some(),
            Piece::Amount(amount) => amounts::find(text, amount).is_some(),
            Piece::Size(..) | Piece::Initials(_) => self.place(text).is_some(),
            Piece::Primed(asked) => primes::find(text, asked).is_some(),
            Piece::Magnitude(asked) => magnitudes::find(text, asked).is_some(),
            Piece::Over(above, below) => over_at(text, above, below).is_some(),
            Piece::GreekPair(asked) => greek_pairs::find(text, asked).is_some(),
            Piece::Term(asked) => circles::find(text, asked).is_some(),
            Piece::Fraction(sign) => fraction_at(text, *sign).is_some(),
            Piece::Mark(mark) => marks::find(text, *mark).is_some(),
            Piece::Said(asked) => aloud::find(text, asked).is_some(),
            Piece::Equation(one) => equations::find(text, *one).is_some(),
            Piece::Number { digits, typed } => number_at(text, digits, *typed).is_some(),
        }
    }

    /// Where it stands in the text of the page.
    fn place(&self, text: &str) -> Option<(usize, usize)> {
        match self {
            Piece::Beside(word) => beside_at(text, word),
            Piece::Date(asked) => dates::find(text, asked),
            Piece::Counted(asked) => counted::find(text, asked),
            Piece::Letters(l) => text.find(l).map(|at| (at, at + l.len())),
            Piece::Century(asked) => centuries::find(text, asked),
            Piece::Decade(asked) => decades::find(text, asked),
            Piece::Glued(word) => glued::find(text, word),
            Piece::Year(asked) => eras::find(text, asked),
            Piece::PlusSigns(asked) => plus_signs::find(text, asked),
            Piece::Greek(name) => greek_at(text, name),
            Piece::Relation(asked) => relations::find(text, asked),
            Piece::Topped(letter) => topped::find(text, *letter),
            Piece::Signed(asked) => signed::find(text, asked),
            Piece::Named(name) => short_names::find(text, name),
            Piece::Sign(sign) => sign_at(text, *sign),
            Piece::Inverse(asked) => inverses::find(text, asked),
            Piece::Section(asked) => sections::find(text, asked),
            Piece::Unit(unit) => unit_at(text, *unit),
            Piece::Mark(mark) => marks::find(text, *mark),
            Piece::Said(asked) => aloud::find(text, asked),
            Piece::Equation(one) => equations::find(text, *one),
            Piece::Function(f) => functions::find(text, *f),
            Piece::Ion(asked) => oxidation::find(text, asked),
            Piece::Isotope(one) => {
                isotopes::find(text, one).or_else(|| Piece::Formula(one.formula()).place(text))
            }
            Piece::Label(label) => labels::find(text, label),
            Piece::Sum(asked) => money::find(text, asked),
            Piece::Amount(amount) => amounts::find(text, amount),
            Piece::Joined(asked) => joined::find(text, asked),
            Piece::Initials(letters) => initials_at(text, letters),
            Piece::Size(a, b) => sizes(text)
                .find(|(_, x, y)| x.eq_ignore_ascii_case(a) && y.eq_ignore_ascii_case(b))
                .map(|(at, ..)| at),
            Piece::Magnitude(asked) => magnitudes::find(text, asked),
            Piece::Over(above, below) => over_at(text, above, below),
            Piece::Primed(asked) => primes::find(text, asked),
            Piece::Term(asked) => circles::find(text, asked),
            Piece::Fraction(sign) => fraction_at(text, *sign),
            Piece::GreekPair(asked) => greek_pairs::find(text, asked),
            Piece::Number { digits, typed } => number_at(text, digits, *typed),
            Piece::Formula(f) | Piece::Swapped(f, _) => {
                let (short, from) = squeezed_from(text);
                let at = find_formula_or_ion(&short, f)?;
                let last = from[at.1 - 1];
                Some((from[at.0], last + text[last..].chars().next()?.len_utf8()))
            }
            Piece::Below(word) => below_at(text, word),
        }
    }
}

/// The signs around the letters of the languages of India.
fn is_vowel_sign(c: char) -> bool {
    matches!(c, '\u{900}'..='\u{dff}') && is_combining_mark(c)
}

/// The Greek letters that stand for something, as in "ΔG". The ones in a Greek word don't.
fn signs(text: &str) -> impl Iterator<Item = (usize, char)> {
    let is_greek = |c: char| matches!(c, '\u{370}'..='\u{3ff}' | '\u{1f00}'..='\u{1fff}' | 'µ' | '∆' | '\u{2126}');
    text.split_inclusive(move |c| !is_greek(c))
        .scan(0, |next, run| {
            let at = *next;
            *next += run.len();
            Some((at, run))
        })
        .filter(move |(_, run)| (1..=2).contains(&run.chars().filter(|&c| is_greek(c)).count()))
        .flat_map(|(at, run)| run.char_indices().map(move |(i, c)| (at + i, c)))
        .filter(move |&(_, c)| is_greek(c))
}

/// Where a Greek letter stands: the sign, `\lambda` or `\Delta`, or its English name.
fn greek_at(text: &str, name: &str) -> Option<(usize, usize)> {
    let known = GREEK.iter().find(|(n, _)| *n == name)?.1;
    if let Some((at, c)) = signs(text).find(|(_, c)| known.contains(c)) {
        return Some((at, at + c.len_utf8()));
    }
    let mut at = 0;
    for word in text.split_inclusive(|c: char| !c.is_ascii_alphabetic()) {
        let letters = word.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
        // LaTeX has `\varphi` too.
        let is_command = text[..at].ends_with('\\');
        let plain = letters.strip_prefix("var").filter(|_| is_command);
        if plain.unwrap_or(letters).eq_ignore_ascii_case(name) {
            return Some((at - usize::from(is_command), at + letters.len()));
        }
        at += word.len();
    }
    None
}

/// Where a fraction stands: its sign, "1/2" or LaTeX. "11/2" and the date 1/2/2027 are others.
fn fraction_at(text: &str, sign: char) -> Option<(usize, usize)> {
    let (_, above, below) = FRACTIONS.into_iter().find(|f| f.0 == sign)?;
    if let Some(at) = text.find(sign) {
        return Some((at, at + sign.len_utf8()));
    }
    let goes_on = |c: char| c.is_ascii_digit() || c == '/';
    let typed = format!("{above}/{below}");
    let typed = text.match_indices(&typed).find(|(at, _)| {
        !text[..*at].ends_with(goes_on) && !text[at + typed.len()..].starts_with(goes_on)
    });
    if let Some((at, found)) = typed {
        return Some((at, at + found.len()));
    }
    let latex = [
        format!("frac{{{above}}}{{{below}}}"),
        format!("frac{above}{below}"),
    ];
    let latex = latex.iter().find_map(|latex| {
        let at = text.find(latex.as_str())?;
        // From the backslash on.
        Some((text[..at].rfind('\\').unwrap_or(at), at + latex.len()))
    });
    latex.or_else(|| fraction_in_words(text, sign))
}

/// "Two thirds" and "two-thirds". A half is too much else.
fn fraction_in_words(text: &str, sign: char) -> Option<(usize, usize)> {
    let (first, second): (&[&str], &[&str]) = match sign {
        '½' => (&["one"], &["half"]),
        '⅓' => (&["one", "a"], &["third"]),
        '⅔' => (&["two"], &["thirds"]),
        '¼' => (&["one", "a"], &["quarter", "fourth"]),
        '¾' => (&["three"], &["quarters", "fourths"]),
        '⅕' => (&["one", "a"], &["fifth"]),
        _ => (&["one", "an"], &["eighth"]),
    };
    let lower = text.to_ascii_lowercase();
    second.iter().find_map(|name| {
        lower.match_indices(name).find_map(|(at, _)| {
            let end = at + name.len();
            let before = lower[..at].strip_suffix([' ', '-'])?;
            let word = first.iter().find(|word| before.ends_with(**word))?;
            let from = before.len() - word.len();
            // "A third person" is somebody.
            let rest = &lower[end..];
            let is_part = word.len() > 2 || rest.trim_start().starts_with("of ");
            let is_apart = !lower[..from].ends_with(char::is_alphanumeric)
                && !rest.starts_with(char::is_alphanumeric);
            (is_part && is_apart).then_some((from, end))
        })
    })
}

/// Whole numbers, and where they start. The commas in "12,345" belong to it, those in "1,2" and
/// "1,2345" don't make a number. What stands behind a point is left out too. The spaces in
/// "12 345" belong to it as well, but not those in "2026 100" or "12 345 6".
fn numbers(text: &str) -> Vec<(usize, &str)> {
    let mut out = vec![];
    let mut at = 0;
    while let Some(start) = text[at..].find(|c: char| c.is_ascii_digit()) {
        let from = at + start;
        let run = &text[from..];
        if let Some(spaced) = spaced_number(run)
            && !text[..from].ends_with(|c: char| c.is_alphanumeric())
        {
            out.push((from, spaced));
            at = from + spaced.len();
            continue;
        }
        let end = run.find(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'));
        let run = &run[..end.unwrap_or(run.len())];
        at = from + run.len();
        let number = run.split('.').next().unwrap_or_default();
        let number = number.trim_end_matches(',');
        let mut groups = number.split(',');
        let first = groups.next().unwrap_or_default();
        let fits = groups.all(|g| g.len() == 3) && (first.len() <= 3 || first == number);
        if fits && !text[..from].ends_with(|c: char| c.is_alphanumeric()) {
            out.push((from, number));
        }
    }
    out
}

/// "12 345 678" at the start of a text.
fn spaced_number(text: &str) -> Option<&str> {
    let digits = |t: &str| t.bytes().take_while(u8::is_ascii_digit).count();
    let mut end = digits(text);
    let first = end;
    while let Some(space) = text[end..].chars().next().filter(|c| NARROW.contains(c)) {
        let from = end + space.len_utf8();
        match digits(&text[from..]) {
            0 => break,
            3 => end = from + 3,
            _ => return None,
        }
    }
    let goes_on = text[end..].starts_with(|c: char| c.is_alphabetic());
    (end > first && first <= 3 && !text.starts_with('0') && !goes_on).then_some(&text[..end])
}

/// The number with these digits, written in another way than it was `typed`.
fn number_at(text: &str, digits: &str, typed: Grouping) -> Option<(usize, usize)> {
    numbers(text)
        .into_iter()
        .find(|(_, n)| {
            let all = n.bytes().filter(u8::is_ascii_digit);
            // Only the index knows words, and "12 345" is two of them.
            let same = Grouping::of(n) == typed && typed != Grouping::Spaces;
            !same && all.eq(digits.bytes())
        })
        .map(|(at, n)| (at, at + n.len()))
}

impl Db {
    /// The pages with the formulas and unspaced words of a search. Empty when it has none.
    pub fn written_inside(
        &self,
        query: &str,
        notebook: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SearchHit>> {
        // "Carbon dioxide" is on the page as CO₂.
        let formulas = short_names::others(query)
            .into_iter()
            .map(|(_, other)| other);
        let formulas =
            formulas.filter(|n| n.contains(|c: char| c.is_ascii_digit()) && !n.contains(' '));
        let spoken = spoken::in_signs(query);
        let spoken = spoken.iter().map(String::as_str);
        let all = [query].into_iter().chain(formulas).chain(spoken);
        let all = all.collect::<Vec<_>>();
        self.with_pieces(&Piece::all_in(&all.join(" ")), notebook, limit)
    }

    /// The pages with ∫, for someone who searches "integral". Pages that have the word itself are
    /// found by the word index.
    pub fn with_signs(
        &self,
        query: &str,
        notebook: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SearchHit>> {
        self.with_pieces(&Piece::named(query), notebook, limit)
    }

    fn with_pieces(
        &self,
        pieces: &[Piece],
        notebook: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SearchHit>> {
        if pieces.is_empty() {
            return Ok(vec![]);
        }
        let formulas = pieces
            .iter()
            .any(|p| matches!(p, Piece::Formula(_) | Piece::Isotope(_)));
        let beside = pieces.iter().any(|p| matches!(p, Piece::Beside(_)));
        let below = pieces.iter().any(|p| matches!(p, Piece::Below(_)));
        let mut stmt = self.conn.prepare(
            "SELECT id, text, handwritten, source_path FROM pages
             WHERE ?1 IS NULL OR notebook = ?1",
        )?;
        let mut rows = stmt.query(params![notebook])?;
        let (mut all, mut on) = (0, vec![0; pieces.len()]);
        let mut found: Vec<(i64, bool, Vec<bool>)> = vec![];
        // Which pieces a page has.
        let look = |text: &str| -> Vec<bool> {
            let short = if formulas || below && has_below(text) {
                squeezed(text)
            } else {
                String::new()
            };
            // Most pages have only Latin letters.
            let unspaced = beside && !text.is_ascii() && text.contains(without_spaces);
            let has = |p: &Piece| match p {
                Piece::Beside(_) => unspaced && p.is_in(text, &short),
                _ => p.is_in(text, &short),
            };
            pieces.iter().map(has).collect()
        };
        // Looking takes longer than reading from the disk, so many pages are looked at side by side.
        loop {
            let mut pages: Vec<(i64, bool, String)> = vec![];
            while pages.len() < AT_ONCE
                && let Some(row) = rows.next()?
            {
                let text: String = row.get(1)?;
                let own = is_own(row.get(2)?, row.get_ref(3)?.as_str()?, &text);
                pages.push((row.get(0)?, own, text));
            }
            all += pages.len();
            let looked = on_cores(&pages, |part| {
                part.iter().map(|(.., text)| look(text)).collect::<Vec<_>>()
            });
            for ((id, own, _), has) in pages.iter().zip(looked.into_iter().flatten()) {
                if has.contains(&true) {
                    for (on, has) in on.iter_mut().zip(&has) {
                        *on += usize::from(*has);
                    }
                    found.push((*id, *own, has));
                }
            }
            if pages.len() < AT_ONCE {
                break;
            }
        }
        // What is on few pages says more than what is on many.
        let worth = |i: usize| (1.0 + all as f64 / on[i] as f64).ln();
        let points = |has: &[bool]| -> f64 {
            let points = |i: usize| match pieces[i] {
                // A page with what was typed says more, and is worth it once.
                Piece::Swapped(_, typed) if has[typed] => 0.0,
                Piece::Swapped(_, typed) if on[typed] > 0 => worth(i).min(worth(typed) / 2.0),
                _ => worth(i),
            };
            (0..has.len()).filter(|i| has[*i]).map(points).sum()
        };
        let mut best: Vec<_> = found
            .into_iter()
            .map(|(id, own, has)| (points(&has), own, id, has))
            .collect();
        let most = best.iter().map(|b| b.0).fold(0.0, f64::max);
        best.retain(|b| b.0 >= most / 2.0);
        let worth = |points: f64, own: bool| if own { points * OWN } else { points };
        best.sort_by(|a, b| worth(b.0, b.1).total_cmp(&worth(a.0, a.1)));

        let mut page = self.conn.prepare(
            "SELECT notebook, page, text, image_path, handwritten FROM pages WHERE id = ?1",
        )?;
        let mut hits = vec![];
        for (_, _, id, has) in best.into_iter().take(limit) {
            let hit = page.query_row(params![id], |r| {
                let text: String = r.get(2)?;
                let place = pieces
                    .iter()
                    .zip(&has)
                    .find(|(_, has)| **has)
                    .and_then(|(piece, _)| piece.place(&text));
                Ok(SearchHit {
                    notebook: r.get(0)?,
                    page: r.get(1)?,
                    snippet: excerpt(&text, place.unwrap_or((0, 0))),
                    image_path: r.get(3)?,
                    handwritten: r.get::<_, bool>(4)? && !text.contains(IN_PICTURES),
                })
            });
            // Another eru process may have replaced the page since: then it is left out.
            hits.extend(hit.optional()?);
        }
        Ok(hits)
    }

    /// Is a search only the name of a sign, in more than one word? "Second derivative" is f″, and a
    /// page with a second and a derivative somewhere is about something else.
    pub fn asks_for_sign(query: &str) -> bool {
        let words = query.split(|c: char| !c.is_alphanumeric());
        let words: Vec<String> = words
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect();
        let whole = format!(" {} ", words.join(" "));
        let mut signs = SIGNS.iter().flat_map(|(.., names)| names.iter());
        let is_it = |name: &&str| whole.len() <= name.len() + 3 && marks::has(&whole, name);
        words.len() > 1
            && (signs.any(&is_it) || marks::is_name(&whole) || equations::is_name(&whole))
    }

    /// Does a search say which lecture or chapter it is about?
    pub fn asks_for_place(query: &str) -> bool {
        places::has_one(&pieces(&plain(query)))
    }

    /// The words that notebooks have in their names for the lecture or chapter in a search: "lecture"
    /// for "lec 5".
    pub fn words_for_places(&self, query: &str) -> Result<Vec<String>> {
        if !Self::asks_for_place(query) {
            return Ok(vec![]);
        }
        let wanted = pieces(&plain(query));
        let mut stmt = self.conn.prepare("SELECT DISTINCT notebook FROM pages")?;
        let names = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let names = names.map(|name| Ok(pieces(&plain(&name?))));
        let names = names.collect::<Result<Vec<_>>>()?;
        Ok(places::other_words(&names, &wanted))
    }

    /// The first page of notebooks that have every word of the search in their name or course.
    pub fn named(&self, query: &str) -> Result<Vec<SearchHit>> {
        let short = plain(query);
        let mut names = vec![short.clone()];
        for (one, other) in short_names::others(query) {
            names.push(short.replace(one, other));
        }
        // They come with the last changed one first.
        let mut found = self.notebooks()?;
        found.retain(|n| names.iter().any(|name| has_words(&n.notebook, name)));
        // The very name comes first, then one with the same words.
        found.sort_by_key(|n| {
            let whole = plain(&n.notebook).contains(&short);
            (!whole, !has_same_words(&n.notebook, &short))
        });
        let mut hits = vec![];
        for n in found.into_iter().take(NAMED) {
            let pages = self.read_pages(&n.notebook, 0, i64::MAX)?;
            hits.extend(pages.into_iter().next().map(|p| SearchHit {
                notebook: n.notebook,
                page: p.page,
                snippet: excerpt(without_properties(&p.text).trim_start(), (0, 0)),
                image_path: p.image_path,
                handwritten: p.handwritten && !p.text.contains(IN_PICTURES),
            }));
        }
        Ok(hits)
    }
}

/// A name the way people type it: "Révolution" and "revolution" are the same, and so are the two
/// ways computers store an é. File names on a Mac often have the one that nobody types.
pub fn plain(name: &str) -> String {
    name.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Letters and the number after them, as people say them. "03" and "3" are the same number.
pub fn pieces(text: &str) -> Vec<String> {
    let mut out = vec![];
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        let chars: Vec<char> = word.chars().collect();
        let mut start = 0;
        for i in 1..=chars.len() {
            let split =
                i == chars.len() || chars[i].is_ascii_digit() != chars[i - 1].is_ascii_digit();
            if !split {
                continue;
            }
            let piece: String = chars[start..i].iter().collect();
            start = i;
            let number = piece.chars().all(|c| c.is_ascii_digit());
            let piece = if number {
                match piece.trim_start_matches('0') {
                    "" => "0".to_string(),
                    rest => rest.to_string(),
                }
            } else {
                piece
            };
            if !piece.is_empty() {
                out.push(piece);
            }
        }
    }
    out
}

/// Does the name of a notebook, with its folders, have every word of this `plain` text? Lectures
/// and days can have another name: "lec 5" for "Lecture 5".
pub fn has_words(notebook: &str, text: &str) -> bool {
    let (name, wanted) = (pieces(&plain(notebook)), pieces(text));
    has_same_words(notebook, text) || places::is_named(&name, &wanted)
}

/// The same with the very words. "week3" is the words "week" and "3" next to each other.
fn has_same_words(notebook: &str, text: &str) -> bool {
    let name = pieces(&plain(notebook));
    let wanted: Vec<Vec<String>> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(pieces)
        .collect();
    let has = |word: &Vec<String>| name.windows(word.len()).any(|got| got == word.as_slice());
    !wanted.is_empty() && wanted.iter().all(has)
}

/// How many pages are read before they are looked at. All at once would need much memory.
pub const AT_ONCE: usize = 512;

/// The answers for the parts of a list, in order, worked out on up to four cores. Not on the threads that
/// read new notes: during the first index those are busy for seconds, and a search would wait.
pub fn on_cores<T: Sync, A: Send>(all: &[T], answer: impl Fn(&[T]) -> A + Sync) -> Vec<A> {
    /// Fewer than this are done before another thread has started.
    const FEW: usize = 32;
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let each = all.len().div_ceil(cores).max(FEW);
    let (first, others) = all.split_at(each.min(all.len()));
    let answer = &answer;
    std::thread::scope(|scope| {
        let others: Vec<_> = others
            .chunks(each)
            .map(|part| scope.spawn(move || answer(part)))
            .collect();
        let mut out = vec![answer(first)];
        for part in others {
            match part.join() {
                Ok(done) => out.push(done),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        out
    })
}

const SLIDES_OR_PDF: [&str; 3] = [".pdf", ".pptx", ".odp"];

/// Did the student write this page? The same as `OWN` in `db.rs`.
fn is_own(handwritten: bool, source: &str, text: &str) -> bool {
    let source = source.to_lowercase();
    (handwritten && !text.contains(IN_PICTURES))
        || !SLIDES_OR_PDF.iter().any(|e| source.ends_with(e))
}

/// Letters of languages that don't put spaces around each word.
fn without_spaces(c: char) -> bool {
    matches!(c,
        '\u{0e00}'..='\u{0eff}' // Thai, Lao
        | '\u{1000}'..='\u{109f}' // Burmese
        | '\u{1780}'..='\u{17ff}' // Khmer
        | '\u{3005}'..='\u{3007}' | '\u{3041}'..='\u{30ff}' // Japanese
        | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}' // Chinese
        | '\u{ac00}'..='\u{d7af}' // Korean
    ) && c != '・'
}

/// The text without the marks around formulas, so that CO2, CO₂, $CO_2$, H<sub>2</sub>O and
/// \text{H}_2\text{O} read "co2" and "h2o". What is written above the line keeps a ^ before it.
fn squeezed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    squeeze(text, |_, c| out.push(c));
    out
}

/// The same, and where each byte of it comes from.
fn squeezed_from(text: &str) -> (String, Vec<usize>) {
    let (mut short, mut from) = (String::new(), vec![]);
    squeeze(text, |at, c| {
        short.push(c);
        from.resize(short.len(), at);
    });
    (short, from)
}

/// Can something in this text stand below the line?
fn has_below(text: &str) -> bool {
    text.contains(['_', '<']) || text.contains(is_lowered)
}

/// Where "ka" stands as K_a, Kₐ or K<sub>a</sub>. The word index finds the ones that are typed Ka.
fn below_at(text: &str, word: &str) -> Option<(usize, usize)> {
    let (short, from) = squeezed_from(text);
    let goes_on = |c: char| c.is_alphanumeric();
    short.match_indices(word).find_map(|(at, _)| {
        let end = at + word.len();
        let alone = !short[..at].ends_with(goes_on) && !short[end..].starts_with(goes_on);
        let last = from[end - 1];
        let to = last + text[last..].chars().next()?.len_utf8();
        (alone && has_below(&text[from[at]..to])).then_some((from[at], to))
    })
}

/// Calls `add` with each letter that stays, and where it comes from.
fn squeeze(text: &str, mut add: impl FnMut(usize, char)) {
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at + c.len_utf8()..];
        let mut next = at + c.len_utf8();
        match c {
            // Between the two halves of a fraction.
            '}' if rest.starts_with('{') => add(at, ' '),
            // "x_(n+1)"
            '_' if rest.starts_with('(') => next += 1,
            '{' | '}' | '_' | '$' | '~' => {}
            '\\' => {
                let name = rest.len()
                    - rest
                        .trim_start_matches(|c: char| c.is_ascii_alphabetic())
                        .len();
                if !matches!(
                    &rest[..name],
                    "text" | "mathrm" | "rm" | "ce" | "mathsf" | "textrm"
                ) {
                    add(at, ' ');
                }
                next += name;
            }
            '<' if let Some(tag) = ["sub>", "/sub>", "/sup>"]
                .iter()
                .find(|t| rest.starts_with(**t)) =>
            {
                next += tag.len();
            }
            '<' if rest.starts_with("sup>") => {
                add(at, '^');
                next += "sup>".len();
            }
            '−' | '–' => add(at, '-'),
            '₀'..='₉' => add(at, char::from(b'0' + (c as u32 - '₀' as u32) as u8)),
            c if is_lowered(c) => c.nfkd().for_each(|c| add(at, c)),
            c if is_raised(c) => {
                if !text[..at].ends_with(is_raised) {
                    add(at, '^');
                }
                c.nfkd().for_each(|c| {
                    add(
                        at,
                        if c == '−' {
                            '-'
                        } else {
                            c.to_ascii_lowercase()
                        },
                    )
                });
            }
            c => add(at, c.to_ascii_lowercase()),
        }
        at = next;
    }
}

/// "10²³" has two of them, and is 10^23.
fn is_raised(c: char) -> bool {
    matches!(
        c,
        '²' | '³' | '¹' | '⁰' | '⁴'
            ..='⁹' | '⁺' | '⁻' | 'ⁿ' | 'ⁱ' | 'ˣ' | 'ʸ' | 'ᵗ' | 'ᵏ' | 'ᵐ' | 'ᵀ'
    )
}

/// The letters below the line, as in Kₐ and xₙ.
fn is_lowered(c: char) -> bool {
    matches!(c, 'ₐ'..='ₜ' | 'ᵢ'..='ᵥ' | 'ⱼ')
}

/// "Fe3+" and Fe^3+ are the same ion. The charge is one digit with a sign, and nothing goes on
/// behind it: the x^2+3 of an equation has a power.
fn find_formula_or_ion(text: &str, formula: &str) -> Option<(usize, usize)> {
    let raised = |formula: &str| -> Option<(usize, usize)> {
        let (atoms, charge) = formula.split_at_checked(formula.len().checked_sub(1)?)?;
        let is_digit = charge.starts_with(|c: char| c.is_ascii_digit());
        (is_digit && !atoms.contains('^')).then_some(())?;
        ['+', '-']
            .iter()
            .find_map(|sign| find_formula(text, &format!("{atoms}^{charge}{sign}")))
    };
    let typed = || -> Option<(usize, usize)> {
        let ion = formula.strip_suffix(['+', '-'])?;
        ion.ends_with(|c: char| c.is_ascii_digit()).then_some(())?;
        find_formula(text, &formula.replacen('^', "", 1))
    };
    if let Some(isotope) = formula.strip_prefix('^') {
        return find_isotope(text, isotope);
    }
    find_formula(text, formula)
        .or_else(|| raised(formula))
        .or_else(typed)
        .or_else(|| find_amount(text, formula))
}

/// The signs of the elements, by how many protons they have.
const ELEMENTS: &str = "h he li be b c n o f ne na mg al si p s cl ar k ca sc ti v cr mn fe co ni \
    cu zn ga ge as se br kr rb sr y zr nb mo tc ru rh pd ag cd in sn sb te i xe cs ba la ce pr nd \
    pm sm eu gd tb dy ho er tm yb lu hf ta w re os ir pt au hg tl pb bi po at rn fr ra ac th pa u \
    np pu am cm bk cf es fm md no lr rf db sg bh hs mt ds rg cn nh fl mc lv ts og";

/// "14c", "c-14" and "^14c" are all "^14c". What has far too many or too few neutrons is something
/// else, and "3h" are hours.
fn isotope_of(word: &str) -> Option<String> {
    let bare = word.trim_start_matches('^');
    let (number, element) = match bare.split_once('-') {
        Some((element, number)) => (number, element),
        None => bare.split_at(bare.find(|c: char| !c.is_ascii_digit())?),
    };
    let typed_as_amount = word == bare && !word.contains('-') && is_unit(element);
    let protons = protons(element)?;
    let is_number = (1..=3).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit());
    let fits = is_number && (protons..=3 * protons).contains(&number.parse().ok()?);
    (fits && !typed_as_amount).then(|| format!("^{number}{element}"))
}

pub fn protons(element: &str) -> Option<usize> {
    let at = ELEMENTS.split_whitespace().position(|e| e == element)?;
    Some(at + 1)
}

/// ¹⁴C as "^14c", "14c" or "c-14", and with its protons as "^146c" or "6^14c".
fn find_isotope(text: &str, isotope: &str) -> Option<(usize, usize)> {
    let (number, element) = isotope.split_at(isotope.find(|c: char| !c.is_ascii_digit())?);
    let protons = protons(element)?;
    let raised = || {
        [
            format!("{protons}^{isotope}"),
            format!("^{number}{protons}{element}"),
        ]
        .iter()
        .find_map(|f| find_formula(text, f))
    };
    let typed = if is_unit(element) {
        format!("^{isotope}")
    } else {
        isotope.to_string()
    };
    find_formula(text, &typed)
        .or_else(raised)
        .or_else(|| find_formula(text, &format!("{element}-{number}")))
}

/// "10km" and "10 km" are the same amount. The unit is the whole word, so "10km" is not "10 kmol".
fn find_amount(text: &str, formula: &str) -> Option<(usize, usize)> {
    let split = formula.find(|c: char| !is_digit_or_point(c))?;
    let (num, unit) = formula.split_at(split);
    (!num.is_empty() && is_unit(unit)).then_some(())?;
    text.match_indices(num)
        .filter(|(at, _)| !in_number(&text[..*at]))
        .find_map(|(at, _)| {
            let rest = &text[at + num.len()..];
            let gap = rest.len() - rest.trim_start().len();
            let after = &rest[gap..];
            let end = after.find(|c: char| !(c.is_alphabetic() || c == '°'));
            let written = &after[..end.unwrap_or(after.len())];
            let start = at + num.len() + gap;
            if as_unit(written) == as_unit(unit) {
                return Some((at, start + written.len()));
            }
            // "10 kΩ" can be "10k ohm" on the page.
            let ohm = (after.strip_prefix("k ")?)
                .split(|c: char| !c.is_alphabetic())
                .next()?;
            (is_ohm(ohm) && as_unit(unit) == "kω").then_some((at, start + 2 + ohm.len()))
        })
}

fn is_digit_or_point(c: char) -> bool {
    c.is_ascii_digit() || c == '.' || c == ','
}

/// Is a number still going on here? The "5 km" in "1.5 km" is another amount.
fn in_number(before: &str) -> bool {
    let digits = before.trim_end_matches(['.', ',']);
    before.len() - digits.len() <= 1 && digits.ends_with(|c: char| c.is_ascii_digit())
}

/// A number and one of the units people write right after it. A lone "a" is a word, not amperes.
fn is_unit(word: &str) -> bool {
    const UNITS: &[&str] = &[
        "°c", "°f", "km", "m", "cm", "mm", "nm", "kg", "g", "mg", "l", "ml", "s", "ms", "min", "h",
        "hz", "khz", "mhz", "j", "kj", "n", "pa", "kpa", "v", "mv", "ma", "w", "kw", "k", "mol",
        "ev", "μm", "pm", "dm", "ft", "μg", "ng", "lb", "lbs", "dl", "μl", "μs", "μa", "μv", "μf",
        "μc", "μmol", "nf", "pf", "nc", "mt", "mh", "ω", "kω", "mω", "ns", "ghz", "cal", "kcal",
        "mj", "kn", "mpa", "gpa", "atm", "bar", "mbar", "torr", "mmhg", "kv", "mw", "gw", "kwh",
        "mmol", "nmol", "kmol", "kev", "mev", "gev", "kb", "mb", "gb", "tb", "ppm", "rpm", "db",
    ];
    UNITS.contains(&as_unit(word).as_str())
}

/// Most keyboards have no "μ" and no "Ω", so people type "10 um" and "4 kohm". Both signs are in
/// Unicode twice.
fn as_unit(word: &str) -> String {
    let word = word.to_lowercase().replace('µ', "μ");
    if let Some(unit) = named_unit(&word) {
        return unit;
    }
    let word = match word.strip_suffix("ohms").or(word.strip_suffix("ohm")) {
        Some(size) => format!("{size}ω"),
        None => word,
    };
    match word.strip_prefix('u') {
        Some(unit) if !unit.is_empty() => format!("μ{unit}"),
        _ => word,
    }
}

/// "kilometers" as "km" and "volts" as "v".
fn named_unit(word: &str) -> Option<String> {
    const SIZES: [(&str, &str); 9] = [
        ("kilo", "k"),
        ("centi", "c"),
        ("milli", "m"),
        ("micro", "μ"),
        ("nano", "n"),
        ("pico", "p"),
        ("deci", "d"),
        ("mega", "m"),
        ("giga", "g"),
    ];
    const NAMES: [(&str, &str); 22] = [
        ("meter", "m"),
        ("metre", "m"),
        ("gram", "g"),
        ("liter", "l"),
        ("litre", "l"),
        ("second", "s"),
        ("volt", "v"),
        ("watt", "w"),
        ("joule", "j"),
        ("newton", "n"),
        ("pascal", "pa"),
        ("hertz", "hz"),
        ("mole", "mol"),
        ("ohm", "ω"),
        // Without a size, `amounts` finds these: "a" is a word.
        ("ampere", "a"),
        ("amp", "a"),
        ("coulomb", "c"),
        ("farad", "f"),
        ("tesla", "t"),
        ("calorie", "cal"),
        ("electronvolt", "ev"),
        ("byte", "b"),
    ];
    let one = word.strip_suffix('s').unwrap_or(word);
    match one {
        // "Part 1 second law" and "chapter 3 Newton" ask for no amount.
        "second" | "newton" if one == word => return None,
        "minute" => return Some("min".into()),
        "hour" => return Some("h".into()),
        "kelvin" => return Some("k".into()),
        // Kiloohm is said without its first "o".
        "kilohm" => return Some("kω".into()),
        "megohm" => return Some("mω".into()),
        _ => {}
    }
    NAMES.iter().find_map(|(name, sign)| {
        let size = one.strip_suffix(name)?;
        let size = SIZES.iter().find(|(long, _)| *long == size);
        match size {
            Some((_, short)) => Some(format!("{short}{sign}")),
            None => (one == *name).then(|| sign.to_string()),
        }
    })
}

/// Is this what stands behind the "k" of "10k ohm"?
fn is_ohm(word: &str) -> bool {
    as_unit(word) == "ω"
}

fn amount_of(token: &str) -> Option<String> {
    let split = token.find(|c: char| !is_digit_or_point(c))?;
    let (num, unit) = token.split_at(split);
    (!num.is_empty() && is_unit(unit)).then(|| format!("{num}{unit}"))
}

/// "x squared" as "x^2", and "cm3" as "cm^3": keyboards have no small ² and ³.
fn raised(query: &str) -> impl Iterator<Item = String> {
    const MEASURES: [&str; 8] = ["m", "cm", "mm", "km", "dm", "nm", "s", "ft"];
    let words: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut out = vec![];
    // "3e8" and "1e-5", as a calculator writes them.
    for word in query.split(char::is_whitespace) {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        if let Some((number, power)) = word.split_once(['e', 'E'])
            && digits(&number.replacen('.', "", 1))
            && digits(power.trim_start_matches(['-', '+']))
        {
            out.push(format!("10^{}", power.trim_start_matches('+')));
        }
    }
    for (i, word) in words.iter().enumerate() {
        let power = match words.get(i + 1).map(String::as_str) {
            Some("squared") => Some('2'),
            Some("cubed") => Some('3'),
            _ => None,
        };
        // Longer words, as in "chi squared", are found as they are.
        if let Some(power) = power
            && word.chars().count() <= 3
            && !COMMON.contains(&word.as_str())
        {
            out.push(format!("{word}^{power}"));
        }
        // "R2" and "chi2" in statistics. "O2" is oxygen, and "x2" is x₂.
        match word.as_str() {
            "r2" => out.push("r^2".into()),
            "chi2" => out.push("χ^2".into()),
            _ => {}
        }
        let unit = word.trim_start_matches(|c: char| c.is_ascii_digit());
        if let Some(unit) = unit.strip_suffix(['2', '3'])
            && MEASURES.contains(&unit)
        {
            out.push(format!("{unit}^{}", &word[word.len() - 1..]));
        }
    }
    out.into_iter()
}

/// Japanese keyboards also write "ＡＴＰ" and "ｺｰﾋｰ", and さくら is サクラ too. This has the other way
/// to write each word of a search.
fn other_keyboard(query: &str) -> Vec<String> {
    let shifted = |word: &str, from: std::ops::RangeInclusive<char>, by: i32| -> String {
        let shift = |c: char| char::from_u32((c as i32 + by) as u32).unwrap_or(c);
        word.chars()
            .map(|c| if from.contains(&c) { shift(c) } else { c })
            .collect()
    };
    let mut out = vec![];
    for word in query.split(|c: char| !(c.is_alphanumeric() || c == 'ー')) {
        // One letter alone says too little.
        if word.chars().count() < 2 {
            continue;
        }
        let usual: String = word.nfkc().collect();
        out.extend([
            shifted(&usual, 'ァ'..='ヶ', -0x60),
            shifted(&usual, 'ぁ'..='ゖ', 0x60),
            usual,
        ]);
        out.retain(|other| other != word);
    }
    out
}

/// "DNA" in "DNAは" and "このDNA": nothing separates it from the Japanese, Chinese or Korean
/// around it, so the word index has all of that as one word.
fn beside_at(text: &str, word: &str) -> Option<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    lower
        .match_indices(word)
        .map(|(at, _)| (at, at + word.len()))
        .find(|&(from, to)| {
            let before = text[..from].chars().next_back();
            let after = text[to..].chars().next();
            let goes_on = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
            let beside = |c: Option<char>| c.is_some_and(without_spaces);
            !goes_on(before) && !goes_on(after) && (beside(before) || beside(after))
        })
}

/// "sin^2" and "tan^-1", which have the angle right behind them: sin²θ.
fn is_function(formula: &str) -> bool {
    const NAMES: [&str; 11] = [
        "sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh", "log", "ln",
    ];
    formula.split_once('^').is_some_and(|(name, power)| {
        NAMES.contains(&name) && power.ends_with(|c: char| c.is_ascii_digit())
    })
}

/// Where a formula stands on its own: "co2" is in "3co2", but not in "co23" or "hco2".
fn find_formula(text: &str, formula: &str) -> Option<(usize, usize)> {
    let has_angle = is_function(formula);
    let goes_on = |c: char| c.is_alphanumeric() && !(has_angle && c.is_alphabetic());
    text.match_indices(formula)
        .map(|(at, _)| (at, at + formula.len()))
        .find(|&(from, to)| {
            let mut before = &text[..from];
            if formula.starts_with(|c: char| c.is_ascii_digit()) {
                if in_number(before) {
                    return false;
                }
            } else {
                // "3co2" is three of them. In "c2h6", the 2 belongs to the c.
                before = before.trim_end_matches(|c: char| c.is_ascii_digit());
            }
            !before.ends_with(|c: char| c.is_alphanumeric()) && !text[to..].starts_with(goes_on)
        })
}

/// Puts two stars around what was found, which has the signs for the start and the end of a text
/// around it here. Where the note has it in bold, those stars go: ****energy**** reads badly.
pub fn starred(excerpt: &str) -> String {
    let mut out = String::with_capacity(excerpt.len());
    let mut rest = excerpt;
    while let Some(at) = rest.find("**") {
        out += &rest[..at];
        let inside = &rest[at + 2..];
        let end = inside.find("**").filter(|end| {
            let bold = &inside[..*end];
            !bold.is_empty() && bold.trim() == bold && !bold.contains('\n')
        });
        let Some(end) = end else {
            out += "**";
            rest = inside;
            continue;
        };
        let stars = if inside[..end].contains('\u{2}') {
            ""
        } else {
            "**"
        };
        for part in [stars, &inside[..end], stars] {
            out += part;
        }
        rest = &inside[end + 2..];
    }
    (out + rest).replace(['\u{2}', '\u{3}'], "**")
}

/// The text around a place, with stars around what was found, as in other search results.
fn excerpt(text: &str, (from, to): (usize, usize)) -> String {
    let start = text[..from]
        .char_indices()
        .rev()
        .take(60)
        .last()
        .map_or(from, |(i, _)| i);
    let end = to
        + text[to..]
            .char_indices()
            .nth(120)
            .map_or(text.len() - to, |(i, _)| i);
    // Not in the middle of a word, where there are spaces.
    let start = match text[start..from].find(char::is_whitespace) {
        Some(space) if start > 0 => start + space,
        _ => start,
    };
    let end = match text[to..end].rfind(char::is_whitespace) {
        Some(space) if end < text.len() => to + space,
        _ => end,
    };
    let std::ops::Range { start, end } = whole(text, start..end, from..to);
    let found = &text[from..to];
    // Stars inside LaTeX would break it.
    let (left, right) = if found.is_empty() || found.contains(['\\', '{', '_']) {
        ("", "")
    } else {
        ("\u{2}", "\u{3}")
    };
    starred(&format!(
        "{}{}{left}{found}{right}{}{}",
        if start > 0 { " … " } else { "" },
        &text[start..from],
        &text[to..end],
        if end < text.len() { " … " } else { "" },
    ))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::{embed, lessons};

    fn notes(pages: &[(&str, &str)]) -> Db {
        let db = Db::open(Path::new(":memory:")).unwrap();
        for (notebook, text) in pages {
            let input = crate::db::PageInput {
                notebook,
                source_path: &format!("/notes/{notebook}.md"),
                page: 1,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&input, chrono::Utc::now()).unwrap();
        }
        db
    }

    fn first(db: &Db, query: &str) -> String {
        let hits = embed::search(Path::new("/no/search/model"), db, query, None, 8).unwrap();
        hits.first().map_or(String::new(), |h| h.notebook.clone())
    }

    #[test]
    fn finds_programming_languages_by_their_signs() {
        for (query, text, other) in [
            ("c++", "a C++ program", "a C program in C"),
            ("c# class", "a class in C#", "a class in C, a class"),
            ("c++ pointers", "pointers in C++", "pointers in C, pointers"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    /// The handwriting reader writes LaTeX, people type "CO2", and typed notes have all kinds.
    #[test]
    fn finds_a_formula_however_it_is_written() {
        let db = notes(&[
            (
                "latex",
                r"$\frac{2 \, \text{mol} \, CO_2}{1 \, \text{mol}}$ from the air",
            ),
            ("upright", r"$2\text{H}_2\text{SO}_4$ is an acid"),
            ("small", "Plants need H₂O and light."),
            ("html", "Table salt and NH<sub>3</sub>"),
            ("ion", r"Sulfate is $SO_4^{2-}$, and Ca²⁺ is calcium"),
            ("other", "2 mol of CO, 4 moles of H, and SO on: 3 O 2"),
        ]);
        for (query, notebook) in [
            ("CO2", "latex"),
            ("co₂", "latex"),
            ("$CO_2$", "latex"),
            ("H2SO4", "upright"),
            ("what is H2SO4 used for?", "upright"),
            ("H2O", "small"),
            ("NH3", "html"),
            ("SO4", "ion"),
            (r"\text{SO}_4", "ion"),
            // Parts of other formulas.
            ("O2", ""),
            ("H2", ""),
            ("CO3", ""),
        ] {
            assert_eq!(first(&db, query), notebook, "{query}");
        }
    }

    #[test]
    fn finds_a_temperature_typed_without_the_degree_sign() {
        check(&[
            ("37C", "at 37 °C it", true),
            ("37 C", "at 37°C it", true),
            ("98.6F", "at 98.6 °F it", true),
            ("37C", "at 137 °C it", false),
            ("7C", "at 7 °F it", false),
        ]);
    }

    #[test]
    fn finds_powers_typed_without_a_small_number() {
        check(&[
            ("x squared", "so x² is", true),
            ("R2", "an R² of 0.9", true),
            ("chi2", "the χ² test", true),
            ("O2", "O² is", false),
            ("R squared", "$R^2$ is 0.9", true),
            ("x cubed", "so x³ is", true),
            ("x cubed", "so x² is", false),
            ("cm3", "is 5 cm³", true),
            ("5 m2", "is 5 m^2", true),
            ("5m2", "is 5 m²", true),
            ("m2", "is 5 m³", false),
            ("3e8", "c = 3×10⁸ m/s", true),
            ("1.6e-19", r"$1.6 \cdot 10^{-19}$ C", true),
            ("3e8", "10⁷ or 10⁸⁰", false),
            ("plus or minus", r"x = \frac{-b \pm \sqrt{D}}{2a}", true),
            ("±", r"so $\pm 3$", true),
        ]);
    }

    #[test]
    fn finds_an_ion_by_its_name() {
        for (query, text) in [
            ("iron(II)", "Fe²⁺ is pale green in water"),
            ("Fe3+", "iron(III) ions are brown"),
        ] {
            let db = notes(&[("other", "iron is a metal"), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_a_number_with_a_point_in_it_first() {
        let pages = [
            ("apart", "5 of the 3, and 3 of the 5"),
            ("growth", "It grew 3.5% that year"),
        ];
        assert_eq!(first(&notes(&pages), "3.5%"), "growth");
        assert_eq!(first(&notes(&pages), "3.5 percent"), "growth");
    }

    #[test]
    fn finds_a_word_written_as_one_and_as_two() {
        for (query, text, other) in [
            ("data base", "a database stores it", "data on the base"),
            ("hashmap", "a hash map stores it", "a map of roads"),
            ("e-mail", "an email was sent", "a male e"),
            ("pre-war", "prewar Germany", "war pre"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_words_from_other_keyboards() {
        check(&[
            ("ATP", "細胞のATPは大切", true),
            ("dna structure", "DNAの構造", true),
            ("ATP", "NATPは", false),
            ("ＡＴＰ", "ATP is made here", true),
            ("さくら", "サクラが咲く", true),
            ("サイボウ", "さいぼうです", true),
            ("ｺｰﾋｰ", "コーヒーを飲む", true),
            ("さくら", "サカナ", false),
        ]);
    }

    /// Notebooks called "page", with one of these texts each, that a search finds.
    fn check(rows: &[(&str, &str, bool)]) {
        for (query, text, found) in rows {
            let db = notes(&[("page", text), ("another", "Nothing of the kind")]);
            let expected = if *found { "page" } else { "" };
            assert_eq!(first(&db, query), expected, "{query} in {text}");
        }
    }

    #[test]
    fn finds_a_day_however_it_is_written() {
        for (query, text, other) in [
            (
                "14/07/1789",
                "14 July 1789: the Bastille",
                "14 people, 07 of 1789",
            ),
            ("July 14 1789", "it fell on 14/07/1789", "14 people in 1789"),
            ("jan 5", "January 5: the lecture", "5 people, Jan de Vries"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_an_isotope_however_it_is_written() {
        check(&[
            ("14C", "¹⁴C dating", true),
            ("C-14", "¹⁴C dating", true),
            ("¹⁴C", "C-14 dating", true),
            ("¹⁴C", "14C dating", true),
            ("14C", "C-14 dating", true),
            ("C-14", "14C dating", true),
            ("14C", "$^{14}C$ dating", true),
            ("14C", r"${}^{14}\text{C}$ dating", true),
            ("U-235", "²³⁵U splits", true),
            ("235U", "²³⁵U splits", true),
            ("14C", "14C dating", true),
            ("C-14", "C-14 dating", true),
            ("14C", "at 14 °C", false),
            ("14C", "room 114C", false),
            // With the number of protons too.
            ("C-14", r"${}^{14}_{6}\text{C}$ dating", true),
            ("14C", "$_6^{14}C$ dating", true),
            ("carbon 14", "¹⁴C dating", true),
            ("Carbon-14", r"${}^{14}_{6}\text{C}$ dating", true),
            ("carbon-14", "C-14 dating", true),
            ("14C", "Carbon-14 dating", true),
            ("C-14", "carbon 14 dating", true),
            ("carbon 14", "¹³C", false),
            // The number and the element have to be the same.
            ("C-14", "¹³C and ¹⁴N", false),
            ("14C", "the C-140 plane", false),
            // Hours and kelvins aren't isotopes, unless they are typed like one.
            ("K-40", "⁴⁰K decays", true),
            ("K-40", "cooled to 40K", false),
            ("3h", "seat H-3", false),
            ("3h", "it takes 3 h", true),
        ]);
    }

    #[test]
    fn finds_a_fraction_however_it_is_written() {
        check(&[
            ("1/2", "spin ½ particles", true),
            ("½", "spin 1/2 particles", true),
            ("½", r"spin $\frac{1}{2}$ particles", true),
            ("3/4", "¾ of them", true),
            ("1/3", "⅓ of them", true),
            ("1/2", r"spin $\frac{1}{2}$ particles", true),
            ("1/2", "a 1/2 b", true),
            ("½", r"spin $\tfrac12$ particles", true),
            ("1/2", "¼ of them", false),
            ("1/2 mv^2", "KE = ½mv²", true),
        ]);
        let inside = |query: &str, text: &str| {
            let hits = notes(&[("page", text)]).written_inside(query, None, 8);
            !hits.unwrap().is_empty()
        };
        assert!(inside("1/2", "a 1/2 b") && inside(r"$\frac{1}{2}$", "½"));
        for other in ["11/2", "1/20", "on 1/2/2027", "3/1/2"] {
            assert!(!inside("1/2", other) && !inside(other, "½"), "{other}");
        }
    }

    #[test]
    fn finds_an_equation_typed_without_its_powers() {
        check(&[
            ("E=mc2", "so E = mc² for light", true),
            ("E = mc2", r"$E = mc^{2}$", true),
            ("a2 + b2 = c2", "then a² + b² = c²", true),
            ("E=mc2", "so E = mc2 for light", true),
            // Oxygen isn't o squared.
            ("O2", "o² there", false),
        ]);
        let db = notes(&[("page", "Light has mc² and nothing else")]);
        assert!(!db.written_inside("E=mc2", None, 8).unwrap().is_empty());
    }

    #[test]
    fn finds_powers_typed_without_spaces() {
        for (query, text) in [
            ("a^2+b^2", "so a² + b² is"),
            ("a²+b²=c²", "so $a^2 + b^2 = c^2$ is"),
            ("x^2-y^2", "so x² − y² is"),
            ("A^T", "so Aᵀ is"),
        ] {
            row_inside(query, text, true);
        }
        for (query, text) in [("a^2+b^2", "so a + b is"), ("10^-3", "so 10³ is")] {
            row_inside(query, text, false);
        }
    }

    #[test]
    fn finds_a_century_by_its_other_names() {
        for (query, text, other) in [
            ("1800s", "industry in the 19th century", "1800 people came"),
            (
                "19th century",
                "industry in the 1800s",
                "19 people in a century",
            ),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_one_thing_over_another() {
        for (query, text) in [
            ("dy/dx", r"so $\frac{dy}{dx}$ is"),
            ("Δy/Δx", r"so $\dfrac{\Delta y}{\Delta x}$ is"),
            ("∂f/∂x", r"so $\frac{\partial f}{\partial x}$ is"),
            ("what is a/b?", r"so $\frac{a}{b}$ is"),
            ("x^2/2", r"so $\frac{x^{2}}{2}$ is"),
            ("5/6", r"so $\frac{5}{6}$ is"),
            ("2/5", "so ⅖ of it"),
        ] {
            row_inside(query, text, true);
        }
        for (query, text) in [
            ("a/b", r"so $\frac{a}{bc}$ is"),
            ("a/b", r"so $\frac{b}{a}$ is"),
            ("2/5", "so ⅗ of it"),
            ("and/or", "and then or"),
            ("a/b", r"so $\frac{a}{b"),
        ] {
            row_inside(query, text, false);
        }
    }

    #[test]
    fn finds_what_is_short_for_something() {
        for (query, text) in [
            ("USA", "the U.S.A. grew fast"),
            ("U.S.A.", "the USA grew fast"),
            ("U.S. history", "the US grew fast"),
            ("PhD", "write a Ph.D. thesis"),
            ("UN", "it was the U.N."),
        ] {
            row_inside(query, text, true);
        }
        for (query, text) in [
            ("U.S. history", "tell us more"),
            ("us", "the U.S. grew fast"),
            ("USA", "the U.S. grew fast"),
            ("3.14", "it is 3.14"),
            ("The end.", "The end."),
        ] {
            row_inside(query, text, false);
        }
        let text = "In Paris, the U.S.A. grew";
        assert_eq!(
            initials_at(text, "usa").map(|(a, b)| &text[a..b]),
            Some("U.S.A.")
        );
    }

    #[test]
    fn finds_a_year_before_christ() {
        for (query, text) in [
            ("500 bc", "500 BCE in Greece"),
            ("44 bce", "44 B.C.: Caesar dies"),
            ("200 ad", "in AD 200 Rome"),
        ] {
            let db = notes(&[("other", "200 ads, 44 or 500 cars"), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_a_word_with_a_greek_letter_in_front() {
        for (query, text, other) in [
            (
                "alpha helix",
                "the α-helix of a protein",
                "alpha male, a helix",
            ),
            ("beta blocker", "β-blockers slow it", "a blocker, beta test"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_the_size_of_a_matrix() {
        for (query, text) in [
            ("3x3 matrix", "a 3×3 matrix"),
            ("3×3", "a 3x3 matrix"),
            ("3 x 3", "a 3×3 matrix"),
            ("3x3", r"a $3 \times 3$ matrix"),
            ("mxn", "an m × n matrix"),
        ] {
            row_inside(query, text, true);
        }
        for (query, text) in [
            ("3x3", "so 3x + 3 is"),
            ("3x3", "a 13×3 matrix"),
            ("3x3", "a 3×30 matrix"),
            ("3x3", "it is 1.3 × 3"),
            ("max", "an m×n matrix"),
        ] {
            row_inside(query, text, false);
        }
    }

    #[test]
    fn finds_a_sign_by_its_name() {
        for (query, text) in [
            ("infinity", "the limit at ∞ of it"),
            ("infinity", r"as $x \to \infty$ it"),
            ("∞", r"as $x \to \infty$ it"),
            ("sqrt(2)", "√2 is irrational"),
            ("square root of 2", "√2 is irrational"),
            ("√2", r"$\sqrt{2}$ is irrational"),
            ("intersection", "A ∩ B is empty"),
            ("p implies q", r"so $p \Rightarrow q$"),
            ("if and only if", "p ⇔ q"),
            ("there exists x", "∃x ∈ S"),
            ("perpendicular lines", "a ⊥ b"),
            ("is force proportional to mass", "F ∝ m"),
            ("integral of x^2", "∫x²dx = x³/3"),
            ("limit", r"$\lim_{x \to 1} g$"),
            ("partial derivative", r"$\frac{\partial f}{\partial x}$"),
            ("≠", r"a $\neq$ b"),
            ("a union b", "A ∪ B has both"),
            ("for all x", r"$\forall y > 0$"),
            ("real numbers", r"for $x \in \mathbb{R}$"),
            ("integers", "k ∈ ℤ"),
            ("double integral", "∬ f dA"),
            ("cube root", r"$\sqrt[3]{8} = 2$"),
            ("gradient", "∇f points uphill"),
            ("partial derivatives", "∂f/∂x"),
            ("absolute value", "converges if |r| < 1"),
            ("second derivative", "f″(x) > 0"),
            ("inverse matrix", "A⁻¹A = I"),
            ("gibbs free energy", "ΔG < 0"),
            ("activation energy", "Eₐ = 50 kJ"),
            (r"\leq", "a ≤ b"),
        ] {
            let db = notes(&[("page", text), ("other", "Water boils")]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
        for (query, text) in [
            ("integral", "integrated circuits"),
            ("for all students", "∀x"),
            ("soviet union", "A ∪ B"),
            ("sum", r"the \summary of it"),
            ("integers", r"$\mathbb{R}$"),
            ("cube root", r"$\sqrt{8}$"),
            ("credit union b", "A ∪ B"),
            ("limit", r"a \linebreak"),
            ("in the cell", r"$x \in A$"),
        ] {
            row_inside(query, text, false);
            let hits = notes(&[("page", text)]).with_signs(query, None, 8);
            assert!(hits.unwrap().is_empty(), "{query}");
        }
        // The page that says what a limit is comes first.
        let db = notes(&[
            ("sign", r"$\lim_{x \to 1} g$"),
            ("words", "A limit is what the values get close to"),
        ]);
        assert_eq!(first(&db, "limit"), "words");
    }

    #[test]
    fn finds_a_unit_by_its_name() {
        for (query, text, found) in [
            ("ohm", "a 5 Ω resistor", true),
            ("ohm", r"a $5\,\Omega$ resistor", true),
            ("percent", "about 50% of them", true),
            ("celsius", "at 20 °C", true),
            ("angstrom", "5 Å apart", true),
            ("micrometer", "5 µm wide", true),
            ("micrometer", "5 μm wide", true),
            ("approximately", "x ≈ 5", true),
            ("therefore", "∴ x is odd", true),
            ("infinity", "goes to ∞", true),
            ("omega", "a 5 Ω resistor", true),
            ("mu", "5 µm wide", true),
            ("ohm", "the word omega", false),
            ("factorial", "n! = n(n-1)(n-2)", true),
            ("factorial", "so 5! = 120", true),
            ("factorial", "that is 5!", false),
            ("factorial", "5!", true),
            ("factorial", "= (n-1)! ways", true),
            ("factorial", r"$\frac{n!}{k!}$", true),
            ("factorial", "Good luck on May 5!", false),
            ("factorial", "Do it (now)!", false),
            ("factorial", "Study!", false),
            ("factorial", "if x != 3", false),
            ("factorial", "vitamin ![pic](a.png)", false),
            ("micrometer", "5 µmol of it", false),
            ("angstrom", "Ångel wrote it", false),
        ] {
            let db = notes(&[("page", text), ("other", "Water boils")]);
            let hits = crate::embed::search(Path::new("/nowhere"), &db, query, None, 8).unwrap();
            assert_eq!(!hits.is_empty(), found, "{query} in {text}");
        }
        let db = notes(&[
            ("sign", "a 5 Ω resistor"),
            ("words", "An ohm is a volt for each ampere"),
        ]);
        assert_eq!(first(&db, "ohm"), "words");
    }

    #[test]
    fn a_zero_for_the_letter_o_finds_the_formula() {
        for (query, text, found) in [
            ("h20", "H₂O is water", true),
            ("h20", "H2O is water", true),
            ("co2", "C02 in the air", true),
            ("c02", "CO₂ in the air", true),
            ("c6h1206", "C₆H₁₂O₆ is sugar", true),
            ("co2", "CO₂ in the air", true),
            ("h2o", "H₂O is water", true),
            ("b12", "the b1z sheet", false),
            ("h20", "H₂S smells", false),
            ("o2", "on 02 May", false),
            ("x0", "the xo sign", false),
        ] {
            let db = notes(&[("page", text), ("other", "Mitosis has phases")]);
            let hits = crate::embed::search(Path::new("/nowhere"), &db, query, None, 8).unwrap();
            assert_eq!(!hits.is_empty(), found, "{query} in {text}");
        }
        // What was typed comes first, on however many pages it is.
        for (query, exact, other) in [
            ("co2", "CO₂ in the air", "C02 in the air"),
            ("c02", "room C02 is upstairs", "CO₂ in the air"),
            ("h2o", "H₂O is water", "H20 is water"),
        ] {
            let more = [1, 2].map(|n| format!("{exact}, and {n}"));
            let db = notes(&[
                ("other", other),
                ("a", exact),
                ("b", &more[0]),
                ("c", &more[1]),
            ]);
            let hits = crate::embed::search(Path::new("/nowhere"), &db, query, None, 8).unwrap();
            let last = hits.last().map(|h| h.notebook.as_str());
            assert_eq!((hits.len(), last), (4, Some("other")), "{query}");
        }
    }

    #[test]
    fn finds_what_something_is_equal_to() {
        for (query, text, other) in [
            ("x = -3", "the root is x = −3", "the root is x = 3"),
            ("p < .05", "so p < 0.05 here", "see p. 05"),
            ("0.5", "a half is .5 here", "0 and 5 people"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_one_thing_over_another_on_one_line() {
        for (query, text, other) in [
            ("pi/2", "an angle of π/2 rad", "pi and 2"),
            ("d2y/dx2", "so d²y/dx² = 3", "dy and dx"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_letters_below_the_line() {
        for (query, text) in [
            ("Ka", "$K_a$ is small"),
            ("Fn-1", "so F_(n−1) = 2"),
            ("Ka", "Kₐ is small"),
            ("Ka", "K<sub>a</sub> is small"),
            ("pKa of water", "the $pK_{a}$ is 15.7"),
            ("Vmax", r"then $V_{\text{max}}$ is reached"),
            ("vmax", "then V_max is reached"),
            ("a_n", "so aₙ converges"),
            ("e^x", "the function eˣ grows"),
            ("x^n", "the power xⁿ"),
        ] {
            row_inside(query, text, true);
        }
        for (query, text) in [
            ("Ka", "Ka is found by the word index"),
            ("Ka", "$K_{ab}$ and pK_a"),
            ("an", "the sequence a_n"),
            ("cat", "c a_t"),
        ] {
            row_inside(query, text, false);
        }
        let db = notes(&[("page", r"so $K_a = 5$"), ("other", "Water boils")]);
        assert_eq!(first(&db, "Ka"), "page");
    }

    fn row_inside(query: &str, text: &str, found: bool) {
        let hits = notes(&[("page", text)]).written_inside(query, None, 8);
        assert_eq!(!hits.unwrap().is_empty(), found, "{query} in {text}");
    }

    #[test]
    fn finds_circles_and_roots_by_the_names_of_their_signs() {
        for (query, text, other) in [
            ("2 pi r", "the edge is 2πr long", "pi day, and an r with 2"),
            ("pi r^2", "the area is πr²", "r² is in the table"),
            ("sqrt 2", "√2 is no fraction", "√3 and 2"),
            ("square root of 2", "√2 is no fraction", "√3 and 2"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_the_power_of_a_function_in_front_of_its_angle() {
        check(&[
            ("sin^2", "so sin²θ is one", true),
            ("sin²", "so sin²θ is one", true),
            ("sin^2", "then sin²x is one", true),
            ("cos^2", "then cos²x is one", true),
            ("log^2", "then log²n steps", true),
            ("tan^-1", "so tan⁻¹x is", true),
            ("sin^2", r"$\sin^2\theta$ is one", true),
            ("cos²", "1 - cos²(x)", true),
            ("x^2", "so x²y is", false),
        ]);
        let inside = |query: &str, text: &str| {
            let hits = notes(&[("page", text)]).written_inside(query, None, 8);
            !hits.unwrap().is_empty()
        };
        assert!(inside("sin^2", "sin²x") && inside("tan^-1", "tan⁻¹x"));
        for other in ["sin²⁰", "sin^20", "sin^20x", "arcsin²x", "cos²x"] {
            assert!(!inside("sin^2", other), "{other}");
        }
    }

    #[test]
    fn finds_a_section_by_its_sign() {
        for (query, text) in [
            ("section 12.3", "see §12.3 for the proof"),
            ("§12.3", "in Section 12.3 of the book"),
        ] {
            let db = notes(&[("other", "section 12 has 3 parts"), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_big_numbers_and_powers_of_ten() {
        for (query, text, other) in [
            ("5 million", "it cost 5,000,000", "5 people, a million"),
            ("$5 million", "it cost $5M", "5 people, a million"),
            ("3x10^8", "c = 3 × 10⁸ m/s", "10^8 people and 3x more"),
            ("10 billion", "about 10bn people", "10 people, a billion"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_an_amount_with_and_without_a_space() {
        for (query, text) in [
            ("5 mmol", "add 5mmol of acid"),
            ("250 kcal", "it gives 250kcal"),
            ("250kcal", "it gives 250 kcal"),
            ("3 GHz", "runs at 3GHz"),
            ("8GB", "8 GB of memory"),
            ("2.5 km", "a run of 2.5km"),
            ("2.5km", "a run of 2.5 km"),
            ("10 μm", "a cell is 10µm wide"),
            ("how far is 5 km?", "about 5km."),
        ] {
            let hits = notes(&[("page", text)]).written_inside(query, None, 8);
            assert!(!hits.unwrap().is_empty(), "{query}");
        }
        for (query, text) in [
            ("5 km", "a run of 1.5 km"),
            ("5 km", "a run of 1.5km"),
            ("5 km", "a run of 2,5 km"),
            ("3 bar", "3 bars"),
            ("5 mmol", "5 mm"),
        ] {
            let hits = notes(&[("page", text)]).written_inside(query, None, 8);
            assert!(hits.unwrap().is_empty(), "{query}: {text}");
        }
    }

    #[test]
    fn finds_a_fraction_in_words() {
        for (query, text, other) in [
            ("2/3", "two thirds here", "2 of 3"),
            ("two thirds", "2/3 here", "thirds of two"),
            ("three-quarters", "it is ¾ full", "three people in quarters"),
            (
                "1/4",
                "a quarter of it",
                "a quarter-final on 1 April, 4 people",
            ),
            ("one half", "it is ½ full", "one person, half asleep"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_a_big_number_with_and_without_commas() {
        check(&[
            ("1000", "about 1,000 joules", true),
            ("1,000", "about 1000 joules", true),
            ("25000", "about 25,000 people", true),
            ("1,000,000", "about 1000000 people", true),
            ("1,000", "about 1,000 joules", true),
            ("1000", "about 1000 joules", true),
            ("1000", "about 11,000 joules", false),
            ("1000", "at 1,0001 there", false),
            ("12", "the point (1,2)", false),
            ("1000", "about 1,000,000 people", false),
            ("1000", "about 2,1,000 joules", false),
            ("1000", "it was 1,000, or more", true),
            ("1,000", "about 10000 joules", false),
            ("1,000", "about 0.1000 joules", false),
            ("how much is 25000?", "It costs 25,000.", true),
            ("10000", "about 10 000 people", true),
            ("10,000", "about 10 000 people", true),
            ("10 000", "about 10000 people", true),
            ("10 000", "about 10,000 people", true),
            ("1 500 000", "about 1\u{202f}500\u{202f}000 people", true),
            ("10000", "from 1 10 000 100 1", false),
            ("2026100", "in 2026 100 people", false),
            ("1200", "marks 1 200 30", false),
        ]);
        assert!(numbers("1,00 12,3456 0,5 1000,5 x1000").is_empty());
    }

    #[test]
    fn finds_a_letter_with_a_prime() {
        for (query, text, other) in [
            ("f'(x)", "then f′(x) = 2x", "then f(x) = x²"),
            ("5' end", "the 5′ end of DNA", "in the end, 5 people"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_a_letter_with_a_sign_on_top() {
        check(&[
            ("x̄", "The mean x̄ of a sample", true),
            ("x̄", r"The mean $\bar{x}$ of a sample", true),
            ("x bar", r"The mean $\bar x$ of a sample", true),
            ("yhat", "The line gives ŷ for every point", true),
            ("ŷ", r"The line gives $\hat{y}$ for every point", true),
            ("theta hat", r"The guess $\hat{\theta}$ is fair", true),
            (r"\hat{m}_t", "Divide m̂t by the root", true),
            ("m̂t", "Divide m̂t by the root", true),
            ("p hat", "Wear a hat", true),
        ]);
        // One of them says more than its letter somewhere else.
        let pages = [
            ("plain", "x is what we look for, and x again"),
            ("mean", r"The mean $\bar{x}$"),
        ];
        assert_eq!(first(&notes(&pages), "x̄"), "mean");
        assert!(topped::asked("a hat, what, forêt, año, crowbar").is_empty());
    }

    #[test]
    fn finds_a_greek_letter_with_what_belongs_to_it() {
        for (query, text, other) in [
            (
                "delta g",
                "ΔG < 0 is spontaneous",
                "the delta of a river, 5 g",
            ),
            ("mu 0", "with μ₀ in it", "mu has 0 friends"),
            ("chi squared", "a χ² test", "chi is energy, squared"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_words_with_signs_around_their_letters() {
        let pages = [
            ("apart", "वि द युत अलग"),
            ("current", "विद्युत धारा का प्रवाह"),
            ("french", "La révolution française"),
            ("rest", "r volution"),
        ];
        assert_eq!(first(&notes(&pages), "विद्युत"), "current");
        // A Mac stores the "é" of a file name as an "e" and its accent.
        assert_eq!(first(&notes(&pages), "re\u{301}volution"), "french");
        assert!(topped::asked("विद्युत").is_empty());
    }

    #[test]
    fn finds_a_greek_letter_however_it_is_written() {
        let row = |pages: &[(&str, &str)], query: &str, notebook: &str| {
            assert_eq!(first(&notes(pages), query), notebook, "{query}");
        };
        row(&[("wave", r"$\lambda = h/p$ for a particle")], "λ", "wave");
        row(
            &[("wave", "E = hν and λ is the wavelength")],
            "lambda",
            "wave",
        );
        row(
            &[("thermo", r"$\Delta G = \Delta H - T\Delta S$")],
            "ΔG",
            "thermo",
        );
        row(
            &[("thermo", "ΔH is negative when heat leaves")],
            "delta H",
            "thermo",
        );
        row(&[("torque", "torque is rFsinθ")], "θ", "torque");
        row(
            &[
                ("blockers", "beta blockers for the heart"),
                ("symbol", "β is an angle"),
            ],
            "beta blockers",
            "blockers",
        );
        row(
            &[
                ("museum", "the museum opens at nine"),
                ("symbol", "μ is a prefix"),
            ],
            "museum",
            "museum",
        );
        for (query, text) in [
            ("σ", r"$\sigma$ is the spread"),
            ("sigma", "ς or σ"),
            ("alpha", "α decay loses two protons"),
            ("π", r"$2\pi r$"),
            ("ω", "omega is the speed of turning"),
            ("epsilon", r"$\varepsilon_0$"),
            ("φ", r"$\varphi = 30$"),
            ("ϕ", "φ = 30"),
            ("5 µm", "a cell is 10 μm wide"),
            ("μ", "a cell is 10 µm wide"),
            ("∆H", "ΔH is negative"),
        ] {
            row(&[("other", "nothing here"), ("page", text)], query, "page");
        }
        for (query, text) in [
            ("mu", r"\multicolumn{2}{c}{Table}"),
            ("pi", "a pipette and an apple pie"),
            ("eta", "the beta test"),
            // Greek words are words.
            ("μ", "Η βιολογία μελετά τη ζωή"),
            ("μίτωση", "a cell is 10 μm wide"),
        ] {
            row(&[("page", text)], query, "");
        }
    }

    #[test]
    fn a_question_finds_the_page_about_its_subject() {
        for (question, right, wrong) in [
            (
                "where does glycolysis take place",
                "Glycolysis: in the cytoplasm, glucose to pyruvate, two steps",
                "The Krebs cycle takes place in the matrix",
            ),
            (
                "what is the function of the golgi apparatus",
                "Golgi: sorts proteins, packs them and sends them on",
                "The function of a ribosome",
            ),
            (
                "what does habeas corpus mean",
                "Habeas corpus: the right to see a judge, from England",
                "What mens rea can mean",
            ),
            (
                "difference between speed and velocity",
                "Velocity has a direction, speed doesn't, as on a map",
                "The difference between mass and weight",
            ),
            (
                "what are the side effects of aspirin",
                "Aspirin: bad for the stomach, and thins the blood",
                "Side effects of ibuprofen",
            ),
        ] {
            let db = notes(&[("wrong", wrong), ("right", right), ("other", "Tides")]);
            assert_eq!(first(&db, question), "right", "{question}");
        }
        // Without the small words of a question, every word was chosen.
        let db = notes(&[
            (
                "equation",
                "Quadratic equation and its roots, drawn with care",
            ),
            ("function", "Quadratic function"),
        ]);
        assert_eq!(first(&db, "quadratic function"), "function");
        assert_eq!(first(&db, "the function"), "function");
    }

    #[test]
    fn a_note_found_by_its_name_shows_what_it_says() {
        let db = notes(&[(
            "Krebs",
            "---\ntags: [bio]\naliases: [TCA]\n---\n\n# In short\nIt runs twice",
        )]);
        let hits = db.named("krebs").unwrap();
        assert_eq!(hits[0].snippet, "# In short\nIt runs twice");
    }

    #[test]
    fn bold_words_are_marked_once() {
        let db = notes(&[(
            "n",
            "The **lipid bilayer** keeps **ions** out, with **pumps**: 2**3",
        )]);
        for (query, excerpt) in [
            (
                "bilayer",
                "The lipid **bilayer** keeps **ions** out, with **pumps**: 2**3",
            ),
            (
                "ions pumps",
                "The **lipid bilayer** keeps **ions** out, with **pumps**: 2**3",
            ),
            (
                "keeps",
                "The **lipid bilayer** **keeps** **ions** out, with **pumps**: 2**3",
            ),
        ] {
            let hits = embed::search(Path::new("/no/model"), &db, query, None, 8).unwrap();
            assert_eq!(hits[0].snippet, excerpt, "{query}");
        }
    }

    #[test]
    fn finds_maths_the_way_it_is_said() {
        for (query, text, other) in [
            ("5 choose 2", "so ⁵C₂ = 10", "choose from 5 cats"),
            ("log base 2", "log₂ 8 = 3", "the base of 2 trees"),
            ("natural log", "ln x is", "a log in natural woods"),
            ("null hypothesis", "H₀: μ = 5", "null and void"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_a_number_with_its_sign() {
        for (query, text, other) in [
            ("negative 5", "the answer is −5", "5 negative people"),
            ("at least 30", "n ≥ 30 for the theorem", "at last 30 people"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_an_ion_however_its_charge_is_written() {
        let row = |pages: &[(&str, &str)], query: &str, notebook: &str| {
            assert_eq!(first(&notes(pages), query), notebook, "{query}");
        };
        row(&[("ions", "Fe³⁺ and Fe²⁺")], "Fe3+", "ions");
        row(&[("brown", r"$Fe^{3+}$ is brown")], "Fe3+", "brown");
        row(&[("blue", r"$Cu^{2+}$ is blue")], "Cu2+", "blue");
        row(&[("bones", r"$\text{Ca}^{2+}$ in bones")], "Ca2+", "bones");
        row(&[("colour", "Al3+ has no colour")], "Al³⁺", "colour");
        row(&[("lower", "Fe²⁺ only")], "Fe3+", "");
        row(&[("area", "x²")], "x2", "");
        row(&[("sulfate", "SO₄²⁻ in rain")], "SO42-", "sulfate");
    }

    /// The + in an equation is no charge.
    #[test]
    fn finds_what_has_a_short_name_with_points() {
        for (query, text, other) in [
            ("united states", "The U.S. entered the war", "states united"),
            ("U.S.", "The United States entered the war", "us and them"),
            ("IMF", "the International Monetary Fund", "money"),
            ("jfk", "John F. Kennedy was shot", "John"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_an_inverse_by_its_other_names() {
        for (query, text, other) in [
            ("arcsin", "sin⁻¹(x) is", "an arc"),
            ("inverse sine", "arcsin x is", "the inverse of a sum"),
            ("a inverse", "A⁻¹ exists", "a universe"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_a_power_with_a_plus_behind_it() {
        for (page, query, found) in [
            ("$x^2+3x$", "x²", true),
            ("$a^2+b^2=c^2$", "a²", true),
            ("x²+3x+2=0", "x^2", true),
            ("solve x² + 3x + 2 = 0", "x²", true),
            ("x²+3", "x2", false),
        ] {
            let name = if found { "n" } else { "" };
            assert_eq!(
                first(&notes(&[("n", page)]), query),
                name,
                "{query} in {page}"
            );
        }
    }

    #[test]
    fn finds_a_chemical_by_its_name() {
        for (query, text) in [
            ("glucose", "C₆H₁₂O₆ is burned"),
            ("sodium", "Na⁺ rushes in"),
            ("oxygen", "then O₂ is bound"),
        ] {
            assert_eq!(first(&notes(&[("page", text)]), query), "page", "{query}");
            // The page with the name comes first.
            let db = notes(&[("page", text), ("named", query)]);
            assert_eq!(first(&db, query), "named", "{query}");
        }
    }

    #[test]
    fn finds_short_names_of_medicine() {
        for (query, text, other) in [
            (
                "blood pressure",
                "BP was 140/90",
                "the pressure of blood oranges",
            ),
            ("htn", "hypertension is common", "a tent"),
            ("hr", "the heart rate rises", "a tent"),
            (
                "kinetic energy",
                "KE = ½mv² grows with speed",
                "kinetic art and energy drinks",
            ),
            (
                "electron transport chain",
                "The ETC pumps protons",
                "an electron, a chain, a transport",
            ),
            ("krebs cycle", "TCA cycle: 2 CO₂ per turn", "a cycle lane"),
            ("hyperglycemia", "High blood sugar", "a tent"),
            ("mse", "the mean squared error", "mice"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_a_power_however_it_is_written() {
        let db = notes(&[
            ("latex", r"One mole is $6.02 \times 10^{23}$ particles"),
            ("plain", "The speed of light is 3 × 10^8 m s^−1"),
            ("small", "Planck: 6.6 × 10⁻³⁴ J s"),
            ("square", "The area is πr²"),
            (
                "table",
                "10 people, 23 chairs, 8 tables, 34 lamps, r and 2, 110^23",
            ),
        ]);
        for (query, notebook) in [
            ("10^23", "latex"),
            ("10²³", "latex"),
            ("10^{23}", "latex"),
            ("10^8", "plain"),
            ("s^-1", "plain"),
            ("10^-34", "small"),
            ("πr^2", "square"),
        ] {
            assert_eq!(first(&db, query), notebook, "{query}");
        }
    }

    #[test]
    fn finds_the_signs_of_programs() {
        for (query, text) in [("!=", "if (a != b)"), ("&& in java", "a && b")] {
            let db = notes(&[("other", "if (a = b)"), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_a_section_of_a_law() {
        for (query, text, other) in [
            (
                "section 7 charter",
                "s. 7 of the Charter protects life",
                "a section of the Charter",
            ),
            (
                "article 5",
                "Art. 5 of the treaty",
                "5 articles of clothing",
            ),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_words_in_text_without_spaces() {
        let db = notes(&[
            (
                "历史",
                "第一次世界大战的原因包括军国主义、同盟体系、帝国主义和民族主义。",
            ),
            (
                "生物",
                "光合成は葉緑体で行われ、光エネルギーを化学エネルギーに変換する。",
            ),
            ("물리", "힘은 질량과 가속도의 곱이다."),
            ("เคมี", "พันธะโคเวเลนต์คือการใช้อิเล็กตรอนร่วมกัน"),
        ]);
        for (query, notebook) in [
            ("帝国主义", "历史"),
            ("第一次世界大战的原因是什么？", "历史"),
            ("葉緑体", "生物"),
            ("가속도", "물리"),
            ("อิเล็กตรอน", "เคมี"),
            ("革命", ""),
        ] {
            assert_eq!(first(&db, query), notebook, "{query}");
        }
        let hit = db.written_inside("帝国主义", None, 1).unwrap().remove(0);
        assert!(hit.snippet.contains("、**帝国主义**和"), "{}", hit.snippet);
    }

    #[test]
    fn finds_kings_by_their_number() {
        for (query, text) in [
            ("henry the eighth", "Henry VIII had six wives"),
            ("henry viii", "Henry the Eighth had six wives"),
        ] {
            let db = notes(&[("other", "Henry was the first of eight"), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_money_by_its_sign_and_its_name() {
        for (query, text, other) in [
            ("100 dollars", "it costs $100 now", "100 people"),
            ("50 euros", "it costs €50 now", "50 people"),
            ("£100", "it costs 100 pounds", "100 people"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_words_with_others_stuck_to_them() {
        let db = notes(&[
            ("תא", "התא הוא יחידת החיים, ובממברנה יש תעלות."),
            ("שדה", "השדה המגנטי פועל על מטען נע"),
            ("خلايا", "الخلية هي الوحدة الأساسية للحياة"),
            ("قلب", "يضخ القَلْبُ الدم إلى الرئتين"),
        ]);
        for (query, notebook) in [
            ("תא", "תא"),
            ("ממברנה", "תא"),
            ("מגנטי", "שדה"),
            ("המטען", "שדה"),
            ("خلية", "خلايا"),
            ("ما هي الحياة؟", "خلايا"),
            ("اساسية", "خلايا"),
            ("قلب", "قلب"),
            ("دم", "قلب"),
            // Only the end of another word, or a part of one.
            ("יים", ""),
            ("طع", ""),
            ("נטי", ""),
        ] {
            assert_eq!(first(&db, query), notebook, "{query}");
        }
        let hit = db.written_inside("ממברנה", None, 1).unwrap().remove(0);
        assert!(hit.snippet.contains("**ובממברנה**"), "{}", hit.snippet);
    }

    #[test]
    fn finds_an_amount_typed_in_words() {
        for (query, text) in [
            ("twenty percent", "20% of the people"),
            ("ninety degrees", "an angle of 90°"),
        ] {
            let db = notes(&[("other", "twenty or ninety people"), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_a_limit_however_it_is_written() {
        for (query, text, other) in [
            (
                "limit as x approaches 0",
                "lim x→0 of f",
                "an approach to 0, a limit, x",
            ),
            (
                "x -> infinity",
                "$\\\\lim_{x \\\\to \\\\infty} f$",
                "x is finite",
            ),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_a_lecture_however_it_is_called() {
        for (search, name, found) in [
            ("lec 5", "Bio/Lecture 5", true),
            ("lec5", "Bio/Lecture 05", true),
            ("L5", "Bio/Lecture 5", true),
            ("lecture 7", "Bio/Lec07", true),
            ("5th lecture", "Bio/Lecture 5", true),
            ("the third chapter", "Hist/Chapter 3", true),
            ("chapter three", "Hist/Ch. 3 - War", true),
            ("chapter iii", "Hist/Chapter 3", true),
            ("chapter 6 thermo", "Phys/Thermo Ch. 6", true),
            ("hw4", "Week 4/Homework 4", true),
            ("problem set 3", "CS/PSet3", true),
            ("pset 3", "CS/Problem Set 3", true),
            ("Kap. 3", "Bio/Kapitel 3", true),
            ("übung 2", "Mathe/Uebung 02", true),
            ("act 3 scene 2", "Lit/Act III Scene 2", true),
            ("october 5", "Bio/2026-10-05 Lecture", true),
            ("5th of october", "Bio/2026-10-05 Lecture", true),
            ("lecture oct 5", "Bio/2026-10-05 Lecture", true),
            ("5 october", "Bio/05.10.2026", true),
            ("october 5", "Bio/10-5-2026", true),
            ("Oct 12, 2026", "Bio/20261012", true),
            ("12 octobre", "Bio/Oct 12", true),
            ("october 5", "Bio/2026-10-15", false),
            ("october 5", "Bio/2026-05-11", false),
            ("october 5", "Bio/Lecture 5", false),
            ("lec 5", "Bio/Lecture 15", false),
            ("chapter 5", "Bio/Lecture 5", false),
            ("lec 5 osmosis", "Bio/Lecture 5", false),
            ("lecture", "Bio/Lec 5", false),
            ("three laws", "Phys/3 laws", false),
        ] {
            assert_eq!(has_words(name, &plain(search)), found, "{search} in {name}");
        }
        let days = [("Bio/05.10.2026", "Lipids"), ("Bio/2026-10-05", "Enzymes")];
        assert_eq!(first(&notes(&days), "2026-10-05"), "Bio/2026-10-05");
        assert_eq!(first(&notes(&days), "05.10.2026"), "Bio/05.10.2026");
        let lectures = [4, 5, 6].map(|n| (format!("Bio/Lecture {n}"), "Osmosis in cells"));
        let lectures = lectures
            .each_ref()
            .map(|(name, text)| (name.as_str(), *text));
        assert_eq!(first(&notes(&lectures), "osmosis lec 5"), "Bio/Lecture 5");
        assert_eq!(first(&notes(&lectures), "lecture five"), "Bio/Lecture 5");
        // Also when others have more of the words on their pages.
        let chapters = [
            ("Hist/Chapter 6", "Chapter 6"),
            ("Phys/Thermo Ch. 6", "Heat"),
        ];
        assert_eq!(
            first(&notes(&chapters), "chapter 6 thermo"),
            "Phys/Thermo Ch. 6"
        );
    }

    #[test]
    fn puts_a_page_about_it_before_one_that_mentions_it() {
        let pages = [
            (
                "transport",
                "# Transport\nThis isn't osmosis. Kidneys use osmosis, and osmosis keeps plants firm.",
            ),
            (
                "osmosis",
                "# Osmosis\nWater moves through a membrane until both sides are equal. This needs no \
                 energy at all from the cell itself.",
            ),
            (
                "practice",
                "# Practice\nUse the chain rule. Chain rule again, with the product rule.",
            ),
            (
                "rules",
                "# Limits\n## Chain rules\nThe derivative of an outer function times the inner one, \
                 whenever one is inside of another.",
            ),
        ];
        let db = notes(&pages);
        assert_eq!(first(&db, "osmosis"), "osmosis");
        assert_eq!(first(&db, "the chain rule"), "rules");
        assert_eq!(first(&db, "kidneys osmosis"), "transport");
    }

    #[test]
    fn puts_words_that_stand_together_first() {
        for (search, apart, page) in [
            (
                "state of the art",
                "The art of a state changes. State, art, state.",
                "The state of the art is old",
            ),
            (
                "price elasticity of demand",
                "demand demand demand price price elasticity",
                "Supply and demand shift. Price elasticity of demand",
            ),
            (
                "#exam",
                "The exam was hard, exam exam",
                "#exam about kidneys",
            ),
        ] {
            let pages = [("apart", apart), ("page", page)];
            assert_eq!(first(&notes(&pages), search), "page", "{search}");
        }
    }

    #[test]
    fn finds_notes_with_a_sharp() {
        for (query, text, other) in [
            (
                "c# minor",
                "a sonata in C♯ minor",
                "a sonata in C minor, minor",
            ),
            (
                "f# major",
                "a sonata in F♯ major",
                "a sonata in F major, major",
            ),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_what_has_a_short_name() {
        for (search, text) in [
            ("ww2", "World War II began in 1939"),
            ("WWII", "The Second World War"),
            ("second world war", "WW2 began in 1939"),
            ("CO2 in plants", "They take in carbon dioxide"),
            ("carbon dioxide", "CO₂ goes in"),
            ("breadth-first search", "BFS uses a queue"),
            ("EU law", "The European Union"),
        ] {
            let pages = [("other", "A war of words, 2 of them"), ("page", text)];
            assert_eq!(first(&notes(&pages), search), "page", "{search} in {text}");
        }
        assert_eq!(
            first(&notes(&[("Hist/World War II", "1939")]), "ww2"),
            "Hist/World War II"
        );
        assert!(short_names::others("un arbre, us and them").is_empty());
    }

    #[test]
    fn finds_a_decade_by_its_other_names() {
        for (query, text, other) in [
            ("50s", "in the 1950s music", "50 people"),
            ("1960s", "in the sixties music", "1960 was"),
            ("the sixties", "in the 1960s music", "sixty people"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn finds_notebooks_by_name() {
        // The way Macs often store an é: an e, and an accent behind it.
        let mac = "Franc\u{327}ais/Re\u{301}volution";
        let db = notes(&[
            (mac, "Les causes"),
            ("Bio/Week 1", "Cells"),
            ("Chem/Week 1", "Bonds"),
            ("Physics/Thermal Physics", "Entropy only goes up"),
        ]);
        assert_eq!(first(&db, "thermal physics"), "Physics/Thermal Physics");
        assert_eq!(first(&db, "révolution"), mac);
        assert_eq!(first(&db, "entropy"), "Physics/Thermal Physics");
        let find = |name: &str| lessons::find_notebook(&db, name);
        for name in [
            "Révolution",
            "revolution",
            "Français/Révolution",
            "Révolution.md",
        ] {
            assert_eq!(find(name).unwrap(), mac, "{name}");
        }
        assert_eq!(find("bio week 1").unwrap(), "Bio/Week 1");
        assert!(
            find("Week 1")
                .unwrap_err()
                .to_string()
                .contains("More than one")
        );
        assert!(find("Week 2").is_err());
        assert!(find(".md").is_err());
    }

    #[test]
    fn a_zero_in_front_of_a_number_does_not_hide_the_notebook() {
        let rows = [
            ("week 3", "Bio/Week 03 Cells", true),
            ("week 03", "Bio/Week 3 Cells", true),
            ("week 3", "Bio/Week3", true),
            ("lecture5", "Bio/Lecture 5", true),
            ("lecture 5", "Bio/lecture_05", true),
            ("chem 101", "CHEM101/Notes", true),
            ("week 3", "Bio/Week 3", true),
            ("week 3", "Bio/Week 13", false),
            ("week 3", "Bio/Week 30", false),
            ("week 10", "Bio/Week 1", false),
            ("b12", "Part B/Chapter 12", false),
        ];
        for (search, notebook, yes) in rows {
            assert_eq!(
                has_words(notebook, &plain(search)),
                yes,
                "{search} {notebook}"
            );
        }
        let only = notes(&[("Bio/Week 03", "Cells")]);
        assert_eq!(
            lessons::find_notebook(&only, "week 3").unwrap(),
            "Bio/Week 03"
        );
        let both = notes(&[("Bio/Week 03", "Cells"), ("Bio/Week 3", "Also cells")]);
        assert_eq!(
            lessons::find_notebook(&both, "week 3").unwrap(),
            "Bio/Week 3"
        );
    }

    #[test]
    fn finds_areas_and_percent() {
        for (query, text, other) in [
            ("5 square meters", "a room of 5 m²", "5 meters in a square"),
            (
                "10 cubic centimeters",
                "a cube of 10 cm³",
                "cubic rooms, 10 of them",
            ),
            ("20 percent", "rose by 20 per cent", "20 people, percent"),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn a_question_or_theorem_is_found_by_its_short_name() {
        let pages = [
            ("exam", "Question 3. Name the parts of a cell"),
            ("other", "Question 5. Name 3 cells"),
            ("algebra", "Theorem 2.1. Every group"),
            ("later", "Theorem 2.4, on page 1"),
            ("picture", "Look at Figure 4"),
        ];
        let db = notes(&pages);
        for (query, notebook) in [
            ("q3", "exam"),
            ("question 3", "exam"),
            ("thm 2.1", "algebra"),
            ("theorem 2.1", "algebra"),
            ("fig 4", "picture"),
            ("fig. 4", "picture"),
        ] {
            assert_eq!(first(&db, query), notebook, "{query}");
        }
    }

    #[test]
    fn finds_an_amount_with_or_without_a_space() {
        let row = |pages: &[(&str, &str)], query: &str, notebook: &str| {
            assert_eq!(first(&notes(pages), query), notebook, "{query}");
        };
        row(&[("east", "ran 10 km east")], "10km", "east");
        row(&[("east", "ran 10km east")], "10 km", "east");
        row(&[("mass", "a 5 kg mass")], "5kg", "mass");
        row(&[("mass", "a 5kg mass")], "5 kg", "mass");
        row(&[("heat", "heated to 300 K")], "300K", "heat");
        row(&[("acid", "add 25mL of acid")], "25 mL", "acid");
        row(&[("same", "ran 10km east")], "10km", "same");
        row(&[("cell", "is 10 μm wide")], "10um", "cell");
        row(&[("cell", "is 10um wide")], "10 μm", "cell");
        row(&[("cell", "is 10 \u{b5}m wide")], "10um", "cell");
        row(&[("part", "of 4 kΩ")], "4kohm", "part");
        row(&[("part", "of 4 kohms")], "4 k\u{2126}", "part");
        row(&[("part", "of 4 kΩ")], "4k ohm", "part");
        row(&[("part", "of 4 kΩ")], "4 k ohm", "part");
        row(&[("part", "of 4k ohm")], "4 kΩ", "part");
        row(&[("part", "of 4 kΩ")], "4 kilohms", "part");
        row(&[("east", "ran 10 km east")], "10 kilometres", "east");
        row(&[("east", "ran 10 kilometers east")], "10km", "east");
        row(&[("battery", "a 9 V battery")], "9 volts", "battery");
        row(&[("push", "a push of 20 N")], "20 newtons", "push");
        row(&[("cell", "is 10 μm wide")], "10 micrometers", "cell");
        row(&[("wait", "for 30 s")], "30 seconds", "wait");
        row(&[("cold", "at 300 K")], "300 kelvin", "cold");
        assert_eq!((amount_of("3newton"), amount_of("1second")), (None, None));
        row(&[("lamp", "it takes 5 A")], "5 amps", "lamp");
        row(&[("chip", "it takes 20 mA")], "20 milliamps", "chip");
        row(&[("part", "of 10 nF")], "10 nanofarads", "part");
        row(&[("food", "has 250 kcal")], "250 kilocalories", "food");
        row(&[("disk", "of 8 GB")], "8 gigabytes", "disk");
        row(&[("turn", "by 30° left")], "30 degrees", "turn");
        row(
            &[("fall", "at 9.8 m/s²")],
            "9.8 meters per second squared",
            "fall",
        );
        row(&[("longer", "ran 110 km")], "10km", "");
        row(&[("moles", "ran 10 kmol")], "10km", "");
        row(&[("bigger", "a 15kg mass")], "5 kg", "");
        row(&[("question", "5a is a question")], "5 a", "");
    }

    #[test]
    fn a_number_beside_a_word_is_found_however_it_is_written() {
        for (query, text, other) in [
            (
                "2nd law",
                "Newton's second law says",
                "The first law is about the law",
            ),
            (
                "19th century",
                "in the nineteenth century",
                "in the 18th century, a long century",
            ),
            (
                "photosystem 2",
                "Photosystem II splits water",
                "photosystem I is one photosystem",
            ),
            (
                "type II error",
                "a type 2 error",
                "a type I error is a type of error",
            ),
            (
                "three stages",
                "There are 3 stages",
                "the stages of grief and stages",
            ),
        ] {
            let db = notes(&[("other", other), ("page", text)]);
            assert_eq!(first(&db, query), "page", "{query}");
        }
    }

    #[test]
    fn on_cores_keeps_the_order() {
        for many in [0, 1, 31, 32, 33, 512, 1000] {
            let all: Vec<usize> = (0..many).collect();
            assert_eq!(on_cores(&all, <[usize]>::to_vec).concat(), all);
        }
    }

    #[test]
    fn finds_a_page_behind_many_others() -> Result<()> {
        let names: Vec<String> = (0..AT_ONCE * 2).map(|i| format!("Notes/{i}")).collect();
        let mut pages: Vec<_> = names.iter().map(|n| (n.as_str(), "nothing")).collect();
        let last = names.len() - 1;
        pages[last].1 = "The osmotic pressure is 5 kg";
        let db = notes(&pages);
        let hits = db.written_inside("5kg", None, 5)?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].notebook, names[last]);
        assert!(db.with_close_words("osmotci")?.ends_with(" osmotic"));
        assert!(db.with_close_words("nothign")?.ends_with(" nothing"));
        Ok(())
    }
}
