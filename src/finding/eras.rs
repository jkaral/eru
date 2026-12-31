//! "500 BC", "500 BCE" and "500 B.C." are one year, and so are "AD 200" and "200 CE".

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Year {
    number: u32,
    is_before: bool,
}

const ERAS: [(&str, bool); 8] = [
    ("b.c.e", true),
    ("bce", true),
    ("b.c", true),
    ("bc", true),
    ("c.e", false),
    ("ce", false),
    ("a.d", false),
    ("ad", false),
];

/// Those of a search.
pub fn asked(query: &str) -> Vec<Year> {
    all(query, false).into_iter().map(|(.., y)| y).collect()
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Year) -> Option<(usize, usize)> {
    if !text.contains(&asked.number.to_string()) {
        return None;
    }
    let mut found = all(text, true).into_iter();
    found
        .find(|(.., y)| y == asked)
        .map(|(from, to, _)| (from, to))
}

fn all(text: &str, is_page: bool) -> Vec<(usize, usize, Year)> {
    let is_digit = |c: char| c.is_ascii_digit();
    let mut out = vec![];
    let mut at = 0;
    while let Some(next) = text[at..].find(is_digit) {
        let from = at + next;
        let end = text[from..].find(|c| !is_digit(c));
        at = end.map_or(text.len(), |end| from + end);
        let Some(number) = text[from..at].parse().ok().filter(|_| at - from <= 4) else {
            continue;
        };
        let before = &text[..from];
        if super::in_number(before) || before.ends_with(char::is_alphanumeric) {
            continue;
        }
        // "500–400 BC" has two years with one name behind them.
        let rest = &text[at..];
        let second = rest.trim_start_matches(' ').strip_prefix(['-', '–', '—']);
        let second = second.map(|s| s.trim_start_matches(' '));
        let second = second.filter(|s| s.starts_with(is_digit));
        let behind = second.map_or(rest, |s| s.trim_start_matches(is_digit));
        if let Some((is_before, rest)) = era_at(behind, is_page) {
            let to = match second {
                Some(_) => at,
                None => text.len() - rest.len(),
            };
            out.push((from, to, Year { number, is_before }));
            continue;
        }
        let words = before.trim_end_matches([' ', '\u{a0}']);
        let bare = words.strip_suffix('.').unwrap_or(words);
        let name = ["AD", "A.D", "ad", "a.d"].iter().find(|name| {
            (!is_page || name.starts_with('A'))
                && bare
                    .strip_suffix(**name)
                    .is_some_and(|b| !b.ends_with(char::is_alphanumeric))
        });
        if let Some(name) = name {
            let is_before = false;
            out.push((bare.len() - name.len(), at, Year { number, is_before }));
        }
    }
    out
}

/// The name of the years that a text begins with: is it before Christ, and the rest of the text.
/// On a page it has capitals: "200 ad campaigns" are something else.
fn era_at(text: &str, is_page: bool) -> Option<(bool, &str)> {
    let text = text.trim_start_matches([' ', '\u{a0}']);
    ERAS.iter().find_map(|(name, is_before)| {
        let start = text.get(..name.len())?;
        let same = match is_page {
            true => start == name.to_ascii_uppercase(),
            false => start.eq_ignore_ascii_case(name),
        };
        let rest = &text[name.len()..];
        let rest = match name.contains('.') {
            true => rest.strip_prefix('.').unwrap_or(rest),
            false => rest,
        };
        (same && !rest.starts_with(char::is_alphanumeric)).then_some((*is_before, rest))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_year_is_found_whatever_its_era_is_called() {
        for (query, text, yes) in [
            ("500 bc", "in 500 BCE they", true),
            ("500 bce", "in 500 B.C. they", true),
            ("500 B.C.", "in 500BC they", true),
            ("500 bc", "from 500–400 BC", true),
            ("400 bc", "from 500–400 BC", true),
            ("200 ad", "in AD 200 Rome", true),
            ("ad 200", "in 200 CE Rome", true),
            ("200 ce", "in A.D. 200 Rome", true),
            ("200 ad", "saw 200 ad campaigns", false),
            ("200 ad", "in 200 BC Rome", false),
            ("500 bc", "in 1500 BC they", false),
            ("500 bc", "500 because", false),
        ] {
            let found = asked(query).iter().any(|y| find(text, y).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in [
            "",
            "500",
            "bc",
            "5 because",
            "é bc 5",
            "read 200",
            "12.5 bc",
            "5 é",
        ] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é in 500 B.C. é";
        let (from, to) = find(text, &asked("500 bce")[0]).unwrap();
        assert_eq!(&text[from..to], "500 B.C.");
    }
}
