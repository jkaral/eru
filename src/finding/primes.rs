//! "f'(x)", "f′(x)" and "f prime", "5' end" and "5′ end": keyboards have no ′.

const SIGNS: [(&str, usize); 9] = [
    ("\\prime\\prime", 2),
    ("\\prime", 1),
    ("″", 2),
    ("''", 2),
    ("′′", 2),
    ("’’", 2),
    ("'", 1),
    ("′", 1),
    ("’", 1),
];

/// What has the sign, and how often: 'f' and 2 for the second derivative.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Primed {
    letter: char,
    times: usize,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Primed> {
    let mut out: Vec<Primed> = vec![];
    for (.., primed) in all(query) {
        if !out.contains(&primed) {
            out.push(primed);
        }
    }
    out
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Primed) -> Option<(usize, usize)> {
    let found = all(text).find(|(.., p)| p == asked);
    found.map(|(from, to, _)| (from, to))
}

fn all(text: &str) -> impl Iterator<Item = (usize, usize, Primed)> {
    let mut before = ' ';
    text.char_indices().filter_map(move |(at, letter)| {
        let is_alone = !(before.is_alphanumeric() || "'’.,$\\".contains(before)) || before == '$';
        before = letter;
        if !letter.is_ascii_alphanumeric() || !is_alone {
            return None;
        }
        let rest = &text[at + 1..];
        let (times, end) = sign_at(rest)?;
        let primed = Primed {
            letter: letter.to_ascii_lowercase(),
            times,
        };
        Some((at, text.len() - end.len(), primed))
    })
}

/// The signs that a text begins with, how many they are, and the rest of the text.
fn sign_at(text: &str) -> Option<(usize, &str)> {
    let words = [(" double prime", 2), (" prime", 1)];
    let mut said = words.iter();
    if let Some((times, rest)) = said.find_map(|(w, n)| Some((*n, text.strip_prefix(w)?))) {
        return (!rest.starts_with(char::is_alphanumeric)).then_some((times, rest));
    }
    let bare = text.strip_prefix('^').unwrap_or(text);
    let inside = bare.strip_prefix('{').unwrap_or(bare);
    let mut signs = SIGNS.iter();
    let (times, rest) = signs.find_map(|(s, n)| Some((*n, inside.strip_prefix(s)?)))?;
    let rest = match inside.len() < bare.len() {
        true => rest.strip_prefix('}')?,
        false => rest,
    };
    // "L'eau" and "I'm"
    (!rest.starts_with(char::is_alphanumeric)).then_some((times, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prime_is_found_however_it_is_written() {
        for (query, text, yes) in [
            ("f'(x)", "then f′(x) = 2x", true),
            ("f'(x)", "then $f^{\\prime}(x)$", true),
            ("f'", "then f’(x)", true),
            ("f prime", "then f'(x)", true),
            ("y''", "so y″ + y = 0", true),
            ("5' end", "at the 5′ end", true),
            ("3 prime", "at the 3' end", true),
            ("f'(x)", "then f(x) = 2", false),
            ("f'(x)", "then f″(x) = 2", false),
            ("5'", "at the 3′ end", false),
            ("f'", "cut off' here", false),
            ("s'", "the students' notes", false),
        ] {
            let found = asked(query).iter().any(|p| find(text, p).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in [
            "",
            "'",
            "l'eau",
            "i'm",
            "é'",
            "f",
            "f primes",
            "students'",
            "f^{'",
        ] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é so f′(x) é";
        let (from, to) = find(text, &asked("f'(x)")[0]).unwrap();
        assert_eq!(&text[from..to], "f′");
    }
}
