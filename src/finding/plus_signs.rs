//! "C++" and "C#": to the word index both are only a C.

/// Those of a search, in small letters.
pub fn asked(query: &str) -> Vec<String> {
    let words = query.split(|c: char| c.is_whitespace() || "/,;()\"'?!:".contains(c));
    let words = words.map(|w| w.trim_end_matches('.').to_lowercase());
    let words = words.map(|w| w.replace('♯', "#"));
    let mut out: Vec<String> = words.filter(|w| has_signs(w)).collect();
    out.dedup();
    out
}

/// "!=", "==" and "&&" of a search, which programs have between two values. The word index has none.
pub fn between(query: &str) -> impl Iterator<Item = &str> {
    let is_sign = |c: char| "=!<>&|+-*/%:?".contains(c);
    let words = query.split_whitespace();
    // A line of "---" is on many pages.
    let is_line = |w: &str| {
        ["--", "**", "//", "=="]
            .iter()
            .any(|l| w.replace(l, "").is_empty())
    };
    words
        .filter(move |w| w.chars().all(is_sign) && (*w == "==" || w.len() == 2 || w.len() == 3))
        .filter(move |w| *w == "==" || !is_line(w))
}

fn has_signs(word: &str) -> bool {
    let name = word.strip_suffix("++").or_else(|| word.strip_suffix('#'));
    name.is_some_and(|name| {
        (1..=10).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphabetic())
    })
}

/// Where it stands in a text, also as Markdown can have it: `C\+\+`.
pub fn find(text: &str, asked: &str) -> Option<(usize, usize)> {
    let (name, signs) = asked.split_at(asked.find(['+', '#'])?);
    let bytes = text.as_bytes();
    let is_sign = |c: char| signs.starts_with(c) || signs == "#" && c == '♯';
    let places = text.match_indices(is_sign).map(|(at, _)| at);
    places.into_iter().find_map(|at| {
        let end = at - usize::from(text[..at].ends_with('\\'));
        let from = end.checked_sub(name.len())?;
        let is_name = bytes[from..end].eq_ignore_ascii_case(name.as_bytes());
        if !is_name || text[..from].ends_with(|c: char| c.is_alphanumeric()) {
            return None;
        }
        let mut to = at + text[at..].chars().next()?.len_utf8();
        if signs.len() > 1 {
            let rest = &text[to..];
            let after = rest.strip_prefix('\\').unwrap_or(rest).strip_prefix('+')?;
            to = text.len() - after.len();
        }
        Some((from, to))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_between_two_values_are_found() {
        let all = |query| between(query).collect::<Vec<_>>();
        assert_eq!(all("a != b && c == d"), ["!=", "&&", "=="]);
        assert_eq!(all("x === y"), ["==="]);
        assert_eq!(all("-- ** // ---- é = 5 - 3 a==b"), Vec::<&str>::new());
    }

    #[test]
    fn the_signs_belong_to_the_name() {
        for (query, text, yes) in [
            ("c++", "é a C++ program", true),
            ("c++", r"a C\+\+ program", true),
            ("C++ pointers", "pointers in c++.", true),
            ("c++", "a C program, C+", false),
            ("c++", "for (abc++)", false),
            ("c#", "a C# program", true),
            ("C#", r"a C\# program", true),
            ("f#", "in F# minor", true),
            ("c#", "# C, #c", false),
        ] {
            let found = asked(query).iter().any(|a| find(text, a).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in ["#exam", "a+b", "2++", "++", "#", "é++", ""] {
            assert!(asked(words).is_empty(), "{words}");
        }
        assert_eq!(find("é C++ is", "c++"), Some((3, 6)));
    }
}
