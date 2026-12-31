//! Maths the way people say it: "5 choose 2" for \binom{5}{2} and ⁵C₂, "log base 2" for log₂, "natural
//! log" for ln, and "null hypothesis" for H₀.

use unicode_normalization::UnicodeNormalization;

use super::squeezed_from;

#[derive(Debug, PartialEq, Clone)]
pub enum Said {
    /// From how many, and how many.
    Choose(String, String),
    /// The base of a logarithm.
    Log(String),
    /// "x" and "0" of a limit.
    Approaches(String, String),
    NaturalLog,
    NullHypothesis,
    OtherHypothesis,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Said> {
    let mut out: Vec<Said> = vec![];
    for (.., said) in all(query) {
        if !out.contains(&said) {
            out.push(said);
        }
    }
    out
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Said) -> Option<(usize, usize)> {
    let mut found = all(text).into_iter();
    found
        .find(|(.., s)| s == asked)
        .map(|(from, to, _)| (from, to))
}

/// Everything in a text that has a name of its own when it is said.
fn all(text: &str) -> Vec<(usize, usize, Said)> {
    let (short, places) = squeezed_from(text);
    let mut out = vec![];
    let mut add = |from: usize, to: usize, said| {
        let last = places[to - 1];
        let end = text[last..].chars().next().map_or(0, char::len_utf8);
        out.push((places[from], last + end, said));
    };
    let is_part = |c: char| c.is_alphanumeric();
    // What starts at a place, and what ends there: names and numbers of at most three.
    let after = |at: usize| {
        let rest = &short[at..];
        let long = rest.len() - rest.trim_start_matches(is_part).len();
        (1..=3).contains(&long).then(|| &rest[..long])
    };
    let before = |at: usize| {
        let long = at - short[..at].trim_end_matches(is_part).len();
        (1..=3).contains(&long).then(|| &short[at - long..at])
    };
    for (at, sign) in short.match_indices(" choose ") {
        if let (Some(n), Some(k)) = (before(at), after(at + sign.len())) {
            let to = at + sign.len() + k.len();
            // "They can choose two" and "you choose a card"
            if [n, k].iter().all(|side| is_side(side)) {
                add(at - n.len(), to, Said::Choose(n.into(), k.into()));
            }
        }
    }
    // "5c2" is what is left of ⁵C₂, and "^5c2" of ^5C_2.
    for (at, _) in short.match_indices('c') {
        let Some((n, k)) = before(at).zip(after(at + 1)) else {
            continue;
        };
        let is_number = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if is_number(n) && is_number(k) || n == "n" && ["k", "r"].contains(&k) {
            let said = Said::Choose(n.into(), k.into());
            add(at - n.len(), at + 1 + k.len(), said);
        }
    }
    for (at, name) in text.match_indices("binom{") {
        let sides = super::in_braces(text, at + name.len() - 1);
        let sides = sides.and_then(|(n, end)| Some((n, super::in_braces(text, end)?)));
        if let Some((n, (k, end))) = sides {
            let from = text[..at].rfind('\\').unwrap_or(at);
            let said = Said::Choose(n.trim().to_lowercase(), k.trim().to_lowercase());
            out.push((from, end, said));
        }
    }
    let lower = text.to_ascii_lowercase();
    for name in [
        " approaches ",
        " goes to ",
        " tends to ",
        " -> ",
        "->",
        " → ",
        "→",
        " \\to ",
        "\\to ",
    ] {
        for (at, _) in lower.match_indices(name) {
            let is_side = |c: char| c.is_alphanumeric() || "∞-−+".contains(c);
            let from = lower[..at].trim_end_matches(is_part).len();
            let rest = &lower[at + name.len()..];
            let rest = rest.strip_prefix('\\').unwrap_or(rest);
            let long = rest.len() - rest.trim_start_matches(is_side).len();
            let (what, to) = (&lower[from..at], &rest[..long]);
            let to = to.trim_end_matches(['+', '-', '−']).replace('−', "-");
            let to = to.replace('∞', "infinity").replace("infty", "infinity");
            let is_place = is_side_of_limit(&to);
            if what.chars().count() == 1 && what != "a" && is_place {
                let end = text.len() - rest.len() + long;
                out.push((from, end, Said::Approaches(what.into(), to)));
            }
        }
    }
    // LaTeX has "\\log" and "\\ln", which are left out above.
    let is_apart = |at: usize| !lower[..at].ends_with(is_part);
    for (at, _) in lower.match_indices("log").filter(|(at, _)| is_apart(*at)) {
        let rest = &text[at + 3..];
        let mut said = [" base ", " to the base "].iter();
        let said = said.find_map(|b| rest.strip_prefix(b));
        let base = said.unwrap_or(rest).trim_start_matches(['_', '{']);
        let long = base.len() - base.trim_start_matches(is_part).len();
        let from = text.len() - base.len();
        // "Log₂" and "log2", and "log_2x" that somebody typed for log₂ x.
        let small = base.len() - base.trim_start_matches(is_small).len();
        let long = if small > 0 { small } else { long };
        let name: String = base[..long].nfkc().collect::<String>().to_lowercase();
        let is_base = said.is_some() || from > at + 3 || name.bytes().all(|b| b.is_ascii_digit());
        if !name.is_empty() && is_side(&name) && is_base {
            out.push((at, from + long, Said::Log(name)));
        }
    }
    for (name, said) in [
        ("natural logarithm", Said::NaturalLog),
        ("natural log", Said::NaturalLog),
        ("ln", Said::NaturalLog),
        ("null hypothesis", Said::NullHypothesis),
        ("h0", Said::NullHypothesis),
        ("alternative hypothesis", Said::OtherHypothesis),
        ("alternate hypothesis", Said::OtherHypothesis),
        ("h1", Said::OtherHypothesis),
        ("ha", Said::OtherHypothesis),
    ] {
        if said == Said::NaturalLog {
            let found = lower.match_indices(name).map(|(at, n)| (at, at + n.len()));
            let found =
                found.filter(|(at, to)| is_apart(*at) && !lower[*to..].starts_with(is_part));
            out.extend(found.map(|(at, to)| (at, to, said.clone())));
            continue;
        }
        for (at, _) in short.match_indices(name) {
            let (from, to) = (places[at], at + name.len());
            let last = places[to - 1];
            let end = last + text[last..].chars().next().map_or(0, char::len_utf8);
            let is_whole = !short[..at].ends_with(is_part) && !short[to..].starts_with(is_part);
            // "Ha!" is no hypothesis, and h_a is.
            if is_whole && !(name == "ha" && text[from..end].len() == 2) {
                out.push((from, end, said.clone()));
            }
        }
    }
    out
}

/// "0", "-1", "a" or "infinity"
fn is_side_of_limit(to: &str) -> bool {
    let digits = to.strip_prefix('-').unwrap_or(to);
    let is_number = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    is_number || ["a", "c", "infinity", "-infinity"].contains(&to)
}

fn is_small(c: char) -> bool {
    matches!(c, '₀'..='₉')
}

/// A number, or a letter that stands for one.
fn is_side(side: &str) -> bool {
    side.bytes().all(|b| b.is_ascii_digit()) || side.len() == 1 && !["a", "i"].contains(&side)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maths_is_found_the_way_it_is_said() {
        for (query, text, yes) in [
            ("n choose k", "$\\binom{n}{k}$ ways", true),
            ("n choose k", "ⁿCₖ ways", true),
            ("5 choose 2", "⁵C₂ = 10", true),
            ("5 choose 2", "$^5C_2$ = 10", true),
            ("5C2", "5 choose 2 is 10", true),
            ("log base 2", "log₂ 8 = 3", true),
            ("log base 10", "$\\log_{10} 100$", true),
            ("log_2", "the log base 2 of 8", true),
            ("natural log", "so ln x is", true),
            ("ln", "the natural logarithm", true),
            ("null hypothesis", "H₀: μ = 5", true),
            ("H0", "the null hypothesis", true),
            ("alternative hypothesis", "$H_a$: μ > 5", true),
            ("limit as x approaches 0", "lim x→0 of f", true),
            ("x -> infinity", "$\\lim_{x \\to \\infty} f$", true),
            ("x->0", "as x approaches 0", true),
            ("x approaches 0", "as x → 1", false),
            ("alternative hypothesis", "Ha! No", false),
            ("log base 2", "log₃ 9 = 2", false),
            ("5 choose 2", "⁵C₃ = 10", false),
            ("null hypothesis", "H₁: μ > 5", false),
            ("natural log", "the kiln", false),
        ] {
            let found = asked(query).iter().any(|s| find(text, s).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in [
            "",
            "log",
            "choose",
            "you choose a card",
            "é choose é",
            "\\binom{",
            "blog 2",
            "acc",
        ] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é so ⁵C₂ é";
        let (from, to) = find(text, &asked("5 choose 2")[0]).unwrap();
        assert_eq!(&text[from..to], "⁵C₂");
    }
}
