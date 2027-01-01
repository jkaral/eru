//! Cases, studies and terms that are written the same way, each below its name: "Hyde v Wrench [1840]" with
//! "Facts: …" and "Held: …", and then the next. The name is the question, and the lines below it belong
//! together.

use super::title;
use crate::practise::written::point;

/// No label and no name is longer.
const LONGEST_LABEL: usize = 30;
const LONGEST_NAME: usize = 100;

/// "Facts" in "**Facts:** the buyer offered less", in small letters.
pub fn label(line: &str) -> Option<String> {
    let line = line.trim_start_matches(['-', '*', '_', ' ', '\t', '•']);
    let (name, text) = line.split_once(':')?;
    let name = name.trim_end_matches(['*', '_']);
    // "A: Mit Milch?" is someone who speaks.
    let is_name = (2..=LONGEST_LABEL).contains(&name.chars().count())
        && name.split_whitespace().count() <= 3
        && name.starts_with(char::is_uppercase)
        && name
            .chars()
            .all(|c| c.is_alphabetic() || " -/'’()".contains(c));
    let text = text.trim_start_matches(['*', '_']);
    (is_name && text.starts_with([' ', '\t']) && !text.trim().is_empty())
        .then(|| name.to_lowercase())
}

/// Where the names are. Empty when the note isn't written that way.
pub fn names<'a>(lines: &[(&'a str, bool)]) -> Vec<(usize, &'a str)> {
    let filled: Vec<usize> = (0..lines.len())
        .filter(|at| !lines[*at].0.trim().is_empty())
        .collect();
    let label_at = |i: usize| {
        let (line, code) = lines[*filled.get(i)?];
        label(line).filter(|_| !code)
    };
    let mut out: Vec<(usize, &str)> = vec![];
    let mut first: Option<String> = None;
    for (i, at) in filled.iter().enumerate() {
        let (line, code) = lines[*at];
        let words = line.trim().trim_matches(['*', '_']);
        let is_name = !code
            && title(line).is_none()
            && point(line).is_none()
            && label(line).is_none()
            && words.chars().count() <= LONGEST_NAME
            && words.starts_with(|c: char| c.is_alphanumeric() && !c.is_lowercase())
            && !words.ends_with(['.', ':', '?', '!', ',', ';', '|']);
        let (Some(below), Some(_)) = (label_at(i + 1), label_at(i + 2)) else {
            continue;
        };
        if !is_name {
            continue;
        }
        // The title of the note can stand above the first one, with "Date: …" below it.
        match &first {
            Some(first) if *first != below && out.len() == 1 => out.clear(),
            Some(first) if *first != below => return vec![],
            _ => {}
        }
        if out.iter().any(|(_, name)| *name == words) {
            return vec![];
        }
        first = Some(below);
        out.push((*at, words));
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::marked_up;
    use super::*;

    fn found(note: &str) -> Vec<&str> {
        let lines: Vec<(&str, bool)> = marked_up(note).collect();
        names(&lines).into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn cases_are_known_by_what_stands_below_their_names() {
        let wanted = ["Carlill v Smoke Ball Co [1893]", "Hyde v Wrench [1840]"];
        for note in [
            "Carlill v Smoke Ball Co [1893]\nFacts: an ad\nHeld: an offer\nHyde v Wrench [1840]\nFacts: less\nHeld: ended\n",
            "# Cases\n\n**Carlill v Smoke Ball Co [1893]**\n**Facts:** an ad\n- **Held**: an offer\n\n**Hyde v Wrench [1840]**\n\n**Facts:** less\n**Held:** ended\n",
            "Contracts\nName: Anna\nDate: 3 March\nCarlill v Smoke Ball Co [1893]\nFacts: an ad\nHeld: an offer\nHyde v Wrench [1840]\nFacts: less\nHeld: ended\n",
        ] {
            assert_eq!(found(note), wanted, "{note}");
        }
    }

    #[test]
    fn other_notes_have_no_cases() {
        for note in [
            "",
            "Hyde v Wrench\nFacts: less\nHeld: ended\n",
            "Anna\nFacts: less\nHeld: ended\nBen\nAge: 12\nHeight: 160 cm\nCid\nFacts: more\nHeld: no\n",
            "It was a cold day.\nFacts: less\nHeld: ended\nIt rained.\nFacts: less\nHeld: ended\n",
            "Anna\nFacts: less\nAnd a text\nBen\nFacts: more\nAnd a text\n",
            "```\nA\nFacts: less\nHeld: ended\nB\nFacts: less\nHeld: ended\n```\n",
        ] {
            assert!(found(note).is_empty(), "{note}: {:?}", found(note));
        }
    }
}
