//! "Iron(II)", "Fe²⁺" and "Fe(II)" are one ion: the name says its charge with a Roman number.

use super::{squeezed, squeezed_from};

/// Metals that have ions with different charges.
const METALS: [(&str, &str); 11] = [
    ("iron", "fe"),
    ("copper", "cu"),
    ("tin", "sn"),
    ("lead", "pb"),
    ("manganese", "mn"),
    ("chromium", "cr"),
    ("cobalt", "co"),
    ("nickel", "ni"),
    ("mercury", "hg"),
    ("gold", "au"),
    ("titanium", "ti"),
];
const ROMAN: [&str; 7] = ["i", "ii", "iii", "iv", "v", "vi", "vii"];

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Ion {
    metal: usize,
    charge: usize,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Ion> {
    let short = squeezed(query);
    let metals = 0..METALS.len();
    let ions = metals.flat_map(|metal| all(&short, metal).map(|(.., ion)| ion).collect::<Vec<_>>());
    ions.collect()
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Ion) -> Option<(usize, usize)> {
    let (short, from) = squeezed_from(text);
    let (start, end, _) = all(&short, asked.metal).find(|(.., ion)| ion == asked)?;
    let last = from[end - 1];
    Some((from[start], last + text[last..].chars().next()?.len_utf8()))
}

/// The ions of a metal in a text that was squeezed.
fn all(short: &str, metal: usize) -> impl Iterator<Item = (usize, usize, Ion)> {
    let (name, symbol) = METALS[metal];
    let places = [name, symbol]
        .into_iter()
        .flat_map(move |written| short.match_indices(written));
    places.filter_map(move |(start, written)| {
        let rest = &short[start + written.len()..];
        if short[..start].ends_with(char::is_alphanumeric) {
            return None;
        }
        let (charge, rest) = roman(rest).or_else(|| typed(rest))?;
        Some((start, short.len() - rest.len(), Ion { metal, charge }))
    })
}

/// "(ii)" and " (ii)"
fn roman(text: &str) -> Option<(usize, &str)> {
    let text = text.strip_prefix(' ').unwrap_or(text);
    let (number, rest) = text.strip_prefix('(')?.split_once(')')?;
    let at = ROMAN.iter().position(|r| *r == number.trim())?;
    Some((at + 1, rest))
}

/// "^2+", "2+" and " 2+". In "CO2+H2O" something is added.
fn typed(text: &str) -> Option<(usize, &str)> {
    let text = text.strip_prefix(' ').unwrap_or(text);
    let text = text.strip_prefix('^').unwrap_or(text);
    let charge = text.chars().next()?.to_digit(10)?;
    let rest = text[1..].strip_prefix('+')?;
    let ends = !rest.starts_with(char::is_alphanumeric);
    (ends && (1..8).contains(&charge)).then_some((charge as usize, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ion_is_found_by_its_name_and_its_sign() {
        for (query, text, yes) in [
            ("iron(II)", "Fe²⁺ is green", true),
            ("iron (ii)", "$Fe^{2+}$ is green", true),
            ("iron(III) oxide", "with Fe(III) in it", true),
            ("Fe2+", "iron(II) is green", true),
            ("fe3+", "iron (III) is brown", true),
            ("copper(II)", "Cu2+ is blue", true),
            ("iron(II)", "Fe³⁺ is brown", false),
            ("iron(II)", "iron(III) is brown", false),
            ("cobalt(II)", "CO2+H2O", false),
            ("tin(II)", "martin (II)", false),
        ] {
            let found = asked(query).iter().any(|i| find(text, i).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in [
            "",
            "iron",
            "iron 2",
            "iron(x)",
            "fe(",
            "é(ii)",
            "tin",
            "co2+h2o",
            "lead 2 é",
        ] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é with Fe²⁺ é";
        let (from, to) = find(text, &asked("iron(II)")[0]).unwrap();
        assert_eq!(&text[from..to], "Fe²⁺");
    }
}
