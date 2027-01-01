//! Questions on slides whose answer is on the next one: a slide called "Answer", or the same choices again
//! with the right one marked.

use super::super::ASKS;
use super::answer;
use super::apart::choice;

const NAMES: [&str; 16] = [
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
    "antwoord",
    "oplossing",
    "soluzione",
    "solução",
];
/// A slide with more words explains something, even when its title is a question.
const LONGEST: usize = 80;
/// What the teacher said stands behind this line, and can have the answer in it.
const NOTES: &str = "Speaker notes:";

/// The question on `slide` and its answer on the `next` one.
pub fn question(slide: &str, next: &str) -> Option<(String, String)> {
    let (one, two) = (lines(slide), lines(next));
    let (title, answer) = (*one.first()?, *two.first()?);
    let asks = one.iter().any(|l| l.trim_end_matches('*').ends_with(ASKS));
    let choices = one.iter().filter(|l| choice(l).is_some()).count();
    let words = |lines: &[&str]| lines.iter().flat_map(|l| l.split_whitespace()).count();
    let front = one.join("\n");
    if one.len() > 1 && two.len() > 1 && words(&one) <= LONGEST && is_solution_of(answer, title) {
        return Some((front, two[1..].join("\n")));
    }
    if !(asks || choices > 1) || words(&one) > LONGEST {
        return None;
    }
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

/// "Example 1: solution", "Example 1 (Answer)" and "Solution to example 1" behind a slide called "Example 1".
fn is_solution_of(name: &str, title: &str) -> bool {
    let (name, title) = (name.to_lowercase(), title.to_lowercase());
    let Some((before, after)) = name.split_once(title.trim_end_matches([':', '.'])) else {
        return false;
    };
    // "Example 1" isn't "Example 12".
    if after.starts_with(char::is_alphanumeric) {
        return false;
    }
    let sides = [before, after].map(|s| s.trim_matches(|c: char| !c.is_alphabetic()));
    let [before, after] = sides;
    let before = [" to", " for", " zu", " de"]
        .iter()
        .find_map(|end| before.strip_suffix(end))
        .unwrap_or(before);
    before.is_empty() && NAMES.contains(&after) || after.is_empty() && NAMES.contains(&before)
}

/// A question with its answer on the same slide: "Answer: B" below it, or "False: …" below "True or false?"
/// and a sentence.
pub fn on_one(slide: &str) -> Option<(String, String)> {
    let all = lines(slide);
    if all.iter().flat_map(|l| l.split_whitespace()).count() > LONGEST {
        return None;
    }
    let title = all.first()?.to_lowercase();
    let has_verdict = title.starts_with("true or false") && all.len() > 2;
    let is_answer = |line: &str| {
        let word = line.split(|c: char| !c.is_alphabetic()).next();
        let is_verdict =
            word.is_some_and(|w| ["true", "false"].contains(&w.to_lowercase().as_str()));
        // "A: HCl" is the first choice.
        let is_word = word.is_some_and(|w| w.chars().count() > 1);
        has_verdict && is_verdict || is_word && answer(line).is_some_and(|a| !a.is_empty())
    };
    let first = if has_verdict { 2 } else { 1 };
    let at = first + all.get(first..)?.iter().position(|l| is_answer(l))?;
    let (front, back) = all.split_at(at);
    let asks = front.iter().any(|l| l.ends_with(ASKS))
        || front.iter().filter(|l| choice(l).is_some()).count() > 1;
    // A few questions on one slide.
    let is_one = back[1..]
        .iter()
        .all(|l| !is_answer(l) && !l.ends_with(ASKS));
    (asks && is_one).then(|| {
        let start = answer(back[0]).filter(|_| !has_verdict).unwrap_or(back[0]);
        let more = back[1..].iter().copied();
        let back: Vec<&str> = std::iter::once(start).chain(more).collect();
        (front.join("\n"), back.join("\n"))
    })
}

fn lines(slide: &str) -> Vec<&str> {
    let lines = slide
        .lines()
        .map(|l| l.trim_start_matches(['#', '•', ' ']).trim());
    let lines = lines.take_while(|l| *l != NOTES);
    lines.filter(|l| !l.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slide_can_have_its_own_answer() {
        for (slide, front, back) in [
            (
                "# True or false?\n\nSputnik was American.\n\nFalse: it was Soviet.",
                "True or false?\nSputnik was American.",
                "False: it was Soviet.",
            ),
            (
                "Which one is a base?\n\n• A. HCl\n• B. NaOH\n\nAnswer: B",
                "Which one is a base?\nA. HCl\nB. NaOH",
                "B",
            ),
        ] {
            assert_eq!(on_one(slide), Some((front.into(), back.into())));
        }
        for slide in [
            "",
            "# Which one is a base?\n\nA. HCl\nB. NaOH",
            "# Two of them\n\nWhat is 1 + 1?\nAnswer: 2\nWhat is 1 + 2?\nAnswer: 3",
            "# True or false?\n\nTrue",
            "# True love\n\nIt is real\nFalse friends are not",
            "# Answers\n\nAnswer: B",
        ] {
            assert_eq!(on_one(slide), None, "{slide}");
        }
    }

    #[test]
    fn the_next_slide_can_be_called_the_solution_of_this_one() {
        let slide = "# Example 1\n\nFind the speed of the car.";
        for name in [
            "Example 1: solution",
            "Example 1 (Solution)",
            "Solution to Example 1",
            "Example 1 – Answer",
        ] {
            let found = question(slide, &format!("# {name}\n\nv = 50 km/h"));
            let wanted = ("Example 1\nFind the speed of the car.", "v = 50 km/h");
            assert_eq!(found, Some((wanted.0.into(), wanted.1.into())), "{name}");
        }
        for name in [
            "Example 12: solution",
            "Example 1",
            "Example 1 (cont.)",
            "Example 2: solution",
        ] {
            assert_eq!(
                question(slide, &format!("# {name}\n\nv = 50 km/h")),
                None,
                "{name}"
            );
        }
    }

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
