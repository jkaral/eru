//! "nlogn" and "n log n", "sinx" and "sin(x)": some type the space, others don't.

const NAMES: [&str; 5] = ["log", "ln", "sin", "cos", "tan"];

/// A function of x or n, and what stands before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Function {
    before: Option<char>,
    name: &'static str,
    of: char,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Function> {
    all(query).map(|(_, function)| function).collect()
}

/// Where it stands in a text. "log n" is in "n log n" too, but not the other way around.
pub fn find(text: &str, asked: Function) -> Option<(usize, usize)> {
    let same = |f: &Function| {
        (f.name, f.of) == (asked.name, asked.of)
            && (asked.before.is_none() || f.before == asked.before)
    };
    all(text).find(|(_, f)| same(f)).map(|(at, _)| at)
}

/// All in a text, with where each one stands.
fn all(text: &str) -> impl Iterator<Item = ((usize, usize), Function)> {
    let each = move |name: &'static str| {
        let places = (0..text.len()).filter(move |at| {
            let here = text.as_bytes().get(*at..at + name.len());
            here.is_some_and(|h| h.eq_ignore_ascii_case(name.as_bytes()))
        });
        places.filter_map(move |at| one(text, at, name))
    };
    NAMES.into_iter().flat_map(each)
}

fn one(text: &str, at: usize, name: &'static str) -> Option<((usize, usize), Function)> {
    let front = text[..at].trim_end_matches([' ', '\\', '*', '·']);
    let variable = |c: &char| matches!(c, 'x' | 'n' | 'X' | 'N');
    let letter = front.chars().next_back().filter(variable);
    let alone = |rest: &str| !rest.ends_with(char::is_alphabetic);
    let before = letter.filter(|c| alone(&front[..front.len() - c.len_utf8()]));
    // "arcsin x" is another one.
    if before.is_none() && !alone(&text[..at]) {
        return None;
    }
    let mut rest = &text[at + name.len()..];
    if name == "log" {
        // The base, as in "log₂ n" and "\log_{2} n".
        rest = rest.trim_start_matches(|c: char| "_{}".contains(c) || c.is_numeric());
    }
    let rest = rest.trim_start_matches([' ', '(', '{', '\\']);
    let of = rest.chars().next().filter(variable)?;
    let end = text.len() - rest.len() + of.len_utf8();
    let function = Function {
        before: before.map(|c| c.to_ascii_lowercase()),
        name,
        of: of.to_ascii_lowercase(),
    };
    let start = before.map_or(at, |c| front.len() - c.len_utf8());
    let ends = !text[end..].starts_with(char::is_alphanumeric);
    ends.then_some(((start, end), function))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_space_before_or_behind_a_function_makes_no_difference() {
        let is_in = |query: &str, text: &str| {
            let asked = asked(query);
            assert_eq!(asked.len(), 1, "{query}");
            find(text, asked[0]).is_some()
        };
        for (query, text) in [
            ("nlogn", "sorts in O(n log n) steps"),
            ("O(nlogn)", "so $n \\log_2 n$ steps"),
            ("n log n", "Merge sort: O(NlogN)"),
            ("logn", "at most n log₂(n)"),
            ("sinx", "the wave sin(x) goes"),
            ("cos x", "is −cosx, always"),
            ("xlnx", "take x ln x of it"),
        ] {
            assert!(is_in(query, text), "{query} in {text}");
        }
        for (query, text) in [
            ("nlogn", "log n steps"),
            ("sinx", "arcsin x, sin xy, sin 2x and sin y"),
            ("logn", "a logo, a login name"),
        ] {
            assert!(!is_in(query, text), "{query} in {text}");
        }
        for words in [
            "cost of tanks",
            "a logo",
            "sins and singing",
            "the log next to it",
        ] {
            assert!(asked(words).is_empty(), "{words}");
        }
        assert_eq!(find("é n log n", asked("nlogn")[0]), Some((3, 10)));
    }
}
