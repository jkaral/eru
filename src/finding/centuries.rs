//! "The 1800s", "the 19th century", "the nineteenth century" and "19th c." are the same years.

use super::places::NUMBERS;

const WORDS: [&str; 3] = ["century", "centuries", "cent"];

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Century {
    /// 19 for the 1800s.
    number: u32,
    is_before_christ: bool,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Century> {
    let mut out: Vec<Century> = vec![];
    for (.., century) in all(query) {
        if !out.contains(&century) {
            out.push(century);
        }
    }
    out
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Century) -> Option<(usize, usize)> {
    let mut found = all(text).into_iter();
    found
        .find(|(.., c)| c == asked)
        .map(|(from, to, _)| (from, to))
}

fn all(text: &str) -> Vec<(usize, usize, Century)> {
    let mut out = vec![];
    // "1800s", "1800's"
    for (at, _) in text.match_indices("00") {
        let start = text[..at]
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .len();
        let rest = &text[at + 2..];
        let end = ["s", "'s", "’s"].iter().find_map(|e| rest.strip_prefix(e));
        let Some(end) = end.filter(|e| !e.starts_with(char::is_alphanumeric)) else {
            continue;
        };
        let is_apart =
            !text[..start].ends_with(|c: char| c.is_alphanumeric() || ".,-$".contains(c));
        if let Ok(before @ 10..=20) = text[start..at].parse::<u32>()
            && is_apart
        {
            let century = Century {
                number: before + 1,
                is_before_christ: false,
            };
            out.push((start, text.len() - end.len(), century));
        }
    }
    // "19th century", "nineteenth-century", "19th c."
    let lower = text.to_ascii_lowercase();
    for (at, _) in lower.match_indices('c') {
        let rest = &lower[at..];
        let word = &rest[..rest.len() - rest.trim_start_matches(char::is_alphabetic).len()];
        let before = lower[..at].trim_end_matches([' ', '\u{a0}', '-', '‑']);
        if before.len() == at || !(word == "c" || WORDS.contains(&word)) {
            continue;
        }
        let from = before.trim_end_matches(char::is_alphanumeric).len();
        let order = &before[from..];
        let digits = order.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let ends = ["st", "nd", "rd", "th"].contains(&&order[digits.len()..]);
        let (from, number) = if ends && !digits.is_empty() {
            (from, digits.parse().ok())
        } else if word == "c" {
            continue;
        } else {
            in_words(before, from)
        };
        let Some(number @ 1..=21) = number else {
            continue;
        };
        let end = at + word.len();
        let end = end + usize::from(word.len() < 5 && lower[end..].starts_with('.'));
        let after = lower[end..].trim_start_matches([' ', '\u{a0}']);
        let is_before_christ = ["bc", "b.c"].iter().any(|bc| {
            after.strip_prefix(bc).is_some_and(|rest| {
                let rest = rest.strip_prefix(['e', '.']).unwrap_or(rest);
                !rest.starts_with(char::is_alphanumeric)
            })
        });
        let century = Century {
            number,
            is_before_christ,
        };
        out.push((from, end, century));
    }
    out.sort_by_key(|(from, ..)| *from);
    out
}

/// "nineteenth" and "twenty-first", the last word of which starts at this place.
fn in_words(before: &str, from: usize) -> (usize, Option<u32>) {
    let word = &before[from..];
    let found = (1..).zip(NUMBERS).find(|(_, (_, order, _))| word == *order);
    let twenty = before[..from]
        .strip_suffix([' ', '-'])
        .and_then(|b| b.strip_suffix("twenty"));
    match (found, twenty) {
        (Some((1, _)), Some(rest)) => (rest.len(), Some(21)),
        (found, _) => (from, found.map(|(n, _)| n)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_century_is_found_by_its_other_names() {
        for (query, text, yes) in [
            ("1800s", "industry in the 19th century", true),
            ("1800's", "in the nineteenth century", true),
            ("19th century", "in the 1800s", true),
            ("19th century", "19th-century art", true),
            ("19th century", "in the late 19th c. and", true),
            ("nineteenth century", "the 19th cent.", true),
            ("21st century", "the twenty-first century", true),
            ("1st century", "the twenty-first century", false),
            ("5th century bc", "the fifth century B.C.", true),
            ("5th century bce", "the 5th century BC", true),
            ("5th century", "the 5th century BC", false),
            ("18th century", "in the 1800s", false),
            ("1800s", "in 1800 people", false),
            ("1800s", "it costs $1800s", false),
        ] {
            let found = asked(query).iter().any(|c| find(text, c).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in [
            "",
            "5 c",
            "2500s",
            "century",
            "19 century",
            "é c",
            "19th cat",
            "300s",
            "24th c",
        ] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é the late 19th c. é";
        let (from, to) = find(text, &asked("1800s")[0]).unwrap();
        assert_eq!(&text[from..to], "19th c.");
    }
}
