//! "Delta G" and "ΔG", "mu 0" and "μ₀", "chi squared" and "χ²": a Greek letter and what belongs to
//! it. Each alone is on many pages.

use unicode_normalization::UnicodeNormalization;

use super::GREEK;

#[derive(Debug, PartialEq, Clone)]
pub struct Pair {
    /// Its place in `GREEK`.
    letter: usize,
    with: String,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Pair> {
    let letters = 0..GREEK.len();
    let all = letters.flat_map(|letter| {
        let found = all(query, letter, false);
        found
            .map(|(.., with)| Pair { letter, with })
            .collect::<Vec<_>>()
    });
    all.collect()
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Pair) -> Option<(usize, usize)> {
    let mut found = all(text, asked.letter, true);
    found
        .find(|(.., with)| *with == asked.with)
        .map(|(from, to, _)| (from, to))
}

fn all(text: &str, letter: usize, is_page: bool) -> impl Iterator<Item = (usize, usize, String)> {
    let (name, signs) = GREEK[letter];
    let signs = text.char_indices().filter(|(_, c)| signs.contains(c));
    let signs = signs.map(|(at, c)| (at, at + c.len_utf8(), true));
    let initial = name.as_bytes()[0];
    let names = text.bytes().enumerate().filter_map(move |(at, b)| {
        let end = at + name.len();
        let is_it = b.eq_ignore_ascii_case(&initial)
            && text
                .get(at..end)
                .is_some_and(|n| n.eq_ignore_ascii_case(name));
        if !is_it || text[..at].ends_with(char::is_alphanumeric) {
            return None;
        }
        Some((at - usize::from(text[..at].ends_with('\\')), end, false))
    });
    signs.chain(names).filter_map(move |(from, end, is_sign)| {
        // "The delta A" can be about a river, so on a page the name needs a "\" or more letters.
        let is_word = !is_sign && !text[from..].starts_with('\\');
        let rest = &text[end..];
        let after = rest.trim_start_matches([
            ' ', '\u{a0}', '_', '^', '{', '\\', '}', '-', '‑', '⁻', '⁺', '−', '+',
        ]);
        // "Beta plus decay" is β⁺ decay.
        let sign = ["plus ", "minus "]
            .iter()
            .find_map(|s| after.strip_prefix(s));
        let after = sign.filter(|_| !is_page).unwrap_or(after);
        let raised = rest.starts_with(['^', '²', '³']);
        let long = after.find(|c: char| !(c.is_alphanumeric() || c == '°'));
        let with = &after[..long.unwrap_or(after.len())];
        if with.is_empty() || is_word && after.len() == rest.len() {
            return None;
        }
        let with: String = with.nfkc().collect::<String>().to_lowercase();
        let with = match with.as_str() {
            "squared" | "square" => "^2".into(),
            "cubed" => "^3".into(),
            "naught" | "nought" | "zero" => "0".into(),
            _ if raised => format!("^{with}"),
            _ => with,
        };
        // "α-helix" has a whole word, and so does "β-blockers".
        let count = with.trim_start_matches('^').chars().count();
        let is_short = count <= 2 || with == "max";
        let is_long = count >= 4 && !raised && !(is_page && is_word);
        let is_article = with == "a" && is_word || super::db::is_common(&with) && count > 1;
        let fits = (is_short || is_long) && !is_article;
        let with = match is_long {
            true => with.strip_suffix('s').unwrap_or(&with).to_string(),
            false => with,
        };
        let to = text.len() - after.len() + long.unwrap_or(after.len());
        fits.then_some((from, to, with))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_greek_letter_is_found_with_what_belongs_to_it() {
        for (query, text, yes) in [
            ("delta g", "so ΔG < 0", true),
            ("delta G", "so $\\Delta G$ < 0", true),
            ("ΔG", "so delta G < 0", true),
            ("mu 0", "with μ₀ in it", true),
            ("epsilon naught", "with $\\epsilon_0$", true),
            ("chi squared", "a χ² test", true),
            ("sigma^2", "with σ² known", true),
            ("lambda max", "at λ_max", true),
            ("delta t", "over Δt seconds", true),
            ("alpha helix", "an α-helix of it", true),
            ("beta blocker", "with β-blockers", true),
            ("β-sheet", "a \\beta sheet", true),
            ("beta decay", "in β⁻ decay", true),
            ("beta plus decay", "in β⁺ decay", true),
            ("alpha helix", "α decays, a helix", false),
            ("delta g", "so ΔH < 0", false),
            ("mu 0", "with μ₁ in it", false),
            ("chi 2", "a χ² test", false),
            ("delta t", "the Δtotal", false),
        ] {
            let found = asked(query).iter().any(|p| find(text, p).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in ["", "delta", "é", "delta a", "delta is", "eta\\", "pi é*"] {
            let found = asked(words);
            assert!(
                found.is_empty() || words.ends_with("é*"),
                "{words}: {found:?}"
            );
        }
        let text = "é with μ₀ é";
        let (from, to) = find(text, &asked("mu 0")[0]).unwrap();
        assert_eq!(&text[from..to], "μ₀");
    }
}
