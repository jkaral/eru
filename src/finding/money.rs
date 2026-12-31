//! "100 dollars" and "$100", "€50" and "50 euros", "$5 million" and "5 million dollars".

const KINDS: [(&[&str], &[&str]); 5] = [
    (
        &["$", "\\$", "US$"],
        &["dollars", "dollar", "bucks", "usd", "cad"],
    ),
    (&["€"], &["euros", "euro", "eur"]),
    (&["£"], &["pounds", "pound", "gbp"]),
    (&["¥"], &["yen", "yuan", "jpy"]),
    (&["₹"], &["rupees", "rupee", "inr"]),
];
const MANY: [(&str, &str); 7] = [
    ("thousand", "k"),
    ("million", "m"),
    ("mn", "m"),
    ("billion", "b"),
    ("bn", "b"),
    ("trillion", "t"),
    ("tn", "t"),
];

#[derive(Debug, PartialEq, Clone)]
pub struct Sum {
    kind: usize,
    /// "1500000" without commas, and "2.5".
    number: String,
    /// "m" of "5 million" and "$5M".
    many: String,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Sum> {
    all(query).map(|(.., sum)| sum).collect()
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Sum) -> Option<(usize, usize)> {
    let mut found = all(text).filter(|(.., sum)| sum == asked);
    found.next().map(|(from, to, _)| (from, to))
}

fn all(text: &str) -> impl Iterator<Item = (usize, usize, Sum)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let from = at + text[at..].find(|c: char| c.is_ascii_digit())?;
            let run = &text[from..];
            let end = run.find(|c| !super::is_digit_or_point(c));
            let number = run[..end.unwrap_or(run.len())].trim_end_matches(['.', ',']);
            let mut to = from + number.len();
            at = to;
            let many = many_at(&text[to..]);
            if let Some((_, long)) = many {
                to += long;
            }
            let sum = |kind| Sum {
                kind,
                number: number.replace(',', ""),
                many: many.map_or(String::new(), |(many, _)| many.into()),
            };
            let before = text[..from].trim_end_matches(' ');
            let in_front = (0..).zip(KINDS).find_map(|(kind, (signs, _))| {
                let sign = signs.iter().find(|sign| before.ends_with(**sign))?;
                Some((kind, *sign))
            });
            if let Some((kind, sign)) = in_front {
                // "$x$ 5" is the end of a formula.
                let is_formula = sign == "$" && before.len() < from;
                if !is_formula {
                    return Some((before.len() - sign.len(), to, sum(kind)));
                }
            }
            let rest = &text[to..];
            let after = rest.strip_prefix([' ', '\u{a0}']).unwrap_or(rest);
            let long = after
                .find(|c: char| !c.is_alphabetic())
                .unwrap_or(after.len());
            let word = after[..long].to_lowercase();
            let in_words = (0..).zip(KINDS).find(|(_, (signs, names))| {
                names.contains(&word.as_str()) || signs[0] != "$" && after.starts_with(signs[0])
            });
            if let Some((kind, _)) = in_words
                && !text[..from].ends_with(char::is_alphanumeric)
            {
                let sign = after.chars().next().map_or(0, char::len_utf8);
                let end = text.len() - after.len() + long.max(sign);
                return Some((from, end, sum(kind)));
            }
        }
    })
}

/// "m" for " million", "M" and "mn", and how long that is.
fn many_at(text: &str) -> Option<(&'static str, usize)> {
    let word = text.strip_prefix([' ', '-']).unwrap_or(text);
    let long = word
        .find(|c: char| !c.is_alphabetic())
        .unwrap_or(word.len());
    let name = word[..long].to_lowercase();
    let is_near = word.len() == text.len();
    let found = MANY.iter().find(|(long, short)| {
        // "$5 m" is no million, and "$5M" is.
        name == *long || is_near && name == *short
    });
    found.map(|(_, short)| (*short, text.len() - word.len() + long))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_is_found_with_its_sign_and_its_name() {
        for (query, text, yes) in [
            ("100 dollars", "it costs $100 now", true),
            ("$100", "it costs 100 dollars", true),
            ("50 euros", "it costs €50", true),
            ("€50", "it costs 50 €", true),
            ("£1,000", "it costs 1000 pounds", true),
            ("5 million dollars", "it costs $5 million", true),
            ("$5M", "it costs 5 million dollars", true),
            ("$5 billion", "it costs $5bn", true),
            ("$5", "it costs $5 million", false),
            ("100 dollars", "it costs €100", false),
            ("$100", "it has 100 people", false),
            ("5 dollars", "so $x$ 5 times", false),
            ("$10", "it costs $100", false),
        ] {
            let found = asked(query).iter().any(|s| find(text, s).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in ["", "$", "é$", "5", "100 people", "x5 dollars"] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é for $5 million é";
        let (from, to) = find(text, &asked("5 million dollars")[0]).unwrap();
        assert_eq!(&text[from..to], "$5 million");
    }
}
