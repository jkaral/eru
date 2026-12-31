//! Big and small numbers, however they are written: "5 million", "5,000,000" and "$5M", "3x10^8",
//! 3 × 10⁸ and "3e8".

use super::amounts::{is_inside, skip};

/// What a word or a letter behind a number makes of it. Letters count only next to money, or
/// right behind the number: "5 M" is a concentration, and "5 m" a length.
const WORDS: [(&str, i32); 10] = [
    ("thousand", 3),
    ("million", 6),
    ("millions", 6),
    ("mio", 6),
    ("mn", 6),
    ("billion", 9),
    ("billions", 9),
    ("bn", 9),
    ("trillion", 12),
    ("tn", 12),
];
const LETTERS: [(&str, i32); 3] = [("k", 3), ("m", 6), ("b", 9)];

/// A number as its digits without the zeros around them, and what power of ten the last one is.
#[derive(Debug, PartialEq)]
pub struct Magnitude {
    digits: String,
    power: i32,
    /// Typed out, like "5,000,000". Pages with the same are found in other ways.
    is_plain: bool,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Magnitude> {
    let round = |m: &Magnitude| !m.is_plain || m.power >= 3;
    all(query).map(|(_, _, m)| m).filter(round).collect()
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Magnitude) -> Option<(usize, usize)> {
    let same = |m: &Magnitude| {
        m.digits == asked.digits && m.power == asked.power && !(m.is_plain && asked.is_plain)
    };
    let found = all(text).find(|(_, _, m)| same(m));
    found.map(|(from, to, _)| (from, to))
}

fn all(text: &str) -> impl Iterator<Item = (usize, usize, Magnitude)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let from = at + text[at..].find(|c: char| c.is_ascii_digit())?;
            let (long, digits, power) = number(&text[from..]);
            at = from + long;
            if is_inside(&text[..from]) {
                continue;
            }
            let is_money = text[..from].trim_end().ends_with(['$', '€', '£', '¥']);
            let scale = scale(&text[at..], is_money);
            let (to, more) = scale.map_or((at, 0), |(rest, more)| (text.len() - rest.len(), more));
            at = to;
            // In "x2" and "5th" it is part of a name.
            if scale.is_none() && text[to..].starts_with(char::is_alphabetic) {
                continue;
            }
            let short = digits.trim_end_matches('0');
            if short.is_empty() {
                continue;
            }
            let zeros = (digits.len() - short.len()) as i32;
            let magnitude = Magnitude {
                digits: short.into(),
                power: power + zeros + more,
                is_plain: scale.is_none(),
            };
            return Some((from, to, magnitude));
        }
    })
}

/// A number at the start of a text: how long it is, its digits, and the power of the last one.
fn number(text: &str) -> (usize, String, i32) {
    let digits_of = |t: &str| t.bytes().take_while(u8::is_ascii_digit).count();
    let mut end = digits_of(text);
    let mut digits = text[..end].to_string();
    // "5,000,000"
    let mut is_grouped = false;
    if end <= 3 {
        while text[end..].starts_with(',') && digits_of(&text[end + 1..]) == 3 {
            digits += &text[end + 1..end + 4];
            end += 4;
            is_grouped = true;
        }
    }
    let mut power = 0;
    let sign = if is_grouped { &['.'][..] } else { &['.', ','] };
    let after = digits_of(text[end..].strip_prefix(sign).unwrap_or(""));
    if after > 0 {
        digits += &text[end + 1..end + 1 + after];
        end += 1 + after;
        power = -(after as i32);
    }
    (end, digits.trim_start_matches('0').to_string(), power)
}

