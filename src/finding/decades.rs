//! "1950s", "the 50s", "the fifties" and "the nineteen fifties" are the same years. "The 1850s" are
//! only that.

const NAMES: [&str; 8] = [
    "twenties",
    "thirties",
    "forties",
    "fifties",
    "sixties",
    "seventies",
    "eighties",
    "nineties",
];

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Decade {
    /// "19", when it was said.
    century: Option<u32>,
    /// "5" of "50s".
    tens: u32,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Decade> {
    all(query, false).into_iter().map(|(.., d)| d).collect()
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Decade) -> Option<(usize, usize)> {
    let century = |d: &Decade| d.century.unwrap_or(19);
    let same = |d: &Decade| d.tens == asked.tens && century(d) == century(asked);
    let found = all(text, true).into_iter().find(|(.., d)| same(d));
    found.map(|(from, to, _)| (from, to))
}

fn all(text: &str, is_page: bool) -> Vec<(usize, usize, Decade)> {
    let mut out = vec![];
    for (at, _) in text.match_indices("0") {
        let start = text[..at]
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .len();
        let (digits, rest) = (&text[start..at], &text[at + 1..]);
        let end = ["s", "'s", "’s"].iter().find_map(|e| rest.strip_prefix(e));
        let Some(end) = end.filter(|e| !e.starts_with(char::is_alphanumeric)) else {
            continue;
        };
        let before = &text[..start];
        if before.ends_with(|c: char| c.is_alphanumeric() || ".,-".contains(c)) {
            continue;
        }
        let Ok(number) = digits.parse::<u32>() else {
            continue;
        };
        let decade = match digits.len() {
            1 if number > 1 => Decade {
                century: None,
                tens: number,
            },
            3 if (150..210).contains(&number) => Decade {
                century: Some(number / 10),
                tens: number % 10,
            },
            _ => continue,
        };
        // On a page, "wait 30s" says how long.
        let words = before.trim_end().to_ascii_lowercase();
        let is_said = words.ends_with(['\'', '’', '‘'])
            || ["the", "early", "mid", "late"]
                .iter()
                .any(|w| words.ends_with(w));
        if digits.len() == 3 || !is_page || is_said {
            out.push((start, text.len() - end.len(), decade));
        }
    }
    let lower = text.to_ascii_lowercase();
    for (tens, name) in (2..).zip(NAMES) {
        for (at, _) in lower.match_indices(name) {
            let to = at + name.len();
            let before = lower[..at].trim_end_matches([' ', '-']);
            let centuries = [("nineteen", 19), ("eighteen", 18), ("seventeen", 17)];
            let said = centuries.iter().find(|(word, _)| before.ends_with(word));
            let from = said.map_or(at, |(word, _)| before.len() - word.len());
            if lower[to..].starts_with(char::is_alphabetic)
                || lower[..from].ends_with(char::is_alphabetic)
            {
                continue;
            }
            let century = said.map(|(_, century)| *century);
            out.push((from, to, Decade { century, tens }));
        }
    }
    out.sort_by_key(|(from, ..)| *from);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decade_is_found_by_its_other_names() {
        for (query, text, yes) in [
            ("50s", "music in the 1950s", true),
            ("1950s", "music in the 50s", true),
            ("1950s", "music in the ’50s", true),
            ("1950's", "music in the Fifties", true),
            ("the sixties", "in the 1960s", true),
            ("1960s", "the nineteen-sixties", true),
            ("1850s", "in the eighteen fifties", true),
            ("1850s", "in the fifties", false),
            ("50s", "in the 1850s", false),
            ("1930s", "wait 30s", false),
            ("1950s", "in 1950 and 1960s", false),
        ] {
            let found = asked(query).iter().any(|d| find(text, d).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in ["1950", "0s", "10s", "é0s", "x50s", "", "150s"] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é the 1950s é";
        let (from, to) = find(text, &asked("fifties")[0]).unwrap();
        assert_eq!(&text[from..to], "1950s");
    }
}
