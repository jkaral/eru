//! Questions on slides whose answer is on the next one: a slide called "Answer", or the same choices again
//! with the right one marked.

use super::apart::choice;

const NAMES: [&str; 12] = [
    "answer",
    "answers",
    "the answer",
    "solution",
    "solutions",
    "antwort",
    "lösung",
    "réponse",
    "respuesta",
    "solución",
    "resposta",
    "risposta",
];
/// A slide with more words explains something, even when its title is a question.
const LONGEST: usize = 80;
/// What the teacher said stands behind this line, and can have the answer in it.
const NOTES: &str = "Speaker notes:";

/// The question on `slide` and its answer on the `next` one.
pub fn question(slide: &str, next: &str) -> Option<(String, String)> {
    let (one, two) = (lines(slide), lines(next));
    let (title, answer) = (*one.first()?, *two.first()?);
    let asks = one
        .iter()
        .any(|l| l.trim_end_matches('*').ends_with(['?', '？']));
    let choices = one.iter().filter(|l| choice(l).is_some()).count();
    let words = |lines: &[&str]| lines.iter().flat_map(|l| l.split_whitespace()).count();
    if !(asks || choices > 1) || words(&one) > LONGEST {
        return None;
    }
    let front = one.join("\n");
    // "Answer" or "Answer: B"
    let (name, behind) = answer.split_once(':').unwrap_or((answer, ""));
    if NAMES.contains(&name.trim().to_lowercase().as_str()) {
        let mut back = vec![behind.trim()];
        back.extend(&two[1..]);
        return Some((front, back.join("\n").trim().to_string()));
    }
    if title != answer || choices < 2 {
        return None;
    }
    // "B. Makes ATP ✓" and what is only on the second slide.
    let is_new = |line: &&&str| !one.contains(*line);
    let back: Vec<&str> = two.iter().filter(is_new).copied().collect();
    let marked = back.iter().filter(|l| choice(l).is_some()).count();
    let same = two.iter().filter(|l| choice(l).is_some()).count();
    let is_answer = !back.is_empty() && marked <= 1 && same <= choices;
    is_answer.then(|| (front, back.join("\n")))
}

fn lines(slide: &str) -> Vec<&str> {
    let lines = slide.lines().map(|l| l.trim_start_matches('#').trim());
    let lines = lines.take_while(|l| *l != NOTES);
    lines.filter(|l| !l.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_slide_has_the_answer() {
        let asked = "# What makes ATP?\n\nA. Ribosome\nB. Mitochondrion";
        for (slide, next, answer) in [
            (asked, "# Answer\n\nB", "B"),
            (
                asked,
                "# Answer: B\n\nIt breaks sugar down",
                "B\nIt breaks sugar down",
            ),
            (
                asked,
                "# What makes ATP?\n\nA. Ribosome\nB. Mitochondrion ✓",
                "B. Mitochondrion ✓",
            ),
            (
                asked,
                "# What makes ATP?\n\nB. Mitochondrion\nIt burns sugar",
                "It burns sugar",
            ),
            ("# Which base is only in RNA?", "Solution\nUracil", "Uracil"),
        ] {
            let found = question(slide, next);
            assert_eq!(found.map(|f| f.1).as_deref(), Some(answer), "{next}");
        }
        for (slide, next) in [
            (
                "# Why do cells divide?\n\nThey grow",
                "# Why do cells divide?\n\nThey heal",
            ),
            ("# Mitosis\n\nTwo cells", "# Answer\n\nB"),
            (asked, asked),
            (asked, "# Ribosomes\n\nThey make proteins"),
            (asked, "# What makes ATP?\n\nA. Light ✓\nB. Salt ✓"),
            ("", ""),
        ] {
            assert_eq!(question(slide, next), None, "{next}");
        }
    }
}
