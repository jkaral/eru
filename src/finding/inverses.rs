//! "Arcsin", "sin⁻¹" and "inverse sine" are one function, and "A inverse" is A⁻¹.

const FUNCTIONS: [(&str, &str); 9] = [
    ("sin", "sine"),
    ("cos", "cosine"),
    ("tan", "tangent"),
    ("sec", "secant"),
    ("csc", "cosecant"),
    ("cot", "cotangent"),
    ("sinh", "hyperbolic sine"),
    ("cosh", "hyperbolic cosine"),
    ("tanh", "hyperbolic tangent"),
];

/// The name of what is turned around: "sin", or "a" for a matrix.
pub fn asked(query: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for (.., name) in all(query) {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// Where it stands in a text.
pub fn find(text: &str, name: &str) -> Option<(usize, usize)> {
    let mut found = all(text).filter(|(.., n)| n == name);
    found.next().map(|(from, to, _)| (from, to))
}

/// The words of a text, with the inverse that starts at each of them.
fn all(text: &str) -> impl Iterator<Item = (usize, usize, String)> {
    let mut before = ' ';
    let starts = text.char_indices().filter(move |(_, c)| {
        let is_start = c.is_ascii_alphabetic() && !before.is_alphanumeric();
        before = *c;
        is_start
    });
    starts.filter_map(move |(from, _)| {
        let (long, name) = inverse_at(&text[from..])?;
        Some((from, from + long, name))
    })
}

fn inverse_at(text: &str) -> Option<(usize, String)> {
    let word = word(text);
    let lower = word.to_ascii_lowercase();
    let rest = &text[word.len()..];
    let known = |name: &str| {
        let mut all = FUNCTIONS.iter();
        all.find(|(short, long)| *short == name || *long == name)
            .map(|(short, _)| short.to_string())
    };
    // "arcsin", "arc sin" and "arsinh"
    if let Some(name) = lower.strip_prefix("arc").or(lower.strip_prefix("ar")) {
        let (name, more) = match name {
            "" if lower == "arc" => {
                let next = self::word(rest.strip_prefix(' ')?);
                (next.to_ascii_lowercase(), next.len() + 1)
            }
            name => (name.to_string(), 0),
        };
        if let Some(name) = known(&name) {
            return Some((word.len() + more, name));
        }
    }
    if lower == "inverse" {
        let next = self::word(rest.strip_prefix(' ')?);
        let name = known(&next.to_ascii_lowercase())?;
        return Some((word.len() + 1 + next.len(), name));
    }
    // "f inverse of x" is one too, but "a inverse" needs its capital on a page to be a matrix.
    let name = known(&lower).or_else(|| (lower.len() == 1).then(|| lower.clone()))?;
    let ends = [
        "⁻¹",
        "^-1",
        "^{-1}",
        "^−1",
        "^{−1}",
        "^(-1)",
        "<sup>-1</sup>",
        " inverse",
    ];
    let end = ends.iter().find(|end| rest.starts_with(**end))?;
    let after = &rest[end.len()..];
    // "s⁻¹" stands behind a unit: "5 s⁻¹", and "m^-10" is another power.
    (!after.starts_with(char::is_alphanumeric) || *end == "⁻¹")
        .then(|| (word.len() + end.len(), name))
}

fn word(text: &str) -> &str {
    let end = text.find(|c: char| !c.is_ascii_alphabetic());
    &text[..end.unwrap_or(text.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_inverse_is_found_by_its_other_names() {
        for (query, text, yes) in [
            ("arcsin", "so sin⁻¹(x) is", true),
            ("arcsin", "so $\\sin^{-1} x$ is", true),
            ("inverse sine", "so arcsin(x) is", true),
            ("tan inverse", "so \\arctan x is", true),
            ("sin^-1", "the inverse sine", true),
            ("a inverse", "then A⁻¹ exists", true),
            ("A^-1", "then $A^{-1}$ exists", true),
            ("f inverse", "then f⁻¹(x)", true),
            ("arcsin", "so cos⁻¹(x) is", false),
            ("arcsin", "so sin(x) is", false),
            ("a inverse", "then B⁻¹ exists", false),
            ("inverse sine", "an inverse relation", false),
        ] {
            let found = asked(query).iter().any(|n| find(text, n).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in [
            "", "arc", "arch", "inverse", "é⁻¹", "area", "arc é", "m^-10",
        ] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é so sin⁻¹ é";
        let (from, to) = find(text, &asked("arcsin")[0]).unwrap();
        assert_eq!(&text[from..to], "sin⁻¹");
    }
}
