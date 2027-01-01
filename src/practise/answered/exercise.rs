//! Exercises with their solution: "## Problem 1" with "### Solution" below it, and "**Example 2.** …"
//! with "**Solution.** …". The problem is the question, however short its solution is. On a worksheet
//! it can have only a number: "3. Define osmosis." with "Answer: …" below it.

use super::super::shown_line;
use super::super::written::{Written, add, tidy};
use super::{Found, is_heading};

const EXERCISES: [&str; 18] = [
    "problem",
    "exercise",
    "example",
    "question",
    "task",
    "aufgabe",
    "übung",
    "beispiel",
    "exercice",
    "exemple",
    "problème",
    "ejercicio",
    "ejemplo",
    "problema",
    "esercizio",
    "esempio",
    "opgave",
    "voorbeeld",
];
const SOLUTIONS: [&str; 22] = [
    "solution",
    "solutions",
    "answer",
    "answers",
    "worked solution",
    "model answer",
    "sample answer",
    "suggested answer",
    "mark scheme",
    "marking scheme",
    "musterlösung",
    "lösung",
    "antwort",
    "réponse",
    "corrigé",
    "solución",
    "respuesta",
    "solução",
    "soluzione",
    "risposta",
    "oplossing",
    "antwoord",
];
const HINTS: [&str; 7] = [
    "hint", "hints", "tip", "hinweis", "indice", "pista", "strategy",
];
/// A longer problem is something to read in the note itself.
const LONGEST: usize = 500;
/// In a PDF, more than this is several things.
const LONGEST_SOLUTION: usize = 1_500;
/// What a solution goes on with after an empty line.
const GOES_ON: [&str; 9] = [
    "so ",
    "so,",
    "thus",
    "then",
    "therefore",
    "hence",
    "also ",
    "∴",
    "⇒",
];

/// A line that begins an exercise, a hint or a solution: the words behind its name, how high it is
/// when it is a heading, and its title when that says more than a number.
struct Label<'a> {
    after: &'a str,
    level: Option<usize>,
    title: String,
}

/// Every exercise in a typed PDF, and the page without them. There everything up to the next one
/// belongs to a solution, because a PDF doesn't say where its parts end.
pub fn in_pdf(page: &str, out: &mut Vec<Written>) -> String {
    let lines: Vec<(&str, bool)> = page.split_inclusive('\n').map(|l| (l, false)).collect();
    let mut rest = String::new();
    let mut at = 0;
    while at < lines.len() {
        let found = exercise(&lines[at..], true);
        let found = found.filter(|(_, back, _)| back.chars().count() <= LONGEST_SOLUTION);
        if let Some((front, back, long)) = found
            && add(out, &front, &back, false)
        {
            at += long;
            continue;
        }
        rest += lines[at].0;
        at += 1;
    }
    rest
}

/// The number of a point, and its words.
fn numbered((line, code): (&str, bool)) -> Option<(usize, &str)> {
    let line = line.trim_start_matches(['*', '_', ' ']);
    let (number, words) = line.split_once(['.', ')'])?;
    let words = words.trim_start_matches(['*', '_']);
    (!code && words.starts_with([' ', '\t'])).then_some((number.parse().ok()?, words.trim()))
}

