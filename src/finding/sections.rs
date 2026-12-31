//! "§12.3", "section 12.3" and "sec. 12.3" are one place in a book.

const NAMES: [&str; 5] = ["section", "sections", "sec", "sect", "§"];

/// The number of a section that a search names: "12.3".
pub fn asked(query: &str) -> Vec<String> {
    all(query).map(|(.., n)| n.to_string()).collect()
}

/// Where it stands in a text.
pub fn find(text: &str, number: &str) -> Option<(usize, usize)> {
    let mut found = all(text).filter(|(.., n)| *n == number);
    found.next().map(|(from, to, _)| (from, to))
}

fn all(text: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let from = at + text[at..].find(|c: char| c.is_ascii_digit())?;
            let run = &text[from..];
            let end = run.find(|c: char| !(c.is_ascii_digit() || c == '.'));
            let number = run[..end.unwrap_or(run.len())].trim_end_matches('.');
            at = from + number.len();
            let before = &text[..from];
            let words = before.trim_end_matches([' ', '\u{a0}', '.', '~']);
            // "s. 7" is how laws are cited, and "Newton's 7" isn't.
            let is_law = before[words.len()..].starts_with('.')
                && [" s", " ss", "(s", "\ns"]
                    .iter()
                    .any(|s| words.ends_with(s))
                || ["s.", "ss.", "S.", "SS."].contains(&before.trim_end());
            let start = match words.ends_with('§') {
                true => words.trim_end_matches('§').len(),
                false => words.trim_end_matches(char::is_alphabetic).len(),
            };
            let name = words[start..].to_lowercase();
            let is_name = name.starts_with('§') || NAMES.contains(&name.as_str()) || is_law;
            // "30 sec 5" is a time.
            let is_time = words[..start]
                .trim_end()
                .ends_with(|c: char| c.is_ascii_digit());
            let goes_on = text[at..].starts_with(char::is_alphanumeric);
            if is_name && !goes_on && !(is_time && name.starts_with("sec") && name.len() < 5) {
                return Some((start, at, number));
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_is_found_by_its_sign_and_its_name() {
        for (query, text, yes) in [
            ("section 12.3", "see §12.3 for", true),
            ("section 12.3", "see § 12.3.", true),
            ("§12.3", "in Section 12.3 of", true),
            ("sec 4", "in Sec. 4 of", true),
            ("section 7", "in s. 7 of the Charter", true),
            ("s. 7", "in section 7 of the Charter", true),
            ("section 7", "Newton's 7 laws", false),
            ("section 12.3", "see §12.31", false),
            ("section 12", "see §12.3", false),
            ("section 5", "after 30 sec 5 of", false),
        ] {
            let found = asked(query).iter().any(|n| find(text, n).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in ["", "§", "section", "12.3", "é 5", "section 5a"] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é see § 12.3. é";
        let (from, to) = find(text, "12.3").unwrap();
        assert_eq!(&text[from..to], "§ 12.3");
    }
}
