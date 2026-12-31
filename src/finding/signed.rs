//! "Negative 5", "minus 5" and "-5" are −5, and "at least 30" is ≥ 30. The word index has only the
//! number.

const NAMES: [(&str, char); 12] = [
    ("negative ", '-'),
    ("minus ", '-'),
    ("at least ", '≥'),
    ("no less than ", '≥'),
    ("greater than or equal to ", '≥'),
    ("at most ", '≤'),
    ("no more than ", '≤'),
    ("less than or equal to ", '≤'),
    ("more than ", '>'),
    ("greater than ", '>'),
    ("less than ", '<'),
    ("smaller than ", '<'),
];
const SIGNS: [(&str, char); 14] = [
    ("\\geq", '≥'),
    ("\\ge", '≥'),
    ("\\leq", '≤'),
    ("\\le", '≤'),
    (">=", '≥'),
    ("<=", '≤'),
    ("≥", '≥'),
    ("≤", '≤'),
    (">", '>'),
    ("<", '<'),
    ("-", '-'),
    ("−", '-'),
    ("–", '-'),
    ("﹣", '-'),
];

#[derive(Debug, PartialEq, Clone)]
pub struct Signed {
    sign: char,
    number: String,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Signed> {
    all(query).map(|(.., s)| s).collect()
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Signed) -> Option<(usize, usize)> {
    let mut found = all(text).filter(|(.., s)| s == asked);
    found.next().map(|(from, to, _)| (from, to))
}

fn all(text: &str) -> impl Iterator<Item = (usize, usize, Signed)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let from = at + text[at..].find(|c: char| c.is_ascii_digit())?;
            let run = &text[from..];
            let end = run.find(|c| !super::is_digit_or_point(c));
            let number = run[..end.unwrap_or(run.len())].trim_end_matches(['.', ',']);
            let to = from + number.len();
            at = to;
            let Some((start, sign)) = sign_before(&text[..from]) else {
                continue;
            };
            let number = number.to_string();
            return Some((start, to, Signed { sign, number }));
        }
    })
}

/// The sign or its name that a text ends with, and where it starts.
fn sign_before(text: &str) -> Option<(usize, char)> {
    let named = NAMES.iter().find_map(|(name, sign)| {
        let start = text.len().checked_sub(name.len())?;
        let is_it = text.get(start..)?.eq_ignore_ascii_case(name);
        let is_apart = !text[..start].ends_with(char::is_alphanumeric);
        (is_it && is_apart).then_some((start, *sign))
    });
    if named.is_some() {
        return named;
    }
    let bare = text.trim_end_matches([' ', '\u{a0}']);
    let (written, sign) = SIGNS.iter().find(|(written, _)| bare.ends_with(written))?;
    let start = bare.len() - written.len();
    let before = &bare[..start];
    if *sign == '-' {
        // "10-5", "x - 5", "pages 3 – 5" and the points of a list.
        let is_near = bare.len() == text.len();
        let is_first = before.is_empty() || before.ends_with([' ', '(', '=', ',', '$', '[', '{']);
        let is_sum = before.ends_with(' ')
            && before
                .trim_end()
                .ends_with(|c: char| c.is_ascii_digit() || c == ')');
        return (is_near && is_first && !is_sum).then_some((start, *sign));
    }
    // Quotes and tags: "> 5 reasons", "<5>"
    let line = before.rsplit('\n').next().unwrap_or_default();
    let is_quote = *sign == '>' && line.trim().is_empty() && !before.is_empty()
        || *sign == '>' && line.contains('<');
    (!is_quote && !before.ends_with(['-', '='])).then_some((start, *sign))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_found_with_its_sign() {
        for (query, text, yes) in [
            ("negative 5", "the answer is −5", true),
            ("minus 70", "it rests at −70 mV", true),
            ("-70 mV", "it rests at –70 mV", true),
            ("-5", "the answer is negative 5", true),
            ("at least 30", "so n ≥ 30 here", true),
            ("at most 5", "so $n \\leq 5$", true),
            ("less than 5", "so n < 5", true),
            ("greater than 0", "so x > 0", true),
            ("negative 5", "the answer is 5", false),
            ("minus 5", "it is 10-5", false),
            ("minus 5", "it is 10 -5", false),
            ("minus 5", "pages 3–5", false),
            ("minus 5", "- 5 eggs", false),
            ("greater than 5", "text\n> 5 reasons", false),
            ("less than 5", "at most 5", false),
            ("negative 5", "it is −5.5", false),
        ] {
            let found = asked(query).iter().any(|s| find(text, s).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in ["", "5", "covid-19", "é-", "2-3", "1-2-3", "minus", "x->5"] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é at −70 mV é";
        let (from, to) = find(text, &asked("minus 70")[0]).unwrap();
        assert_eq!(&text[from..to], "−70");
    }
}