/// `to_next`: does everything up to the next exercise belong to the solution?
pub fn exercise(lines: &[(&str, bool)], to_next: bool) -> Option<Found> {
    let first = *lines.first()?;
    let number = numbered(first);
    let start = label(first, &EXERCISES).or_else(|| {
        Some(Label {
            after: number?.1,
            level: None,
            title: String::new(),
        })
    })?;
    let is_start = |line: (&str, bool)| {
        let next = numbered(line).map(|(n, _)| n);
        let is_next = number.is_some_and(|(n, _)| next == n.checked_add(1));
        // "Frage: …" has its own answer, also right below an example.
        let asks = !line.1 && super::question(line.0).is_some();
        is_next || asks || label(line, &EXERCISES).is_some()
    };
    let mut front = vec![start.after];
    let mut hint: Vec<&str> = vec![];
    let mut in_hint = false;
    let mut at = 1;
    let solution = loop {
        let line = *lines.get(at)?;
        if let Some(solution) = label(line, &SOLUTIONS) {
            break solution;
        }
        // Code and pictures can't be shown in a question.
        if is_start(line) || !in_hint && (line.1 || line.0.contains("![")) {
            return None;
        }
        at += 1;
        if let Some(found) = label(line, &HINTS) {
            in_hint = true;
            hint.push(found.after);
        } else if is_heading(line.0) {
            return None;
        } else if in_hint {
            hint.push(line.0);
        } else {
            front.push(line.0);
        }
    };
    // "## Answers" below a list belongs to all of it.
    if number.is_some() && solution.level.is_some() {
        return None;
    }
    at += 1;
    let front = tidy(&front);
    let front = match (start.title.as_str(), front.as_str()) {
        ("", _) => front,
        (title, "") => title.to_string(),
        (title, _) if title.ends_with(['?', '.', '!', ':']) => format!("{title}\n{front}"),
        (title, _) => format!("{title}: {front}"),
    };
    if front.chars().count() > LONGEST {
        return None;
    }

    let mut back = vec![solution.after];
    let mut has_text = says(solution.after);
    while let Some(&(line, code)) = lines.get(at) {
        let is_next = || {
            is_heading(line) && level_of(line) <= solution.level.unwrap_or(usize::MAX)
                || is_start((line, code))
        };
        if !code && (is_next() || is_rule(line)) {
            break;
        }
        // A solution under a heading goes on until the next one.
        if !to_next && solution.level.is_none() && has_text && line.trim().is_empty() {
            let below = lines[at..].iter().position(|l| !l.0.trim().is_empty());
            let next = below.map(|below| lines[at + below]);
            if !next.is_some_and(|(line, code)| code || goes_on(line)) {
                break;
            }
        }
        has_text |= says(line);
        back.push(line);
        at += 1;
    }
    while at > 1 && lines[at - 1].0.trim().is_empty() {
        at -= 1;
        back.pop();
    }
    // The first line stood behind "Solution:", so it says nothing about how far the others are
    // indented.
    let is_apart = back.get(1).is_some_and(|line| line.trim().is_empty());
    let gap = if is_apart { "\n\n" } else { "\n" };
    let back = format!("{}{gap}{}", back[0], tidy(&back[1..]));
    let mut back = back.trim().to_string();
    if !has_text || is_blank(&back) {
        return None;
    }
    let hint = tidy(&hint);
    if !hint.is_empty() {
        back += &format!("\n\nHint: {hint}");
    }
    Some((front, back, at))
}

fn says(text: &str) -> bool {
    text.contains(char::is_alphanumeric)
}

/// A solution the student still has to write.
fn is_blank(text: &str) -> bool {
    let text = text.trim_matches(|c: char| !c.is_alphanumeric());
    ["todo", "to do", "tbd", "see book", "later"].contains(&text.to_lowercase().as_str())
}

fn level_of(line: &str) -> usize {
    let line = line.trim_start();
    line.len() - line.trim_start_matches('#').len()
}

fn is_rule(line: &str) -> bool {
    let line = line.trim();
    line.len() >= 3
        && ["-", "*", "_"]
            .iter()
            .any(|c| line.replace(c, "").is_empty())
}

fn goes_on(line: &str) -> bool {
    let line = line.trim_start();
    let lower = line.to_lowercase();
    line.starts_with('$')
        || line.starts_with("\\")
        || line.contains('=') && !line.starts_with("**")
        || GOES_ON.iter().any(|word| lower.starts_with(word))
}