/// The "million" or "× 10⁸" at the start of a text: the rest of the text, and the power of ten.
fn scale(text: &str, is_money: bool) -> Option<(&str, i32)> {
    let end = |rest: &str| !rest.starts_with(|c: char| c.is_alphanumeric());
    let after = skip(text);
    let word = after
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(after.len());
    let (word, rest) = after.split_at(word);
    if end(rest) {
        let same = |(name, _): &&(&str, i32)| name.eq_ignore_ascii_case(word);
        if let Some((_, power)) = WORDS.iter().find(same) {
            return Some((rest, *power));
        }
        let is_close = after.len() == text.len();
        if let Some((name, power)) = LETTERS.iter().find(same)
            && is_close
            && (is_money || *name == "k")
        {
            return Some((rest, *power));
        }
    }
    // "3e8" and "1.6E-19"
    if let Some(rest) = text.strip_prefix(['e', 'E'])
        && let Some((power, rest)) = whole(rest)
        && end(rest)
    {
        return Some((rest, power));
    }
    let times = ["×", "x", "X", "*", "·", "⋅", "\\times", "\\cdot"];
    let ten = times.iter().find_map(|sign| after.strip_prefix(sign));
    let power = skip(ten.unwrap_or(after)).strip_prefix("10")?;
    // skip() takes the \cdot away.
    if ten.is_none() && !text[..text.len() - after.len()].contains("\\cdot") {
        return None;
    }
    let raised = ["^{", "^(", "^", "**", "<sup>"];
    if let Some(power) = raised.iter().find_map(|sign| power.strip_prefix(sign)) {
        let (power, rest) = whole(power.trim_start())?;
        let ends = ["}", ")", "</sup>"].iter();
        return Some((
            ends.into_iter()
                .find_map(|e| rest.strip_prefix(e))
                .unwrap_or(rest),
            power,
        ));
    }
    small(power)
}

/// "8", "-19" and "−19"
fn whole(text: &str) -> Option<(i32, &str)> {
    let digits = text.strip_prefix(['-', '−', '–']);
    let is_below = digits.is_some();
    let digits = digits.unwrap_or(text.strip_prefix('+').unwrap_or(text));
    let end = digits.bytes().take_while(u8::is_ascii_digit).count();
    let power: i32 = digits.get(..end)?.parse().ok().filter(|p| *p < 400)?;
    Some((if is_below { -power } else { power }, &digits[end..]))
}

/// "⁸" and "⁻¹⁹"
fn small(text: &str) -> Option<(&str, i32)> {
    let digits = text.strip_prefix('⁻').unwrap_or(text);
    let mut power = 0;
    let mut rest = digits;
    while let Some(c) = rest.chars().next()
        && let Some(digit) = "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|d| d == c)
    {
        power = (power * 10 + digit as i32).min(400);
        rest = &rest[c.len_utf8()..];
    }
    let is_below = digits.len() < text.len();
    (rest.len() < digits.len()).then_some((rest, if is_below { -power } else { power }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_number_is_found_however_it_is_written() {
        for (query, text, yes) in [
            ("5 million", "it cost 5,000,000", true),
            ("5 million", "it cost 5000000.", true),
            ("5 million", "it cost $5M", true),
            ("$5M", "it cost 5 million", true),
            ("5,000,000", "it cost 5 million", true),
            ("1.5 million", "it cost 1,500,000", true),
            ("1,500,000", "it cost $1.5m", true),
            ("10 billion", "about 10bn people", true),
            ("10k", "about 10,000 people", true),
            ("5 million", "a 5 M acid, 5 m long, 5M", false),
            ("5 million", "5 people, a million", false),
            ("5 million", "15,000,000 and 5,000,000,000", false),
            ("3x10^8", "c = 3 × 10⁸ m/s", true),
            ("3*10^8", "c = 3 x 10^8 m/s", true),
            ("3e8", "c = 3.0 × 10⁸ m/s", true),
            ("3 × 10⁸", r"$c = 3 \times 10^{8}$", true),
            ("3x10^8", r"$c = 3 \cdot 10^8$", true),
            ("3x10^8", "c = 300,000,000", true),
            ("3x10^8", "3 × 10⁻⁸ and 3 × 10⁹, 3x + 10^8", false),
            ("1.6x10^-19", "e = 1.6 × 10⁻¹⁹ C", true),
            ("1.6e-19", "e = 1.6 × 10<sup>-19</sup> C", true),
            ("6.02x10^23", r"$6.02\times10^{23}$", true),
        ] {
            let found = asked(query).iter().any(|a| find(text, a).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in [
            "1984", "5", "x2", "3.14", "", "0", "000", "é", "3e", "10^", "2 10",
        ] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = r"é $3 \times 10^{8}$";
        let (from, to) = find(text, &asked("3e8")[0]).unwrap();
        assert_eq!(&text[from..to], r"3 \times 10^{8}");
    }
}
