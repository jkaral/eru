//! Numbers next to a word, however they are written: "2nd law" and "second law", "3 stages" and
//! "three stages", "photosystem 2" and "Photosystem II".

use super::db::is_common;
use super::places::{self, NUMBERS};
use super::{is_unit, isotopes, labels, plain};

const ENDS: [&str; 4] = ["st", "nd", "rd", "th"];
/// What can stand between a word and its number: "pH = 7", "iron(III)", "two-stage".
const BETWEEN: [char; 10] = [' ', '\u{a0}', '-', '‑', '(', '=', ':', '*', '_', '~'];

/// A word and the number in front of it or behind it.
#[derive(Debug, PartialEq)]
pub struct Counted {
    word: String,
    number: u32,
    is_order: bool,
    is_behind: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Number {
    number: u32,
    /// "2nd" and "second"
    is_order: bool,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Counted> {
    let mut out = vec![];
    let mut before = "";
    let mut at = 0;
    while let Some((from, to)) = next_token(query, at) {
        let token = &query[from..to];
        at = to;
        let number = number_of(token, true);
        if let Some(Number { number, is_order }) = number {
            let mut add = |word: &str, is_behind: bool| {
                let is_word = word.chars().count() >= 2 && word.chars().all(char::is_alphabetic);
                // Those have rules of their own.
                let short = word.to_lowercase();
                let is_name = places::is_name(&short) || labels::is_name(&short) || is_unit(&short);
                let is_name = is_name || is_behind && isotopes::is_one(&short, number);
                if is_word && !is_name && !is_common(word) && number_of(word, true).is_none() {
                    out.push(Counted {
                        word: one(&plain(word)).to_string(),
                        number,
                        is_order: is_order && !is_behind,
                        is_behind,
                    });
                }
            };
            if let Some((a, b)) = next_token(query, to)
                && is_gap(&query[to..a], false)
            {
                add(&query[a..b], false);
            }
            if !is_order && is_gap(&query[from - gap(query, from)..from], true) {
                add(before, true);
            }
            // "Henry the Eighth" is Henry VIII.
            if is_order && let Some(name) = named(query, from) {
                add(name, true);
            }
        }
        before = token;
    }
    out
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Counted) -> Option<(usize, usize)> {
    let mut letters = asked.word.chars();
    let first = letters.next()?;
    let rest = letters.as_str();
    let capital: String = first.to_uppercase().collect();
    let forms = [
        asked.word.clone(),
        format!("{capital}{rest}"),
        asked.word.to_uppercase(),
        // "pH"
        format!("{first}{}", rest.to_uppercase()),
    ];
    let wanted = Number {
        number: asked.number,
        is_order: asked.is_order,
    };
    forms.iter().find_map(|form| {
        text.match_indices(form.as_str()).find_map(|(from, _)| {
            let to = from + form.len();
            let rest = &text[to..];
            let to = to + usize::from(rest.starts_with(['s', 'S']) && !form.ends_with(['s', 'S']));
            if text[..from].ends_with(char::is_alphabetic)
                || text[to..].starts_with(char::is_alphabetic)
            {
                return None;
            }
            if asked.is_behind {
                let (a, b) = next_token(text, to)?;
                let the = text[a..b].eq_ignore_ascii_case("the");
                let number = |(c, d)| Some((d, number_of(&text[c..d], false)?));
                let order = next_token(text, b).filter(|(c, _)| the && *c == b + 1);
                if let Some((end, order)) = order.and_then(number)
                    && order.is_order
                    && order.number == asked.number
                    && text[a..].starts_with('t')
                    && a == to + 1
                    && form.starts_with(char::is_uppercase)
                {
                    return Some((from, end));
                }
                let fits = is_gap(&text[to..a], true) && number_of(&text[a..b], false)? == wanted;
                // "Type 2.5" and "chapter 2:1" go on.
                return (fits && !goes_on(&text[b..])).then_some((from, b));
            }
            let end = from - gap(text, from);
            let start = token_before(text, end)?;
            let fits = is_gap(&text[end..from], false)
                && number_of(&text[start..end], false)? == wanted
                && !text[..start].ends_with(['.', ',', '-', '/', '−']);
            fits.then_some((start, to))
        })
    })
}

fn goes_on(rest: &str) -> bool {
    let after = rest.strip_prefix(['.', ',', '/', ':']);
    after.is_some_and(|after| after.starts_with(|c: char| c.is_ascii_digit()))
}

fn one(word: &str) -> &str {
    match word.strip_suffix('s') {
        Some(one) if one.len() >= 3 && !one.ends_with('s') => one,
        _ => word,
    }
}

fn is_gap(between: &str, is_behind: bool) -> bool {
    let fits = |c: char| match is_behind {
        true => BETWEEN.contains(&c),
        false => " \u{a0}-‑".contains(c),
    };
    between.chars().count() <= 4 && between.chars().all(fits)
}

/// How long what stands between two words is, in front of this place.
fn gap(text: &str, at: usize) -> usize {
    at - text[..at].trim_end_matches(BETWEEN).len()
}

/// "Henry" of "henry the eighth", whose number starts at this place.
fn named(text: &str, number: usize) -> Option<&str> {
    let before = text[..number].strip_suffix(" the ")?;
    let start = token_before(before, before.len())?;
    Some(&before[start..])
}

/// The next word, or number with its ending. "pH7" is a word and a number, "x2y" is neither.
fn next_token(text: &str, at: usize) -> Option<(usize, usize)> {
    let from = at + text[at..].find(|c: char| c.is_alphabetic() || c.is_ascii_digit())?;
    let rest = &text[from..];
    let is_digit = |c: char| c.is_ascii_digit();
    let digits = rest.len() - rest.trim_start_matches(is_digit).len();
    let letters = &rest[digits..];
    let word = letters.find(|c: char| !c.is_alphabetic());
    let word = word.unwrap_or(letters.len());
    if digits == 0 {
        return Some((from, from + word));
    }
    // "2nd", but "3a" is no number.
    Some((from, from + digits + word))
}

/// Where the word or number that ends here starts.
fn token_before(text: &str, end: usize) -> Option<usize> {
    let start = text[..end].trim_end_matches(char::is_alphanumeric).len();
    (start < end).then_some(start)
}

/// The number that a word says. On a page, a Roman number has capitals. In a search it needs them
/// only when it is one letter.
fn number_of(token: &str, is_typed: bool) -> Option<Number> {
    let number = |number, is_order| Some(Number { number, is_order });
    if token.starts_with(|c: char| c.is_ascii_digit()) {
        let end = token.trim_start_matches(|c: char| c.is_ascii_digit());
        let digits = &token[..token.len() - end.len()];
        let digits = digits.parse().ok().filter(|n| (1..=100).contains(n))?;
        let is_order = ENDS.iter().any(|e| end.eq_ignore_ascii_case(e));
        return if end.is_empty() || is_order {
            number(digits, is_order)
        } else {
            None
        };
    }
    if token.len() > 11 || !token.is_ascii() {
        return None;
    }
    for (n, (many, order, _)) in (1..).zip(NUMBERS) {
        if token.eq_ignore_ascii_case(many) || token.eq_ignore_ascii_case(order) {
            return number(n, token.eq_ignore_ascii_case(order));
        }
    }
    if token.len() == 1 && !["I", "V", "X"].contains(&token) {
        return None;
    }
    if is_typed {
        return number(roman(&token.to_ascii_uppercase())?, false);
    }
    number(roman(token)?, false)
}

/// "XIV" as 14, up to 39.
fn roman(token: &str) -> Option<u32> {
    let end = token.trim_start_matches('X');
    let tens = token.len() - end.len();
    let ones = ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX"];
    let ones = ones.iter().position(|o| *o == end)?;
    (tens <= 3 && !token.is_empty()).then_some((tens * 10 + ones) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_next_to_a_word_is_found_however_it_is_written() {
        for (query, text, yes) in [
            ("2nd law", "Newton's second law says", true),
            ("second law", "the 2nd Law of heat", true),
            ("second law", "the first law, a second time", false),
            ("19th century", "in the Nineteenth Century", true),
            ("nineteenth century", "in 19th-century Britain", true),
            ("1st amendment", "The First Amendment", true),
            ("3 stages", "it has three stages", true),
            ("three stages", "a 3-stage process", true),
            ("3 stages", "it has 13 stages, 1.3 stages", false),
            ("photosystem 2", "Photosystem II splits", true),
            ("photosystem II", "photosystem 2 splits", true),
            ("photosystem ii", "PHOTOSYSTEM II splits", true),
            ("photosystem 2", "photosystem I, photosystem III", false),
            ("type 2 diabetes", "**Type II** diabetes", true),
            ("type 1", "Type I diabetes", true),
            ("louis 14", "Louis XIV built", true),
            ("louis XIV", "Louis XVI lost", false),
            ("henry the eighth", "Henry VIII had six wives", true),
            ("henry the 8th", "Henry VIII had six wives", true),
            ("henry VIII", "Henry the Eighth had six", true),
            ("henry the eighth", "Henry VII had one", false),
            ("read 2", "Read one the second time", false),
            ("ph 7", "water has pH7", true),
            ("ph 7", "water has pH = 7.", true),
            ("ph 7", "water has pH 7.4", false),
            ("iron 3", "iron(III) oxide", true),
            ("iron(iii)", "iron 3", true),
            ("type 2", "I type i twice", false),
            ("type 2", "é prototype 2", false),
        ] {
            let found = asked(query).iter().any(|c| find(text, c).is_some());
            assert_eq!(found, yes, "{query} in {text}: {:?}", asked(query));
        }
        for words in [
            "the 3 of us",
            "in 1984",
            "law",
            "3",
            "é",
            "",
            "one two",
            "x 2",
        ] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é the second laws of";
        let (from, to) = find(text, &asked("2nd law")[0]).unwrap();
        assert_eq!(&text[from..to], "second laws");
    }
}