/// "## Problem 2.1: Projectiles", "**Example 3.** Find x", "Solution: x = 2".
fn label<'a>((line, code): (&'a str, bool), names: &[&str]) -> Option<Label<'a>> {
    if code {
        return None;
    }
    let line = line.trim();
    let is_heading = is_heading(line);
    let level = is_heading.then(|| level_of(line));
    let words = line.trim_start_matches(['#', '*', '_', ' ', '>']);
    let is_bold = line.starts_with("**") || line.starts_with("__");
    let lower = words.to_lowercase();
    // Small and capital letters of these names are as long as each other.
    let name = names
        .iter()
        .filter(|name| lower.starts_with(**name) && words.is_char_boundary(name.len()))
        .max_by_key(|name| name.len())?;
    let after = &words[name.len()..];
    if after.starts_with(char::is_alphanumeric) {
        return None;
    }
    let bare = after.trim_start();
    let number = bare
        .find(|c: char| !c.is_ascii_digit() && !".()".contains(c))
        .unwrap_or(bare.len());
    let has_number = bare[..number].contains(|c: char| c.is_ascii_digit());
    let (number, rest) = if has_number {
        // "Problem 2a"
        let rest = &bare[number..];
        let part = rest.chars().next().filter(char::is_ascii_lowercase);
        let part = part.filter(|_| !rest[1..].starts_with(char::is_alphanumeric));
        let long = number + part.map_or(0, char::len_utf8);
        (&bare[..long], &bare[long..])
    } else {
        ("", bare)
    };
    let after_worth = super::exam::without_worth_in_front(rest);
    let has_worth = after_worth.len() < rest.len();
    let rest = after_worth;
    let sign = rest.trim_start_matches(['*', '_', ' ']);
    let has_sign = has_worth
        || number.ends_with(['.', ')'])
        || sign.starts_with([':', '.', ')', '–', '—'])
        || rest.starts_with(" - ");
    let text = sign
        .trim_start_matches([':', '.', ')', '–', '—', '-'])
        .trim_start_matches(['*', '_'])
        .trim();
    if is_heading {
        // "Example of osmosis" and "Solution chemistry" are names of their own.
        if !text.is_empty() && !has_sign && !has_number {
            return None;
        }
        let title = shown_line(text.trim_matches(['(', ')']));
        return Some(Label {
            after: "",
            level,
            title,
        });
    }
    // In a text, "Example 2 shows this" and "Solution of sugar" go on.
    let is_label = has_sign || text.is_empty() || is_bold && closes_bold(line, text);
    is_label.then(|| Label {
        after: text,
        level,
        title: String::new(),
    })
}

/// "**Problem 1** Find x": the stars end before the text.
fn closes_bold(line: &str, text: &str) -> bool {
    let front = &line[..line.len() - text.len()];
    front.trim_end().ends_with(['*', '_'])
}

#[cfg(test)]
mod tests {
    use super::super::super::parts::marked_up;
    use super::*;

    fn found(note: &str) -> Option<(String, String)> {
        let lines: Vec<(&str, bool)> = marked_up(note).collect();
        exercise(&lines, false).map(|(front, back, _)| (front, back))
    }

    #[test]
    fn a_problem_is_asked_with_its_solution_as_the_answer() {
        for note in [
            "## Problem 1\nFind x.\n\n### Solution\nx = 2\n\n## Problem 2\nFind y.\n",
            "## Exercise 1.2\n\nFind x.\n\n## Answer\n\nx = 2\n",
            "**Example 1.** Find x.\n\n**Solution.** x = 2\n\nAnother subject.",
            "**Problem 2a** Find x.\n**Solution:** x = 2\n**Problem 2b** Find y.",
            "Example 3: Find x.\nSolution: x = 2\n",
            "### Aufgabe 3\nFind x.\n**Lösung:** x = 2\n",
            "## Problem 1\n\nFind x.\n\n---\n"
                .replace("---", "#### Solution:\n\nx = 2\n\n---")
                .as_str(),
        ] {
            assert_eq!(
                found(note),
                Some(("Find x.".into(), "x = 2".into())),
                "{note}"
            );
        }
        let titled =
            "## Problem 1: The ramp\nHow fast is it?\n### Hint\nEnergy.\n### Solution\n3 m/s";
        assert_eq!(
            found(titled),
            Some((
                "The ramp: How fast is it?".into(),
                "3 m/s\n\nHint: Energy.".into()
            ))
        );
    }

