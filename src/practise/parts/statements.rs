//! Theorems and definitions in a maths note: "**Theorem 2.1 (Rolle).** If f is …". Each one is a question
//! of its own, when it says what it is about. The others stay with what comes before them.

const KINDS: [&str; 20] = [
    "theorem",
    "definition",
    "lemma",
    "corollary",
    "proposition",
    "axiom",
    "law",
    "satz",
    "korollar",
    "théorème",
    "définition",
    "lemme",
    "corollaire",
    "axiome",
    "teorema",
    "definición",
    "lema",
    "definizione",
    "stelling",
    "definitie",
];
const DEFINITIONS: [&str; 5] = [
    "definition",
    "définition",
    "definición",
    "definizione",
    "definitie",
];
/// No name is longer.
const LONGEST: usize = 60;

/// What the statement on this line is called, and where its text begins. `above` is the line before it.
pub fn statement<'a>(line: &'a str, above: &str) -> Option<(&'a str, usize)> {
    let start = line.trim_start_matches(['*', '_']);
    let marks = line.len() - start.len();
    let end = start.find(|c: char| !c.is_alphabetic())?;
    let (kind, rest) = start.split_at(end);
    let kind = kind.to_lowercase();
    if marks > 3 || !KINDS.contains(&kind.as_str()) {
        return None;
    }
    let number = rest.trim_start_matches(|c: char| c.is_ascii_digit() || " .".contains(c));
    let has_number = rest[..rest.len() - number.len()].contains(|c: char| c.is_ascii_digit());
    // "Definition of a cell" is the start of a sentence.
    let is_first = above.trim().is_empty() || above.starts_with('#');
    if marks < 2 && !(is_first && (marks > 0 || has_number)) {
        return None;
    }
    let after = number.trim_start_matches(['*', '_', ' ']);
    if let Some((name, _)) = after.strip_prefix('(').and_then(|a| a.split_once(')')) {
        let (from, to) = (
            line.len() - after.len() + 1,
            line.len() - after.len() + 1 + name.len(),
        );
        let whole = &line[marks..=to];
        let name = if whole.contains('*') {
            &line[from..to]
        } else {
            whole
        };
        let text = line[to + 1..].trim_start_matches(['*', '_', '.', ':', ' ']);
        return is_name(&line[from..to]).then_some((name, line.len() - text.len()));
    }
    // A definition has the word it explains in italics or bold.
    let text = after.trim_start_matches(['.', ':', '*', '_', ' ']);
    let at = line.len() - text.len();
    let word = DEFINITIONS
        .contains(&kind.as_str())
        .then(|| marked(text))??;
    is_name(word).then_some((word, at))
}

fn is_name(name: &str) -> bool {
    name.chars().count() <= LONGEST
        && name.chars().filter(|c| c.is_alphabetic()).count() > 2
        && !name.contains('$')
        && !name.starts_with("see ")
}

/// The first words between stars.
fn marked(text: &str) -> Option<&str> {
    let (_, from) = text.split_once('*')?;
    let (word, _) = from.trim_start_matches('*').split_once('*')?;
    let is_close = !word.starts_with(' ') && !word.ends_with(' ');
    is_close.then_some(word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statements_have_names() {
        for (line, wanted) in [
            (
                "**Theorem 2.1 (Rolle).** If f is flat",
                Some(("Theorem 2.1 (Rolle)", "If f is flat")),
            ),
            (
                "**Theorem 2.1** (Mean value): some c",
                Some(("Mean value", "some c")),
            ),
            (
                "**Definition 3.** A space is *compact* if",
                Some(("compact", "A space is *compact* if")),
            ),
            (
                "Definition 3: A **group** is a set",
                Some(("group", "A **group** is a set")),
            ),
            ("**Satz (Pythagoras)**", Some(("Satz (Pythagoras)", ""))),
            // Nothing says what these are about.
            ("**Lemma 2.3.** Every sequence is *bounded*.", None),
            ("**Definition.** Let $a * b * c$ be one", None),
            // Words in a sentence.
            ("Definition of *osmosis*", None),
            ("Law (and order) came later", None),
            ("**Law 3 (2004)** was new", None),
        ] {
            let found = statement(line, "");
            assert_eq!(found.map(|(n, at)| (n, &line[at..])), wanted, "{line}");
        }
        assert_eq!(statement("Lemma 4 (Zorn) a", "as in"), None);
    }
}
