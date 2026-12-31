//! "pi r^2" and πr², "sqrt 2" and √2: what stands behind π and under a root, which people type
//! with the name of the sign and any spaces between.

use super::amounts::skip;

#[derive(Debug, PartialEq)]
pub enum Term {
    /// "2πr²": the number in front, the letter and its power. Any of them can be missing, but not all.
    Pi {
        number: String,
        letter: Option<char>,
        power: Option<char>,
    },
    /// What is under the root: "2", "x" or "3x".
    Root(String),
}

const PI: [&str; 4] = ["\\pi", "π", "𝜋", "pi"];
const ROOTS: [&str; 6] = [
    "square root of",
    "square root",
    "\\sqrt",
    "sqrt",
    "√",
    "root",
];

/// Those of a search.
pub fn asked(query: &str) -> Vec<Term> {
    let query = query.to_lowercase();
    let mut out: Vec<Term> = pis(&query).map(|(.., term)| term).collect();
    let mut at = 0;
    while let Some((_, to, term)) = root(&query, at) {
        out.push(term);
        at = to;
    }
    out
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Term) -> Option<(usize, usize)> {
    let place = |(from, to, _): (usize, usize, Term)| (from, to);
    if matches!(asked, Term::Pi { .. }) {
        return pis(text).find(|(.., term)| term == asked).map(place);
    }
    let mut at = 0;
    while let Some(found) = root(text, at) {
        if found.2 == *asked {
            return Some(place(found));
        }
        at = found.1;
    }
    None
}

fn pis(text: &str) -> impl Iterator<Item = (usize, usize, Term)> {
    let places = PI.iter().flat_map(|sign| {
        let places = text.match_indices(sign);
        places.map(move |(at, _)| (at, at + sign.len(), *sign))
    });
    places.filter_map(|(at, end, sign)| {
        let is_word = sign.ends_with('i');
        let before = &text[..at];
        // "Spin", "api", and the "pi" that belongs to "\pi".
        let joined = |c: char| c.is_alphabetic() || c == '\\';
        if is_word && before.ends_with(joined) {
            return None;
        }
        let behind = &text[end..];
        // "Pie", but "pir^2" is typed for πr².
        let glued = behind.starts_with(char::is_alphabetic);
        let rest = skip(behind.trim_start_matches([' ', '*']));
        let letter = rest.chars().next().filter(char::is_ascii_alphabetic);
        let letter = letter.filter(|l| !rest[l.len_utf8()..].starts_with(char::is_alphabetic));
        let rest = &rest[letter.map_or(0, char::len_utf8)..];
        let power = letter.and_then(|_| power(rest));
        if glued && is_word && power.is_none() {
            return None;
        }
        let end = match (letter, power) {
            (_, Some((_, rest))) => text.len() - rest.len(),
            (Some(_), None) => text.len() - rest.len(),
            _ => end,
        };
        let front = before.trim_end_matches([' ', '*', '{', '$', '\\', ',']);
        let digits = front.trim_end_matches(|c: char| c.is_ascii_digit());
        let is_part =
            digits.ends_with(['.', ',', '/', '^']) || digits.ends_with(char::is_alphabetic);
        let number = match is_part {
            true => "",
            false => &front[digits.len()..],
        };
        // "π" alone is a Greek letter like any other.
        if number.is_empty() && letter.is_none() {
            return None;
        }
        let from = match number {
            "" => at,
            _ => digits.len(),
        };
        let term = Term::Pi {
            number: number.into(),
            letter,
            power: power.map(|(power, _)| power),
        };
        Some((from, end, term))
    })
}