    #[test]
    fn what_an_exercise_is_worth_and_the_next_question_stay_out() {
        for note in [
            "Aufgabe 1 (4 Punkte): Find x.\nLösung: x = 2\nAufgabe 2 (4 Punkte): Find y.\nLösung: y = 1\n",
            "Exercice 1 [3 pts] : Find x.\nCorrigé : x = 2\n",
            "**Question 1** (2 marks) Find x.\nSolution: x = 2\n",
            "## Aufgabe 1 (4 P.)\nFind x.\n### Lösung\nx = 2\n",
            "Beispiel: Find x.\nLösung: x = 2\nFrage: What is y?\nAntwort: 1\n",
        ] {
            let wanted = Some(("Find x.".into(), "x = 2".into()));
            assert_eq!(found(note), wanted, "{note}");
        }
        let apart = "Beispiel: Platin.\nFrage: What is y?\nAntwort: 1\n";
        assert_eq!(found(apart), None);
    }

    #[test]
    fn a_solution_can_have_several_paragraphs() {
        let bold = "**Example 1.** Find x.\n**Solution.** Add 1.\n\nSo x = 2.\n\nNew subject.";
        assert_eq!(found(bold).unwrap().1, "Add 1.\n\nSo x = 2.");
        let under =
            "## Problem 1\nFind x.\n### Solution\nAdd 1.\n\nDone.\n#### Check\nYes.\n## Next";
        assert_eq!(found(under).unwrap().1, "Add 1.\n\nDone.\n#### Check\nYes.");
    }

    #[test]
    fn a_worksheet_numbers_its_questions() {
        for note in [
            "3. Find x.\nAnswer: x = 2\n\n4. Find y.\n",
            "3) Find x.\n\n**Solution:** x = 2\n",
            "3. Find x.\n   Answer: x = 2\n4. Find y.\n   Answer: y = 1\n",
        ] {
            assert_eq!(
                found(note),
                Some(("Find x.".into(), "x = 2".into())),
                "{note}"
            );
        }
        for note in [
            "3. Find x.\n4. Find y.\nAnswer: y = 1\n",
            "3. Find x.\nAnswer: ________\n",
            "3.5 litres\nAnswer: no\n",
        ] {
            assert_eq!(found(note), None, "{note}");
        }
    }

    #[test]
    fn a_solution_in_a_pdf_goes_on_to_the_next_problem() {
        let page = "Problem set 2\n\nProblem 1\n\nFind x.\n\nSolution\n\nAdd 1.\n\nThe rest is easy.\n\nProblem 2\n\nFind y.\n";
        let mut out = vec![];
        let rest = in_pdf(page, &mut out);
        let out: Vec<_> = out.iter().map(|c| (&*c.front, &*c.back)).collect();
        assert_eq!(out, [("Find x.", "Add 1.\n\nThe rest is easy.")]);
        assert_eq!(rest, "Problem set 2\n\n\nProblem 2\n\nFind y.\n");
    }

    #[test]
    fn what_is_no_exercise_with_a_solution_stays() {
        for note in [
            "",
            "é",
            "Übung",
            "## Example of osmosis\nA cell in salt.\n### Solution\nWater and salt.",
            "## Problem 1\nFind x.\n\n## Problem 2\nFind y.\n### Solution\ny = 1",
            "## Problem 1\nFind x.\n### Solution\n\n## Problem 2",
            "## Problem 1\nFind x.\n### Solution\nTODO\n",
            "## Problem 1\n![[ramp.png]]\n### Solution\n3 m/s",
            "Example 2 shows this.\nSolution: water with salt in it.",
            "## Problem 1\nFind x.\n### Solution chemistry\nSalt dissolves.",
            "## Problem 1\n### Solution\nx = 2",
        ] {
            let found = found(note).filter(|(front, _)| says(front));
            assert_eq!(found, None, "{note}");
        }
    }
}
