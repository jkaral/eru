//! "x = -3" isn't x = 3, "p < .05" is p < 0.05, and "§12.3" is section 12.3.

const SIGNS: [(&str, char); 20] = [
    ("\\leq", '≤'),
    ("\\le", '≤'),
    ("\\geq", '≥'),
    ("\\ge", '≥'),
    ("\\neq", '≠'),
    ("\\ne", '≠'),
    ("\\approx", '≈'),
    ("\\lt", '<'),
    ("\\gt", '>'),
    ("<=", '≤'),
    (">=", '≥'),
    ("!=", '≠'),
    ("==", '='),
    ("⩽", '≤'),
    ("⩾", '≥'),
    ("≤", '≤'),
    ("≥", '≥'),
    ("≠", '≠'),
    ("≈", '≈'),
    ("=", '='),
];

/// A name, a sign and a number: "p", '<' and "0.05". Or only a number below one, written ".05".
#[derive(Debug, PartialEq, Clone)]
pub struct Relation {
    name: String,
    sign: char,
    number: String,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Relation> {
    let mut out: Vec<Relation> = vec![];
    for (.., relation) in all(query) {
        // Of "p < 0.05", 0.05 alone is on pages that say the opposite.
        let is_part = relation.name.is_empty() && out.iter().any(|r| r.number == relation.number);
        if !is_part && !out.contains(&relation) {
            out.push(relation);
        }
    }
    out
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Relation) -> Option<(usize, usize)> {
    let mut found = all(text).into_iter();
    found
        .find(|(.., r)| r == asked)
        .map(|(from, to, _)| (from, to))
}

fn all(text: &str) -> Vec<(usize, usize, Relation)> {
    let mut out = vec![];
    let is_gap = |c: char| " \u{a0}$&".contains(c);
    for (at, c) in text.char_indices() {
        if !"\\<>!=⩽⩾≤≥≠≈".contains(c) {
            continue;
        }
        let rest = &text[at..];
        let sign = SIGNS.iter().find(|(written, _)| {
            rest.strip_prefix(written)
                .is_some_and(|r| !(written.starts_with('\\') && r.starts_with(char::is_alphabetic)))
        });
        let (long, sign) = match sign {
            Some((written, sign)) => (written.len(), *sign),
            None if "<>".contains(c) => (1, c),
            None => continue,
        };
        // Names: "x", "p", "x₁", "pH", "\alpha"
        let before = text[..at].trim_end_matches(is_gap);
        let from = before
            .trim_end_matches(|c: char| c.is_alphanumeric() || "_{}\\".contains(c))
            .len();
        let name: String = super::squeezed(before[from..].trim_start_matches('\\'));
        let after = rest[long..].trim_start_matches(is_gap);
        let Some((number, end)) = number_at(after) else {
            continue;
        };
        if (1..=8).contains(&name.chars().count()) && name.starts_with(char::is_alphabetic) {
            let to = text.len() - after.len() + end;
            out.push((from, to, Relation { name, sign, number }));
        }
    }
    out.extend(below_one(text));
    out
}

/// ".5" and "0.5" of a text, in which both are "0.5".
fn below_one(text: &str) -> impl Iterator<Item = (usize, usize, Relation)> {
    text.match_indices(['.', ',']).filter_map(|(at, _)| {
        let from = at - usize::from(text[..at].ends_with('0'));
        let is_apart = !text[..from].ends_with(|c: char| c.is_alphanumeric() || ".,-−".contains(c));
        // "etc.5" and "Then .5"
        let (number, long) = number_at(&text[from..]).filter(|_| is_apart)?;
        let relation = Relation {
            name: String::new(),
            sign: '=',
            number,
        };
        Some((from, from + long, relation))
    })
}

/// The number that a text begins with, with one way to write it, and where it ends.
fn number_at(text: &str) -> Option<(String, usize)> {
    let digits = text.strip_prefix(['-', '−', '–']);
    let is_below = digits.is_some();
    let digits = digits.map_or(text, |d| d.trim_start_matches(' '));
    let is_number = |c: char| super::is_digit_or_point(c);
    let end = digits.find(|c| !is_number(c)).unwrap_or(digits.len());
    let number = digits[..end].trim_end_matches(['.', ',']);
    let rest = &digits[number.len()..];
    // "x = 3y" and "x = 3/4" go on.
    let goes_on = rest.starts_with(|c: char| c.is_alphanumeric() || "/^".contains(c));
    if goes_on || !number.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let zero = if number.starts_with(['.', ',']) {
        "0"
    } else {
        ""
    };
    let sign = if is_below { "-" } else { "" };
    let written = format!("{sign}{zero}{}", number.replace(',', "."));
    Some((written, text.len() - rest.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_something_is_equal_to_is_found_with_its_sign() {
        for (query, text, yes) in [
            ("x = -3", "the root is x = −3", true),
            ("x=-3", "the root is $x = -3$.", true),
            ("x = -3", "the root is x = 3", false),
            ("x = 3", "the root is x = −3", false),
            ("p < .05", "so p < 0.05 here", true),
            ("p<0.05", "so p < .05, and", true),
            ("p < 0.05", "so p > 0.05", false),
            ("p <= 0.05", "so $p \\leq 0.05$", true),
            ("x != 0", "for x ≠ 0", true),
            ("x == 5", "if (x == 5)", true),
            ("x1 = 2", "with x₁ = 2", true),
            ("0.5", "it is .5 here", true),
            (".5", "it is 0,5 here", true),
            (".5", "it is 10.5 here", false),
            ("0.5", "see p.5", false),
            ("x = 3", "x = 3y", false),
            ("x = 3", "x = 3.5", false),
            ("x = 1.5", "x = 1,5 m", true),
        ] {
            let found = asked(query).iter().any(|r| find(text, r).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in ["", "=", "x =", "= 3", "é = é", "\\", "x = -", "x = ."] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é so p < .05 é";
        let (from, to) = find(text, &asked("p < 0.05")[0]).unwrap();
        assert_eq!(&text[from..to], "p < .05");
    }
}