/// The one digit or letter of a power, and the rest of the text.
fn power(text: &str) -> Option<(char, &str)> {
    let text = text.strip_prefix('}').unwrap_or(text);
    for (sign, digit) in [('²', '2'), ('³', '3'), ('⁴', '4')] {
        if let Some(rest) = text.strip_prefix(sign) {
            return Some((digit, rest));
        }
    }
    for (name, digit) in [(" squared", '2'), (" cubed", '3')] {
        if let Some(rest) = text.strip_prefix(name) {
            return Some((digit, rest));
        }
    }
    let raised = text
        .strip_prefix('^')
        .or_else(|| text.strip_prefix("<sup>"));
    let rest = raised.unwrap_or(text);
    let rest = rest.strip_prefix('{').unwrap_or(rest);
    let digit = rest.chars().next().filter(char::is_ascii_digit)?;
    let rest = &rest[1..];
    let ends = ["}", "</sup>"];
    let rest = ends
        .iter()
        .find_map(|e| rest.strip_prefix(e))
        .unwrap_or(rest);
    Some((digit, rest))
}

/// The next root from this place on.
fn root(text: &str, from: usize) -> Option<(usize, usize, Term)> {
    let mut from = from;
    loop {
        let places = ROOTS.iter();
        let places = places.filter_map(|sign| Some((from + text[from..].find(sign)?, *sign)));
        let (at, sign) = places.min_by_key(|(at, sign)| (*at, usize::MAX - sign.len()))?;
        from = at + sign.len();
        let is_word = sign.starts_with(char::is_alphabetic);
        if is_word && text[..at].ends_with(|c: char| c.is_alphabetic() || c == '\\') {
            continue;
        }
        let rest = text[from..].trim_start_matches([' ', '{', '(', '\u{a0}']);
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let letter = rest[digits..]
            .chars()
            .next()
            .filter(char::is_ascii_alphabetic);
        let end = digits + letter.map_or(0, char::len_utf8);
        let goes_on = |c: char| c.is_alphanumeric() || "^²³".contains(c);
        // "Root cause", "√(x + 1)" and "√2.5"
        let after = &rest[end..];
        let is_open = text[from..].trim_start().starts_with(['{', '(']);
        let is_whole = !is_open || after.trim_start().starts_with(['}', ')']);
        let is_point =
            after.starts_with('.') && after[1..].starts_with(|c: char| c.is_ascii_digit());
        if end == 0 || after.starts_with(goes_on) || !is_whole || is_point {
            continue;
        }
        // "The square root a": only a number for a root that is a word.
        if is_word && !is_open && digits == 0 && sign != "sqrt" && !sign.ends_with("of") {
            continue;
        }
        let to = text.len() - after.len();
        return Some((at, to, Term::Root(rest[..end].to_lowercase())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pi_and_roots_are_found_by_their_names() {
        for (query, text, yes) in [
            ("2 pi r", "the edge is 2πr long", true),
            ("2πr", "the edge is 2 π r long", true),
            ("2 pi r", r"$C = 2\pi r$", true),
            ("pi r^2", "the area is πr²", true),
            ("pi r squared", "the area is πr²", true),
            ("pir^2", r"$A = \pi r^2$", true),
            ("πr²", r"$A = \pi r^{2}$", true),
            ("pi*r^2", "area = pi * r^2", true),
            ("2 pi", "from 0 to 2π", true),
            ("2pi", r"from 0 to $2\pi$", true),
            ("pi r^2", "2πr, and πr³", false),
            ("2 pi r", "πr and 12πr", false),
            ("2 pi", "2 pies, 2 spins", false),
            ("sqrt 2", "√2 is no fraction", true),
            ("sqrt(2)", r"$\sqrt{2}$ is", true),
            ("square root of 2", "√2 is", true),
            ("square root of 2", r"$\sqrt 2$ is", true),
            ("root 3", "so √3 is", true),
            ("√2", "the square root of 2", true),
            ("sqrt(x)", "so √x is", true),
            ("sqrt 2", "√20, √2.5, √(2+x), √3", false),
            ("root a", "the root a", false),
        ] {
            let found = asked(query).iter().any(|a| find(text, a).is_some());
            assert_eq!(found, yes, "{query} in {text}: {:?}", asked(query));
        }
        for words in [
            "pi",
            "pie",
            "root cause",
            "the square root",
            "√",
            "é",
            "",
            "pi day",
            "api 2",
        ] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = r"é $2\pi r^{2}$";
        let (from, to) = find(text, &asked("2 pi r^2")[0]).unwrap();
        assert_eq!(&text[from..to], r"2\pi r^{2}");
    }
}
