//! Exams and their keys: "(4 marks)" behind a question and the empty lines for an answer say nothing, and
//! "1. B  2. A" below "Answer key" is a letter for each question.

use std::borrow::Cow;

use super::super::parts::marked_up;

const UNITS: [&str; 18] = [
    "mark", "marks", "point", "points", "pt", "pts", "punkt", "punkte", "p", "punto", "puntos",
    "punti", "pontos", "punten", "pkt", "pkte", "be", "bp",
];
/// A shorter line of "___" is there to part two texts.
const LINE_TO_FILL_IN: usize = 15;

/// The text of an exam without what its questions are worth, and without the lines to write on.
pub fn without_marks(text: &str) -> Cow<'_, str> {
    if !text.contains("___") && !text.contains([')', ']']) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    for (line, code) in marked_up(text) {
        let words = line.trim_end();
        let is_to_fill_in =
            words.trim().len() >= LINE_TO_FILL_IN && words.trim().chars().all(|c| c == '_');
        if code || !is_to_fill_in && marks(words).is_none() {
            out += line;
        } else if let Some(front) = marks(words) {
            out += &front;
            out += &line[words.len()..];
        }
    }
    out.into()
}

/// "Explain osmosis. (4 marks)", "**What is a gene? [2 points]**": what is in front of it, with its stars.
fn marks(line: &str) -> Option<String> {
    let bare = line.trim_end_matches(['*', '_', ' ']);
    let inside = bare.strip_suffix([')', ']'])?;
    let from = inside.rfind(['(', '['])?;
    let (front, worth) = (&line[..from], inside[from + 1..].trim());
    let unit = worth.trim_start_matches(|c: char| c.is_ascii_digit() || " .½/+".contains(c));
    let has_number = worth.starts_with(|c: char| c.is_ascii_digit());
    let is_unit = UNITS.contains(&unit.trim_end_matches('.').to_lowercase().as_str());
    let front = front.trim_end();
    // "He won the last game (3 points)" is a text.
    let said = front.trim_end_matches(['*', '_']);
    let is_asked = said.ends_with(['?', '.', ':', '!', '？', '؟'])
        || unit.to_lowercase().starts_with("mark")
        || said.ends_with(|c: char| c.is_ascii_digit());
    // "**What is a gene? (2 marks)**"
    let is_open = !front.matches("**").count().is_multiple_of(2);
    let stars = if is_open { "**" } else { "" };
    let is_it = has_number && is_unit && is_asked && !said.trim().is_empty();
    is_it.then(|| format!("{front}{stars}"))
}

/// The same right behind the number of a question: "Aufgabe 2 (4 Punkte): Nennen Sie …" and "Question 3 [5 marks]".
pub fn without_worth_in_front(rest: &str) -> &str {
    let inside = rest.trim_start_matches(['*', '_', ' ']);
    let inside = inside.strip_prefix(['(', '[']);
    let Some((worth, after)) = inside.and_then(|i| i.split_once([')', ']'])) else {
        return rest;
    };
    let unit = worth.trim_start_matches(|c: char| c.is_ascii_digit() || " .,½/+".contains(c));
    let is_unit = UNITS.contains(&unit.trim_end_matches('.').to_lowercase().as_str());
    let has_number = worth.trim_start().starts_with(|c: char| c.is_ascii_digit());
    if has_number && is_unit { after } else { rest }
}

/// "1. B  2. A", "1-b, 2-a" and "1B 2A" on as many lines as it takes: the letter of each question.
pub fn key(lines: &[(&str, bool)]) -> Option<Vec<(u32, char)>> {
    let mut out: Vec<(u32, char)> = vec![];
    for (line, code) in lines {
        let mut left = line.trim();
        if *code {
            return None;
        }
        while !left.is_empty() {
            let after = left.trim_start_matches(|c: char| c.is_ascii_digit());
            let number = left[..left.len() - after.len()].parse().ok()?;
            let after =
                after.trim_start_matches([' ', '.', ')', '-', '–', ':', '=', '\t', '(', '*']);
            let letter = after.chars().next().filter(char::is_ascii_alphabetic)?;
            left = after[1..].trim_start_matches([')', '.', '*']);
            if left.starts_with(char::is_alphanumeric) || out.iter().any(|(n, _)| *n == number) {
                return None;
            }
            out.push((number, letter.to_ascii_lowercase()));
            left = left.trim_start_matches([' ', ',', ';', '\t', '|']);
        }
    }
    (out.len() >= 2).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_question_is_worth_says_nothing() {
        for (line, wanted) in [
            ("1. What is ATP? (1 mark)\n", "1. What is ATP?\n"),
            ("Explain osmosis. [4 marks]", "Explain osmosis."),
            ("Nenne zwei Gase. (2 P.)\n", "Nenne zwei Gase.\n"),
            ("Question 1 (5 pts)\n", "Question 1\n"),
            ("**Why?** (2.5 points)\n", "**Why?**\n"),
            ("**Why? (2 marks)**\n", "**Why?**\n"),
            (
                "What is ATP?\n____________________\nNext\n",
                "What is ATP?\nNext\n",
            ),
        ] {
            assert_eq!(without_marks(line), wanted);
        }
        for line in [
            "They won the last game (3 points)\n",
            "See the book. (p. 4)\n",
            "Cells divide. [2]\n",
            "One\n___\nTwo\n",
            "```\nf(x) (4 marks)\n```\n",
            "(4 marks)\n",
        ] {
            assert_eq!(without_marks(line), line);
        }
    }

    #[test]
    fn a_key_has_a_letter_for_each_question() {
        let all = |text: &str| {
            let lines: Vec<(&str, bool)> = text.lines().map(|l| (l, false)).collect();
            key(&lines)
        };
        for text in ["1. B  2. A", "1-b, 2-a", "1B\n2A\n", "1) **B**; 2) (A)"] {
            assert_eq!(all(text), Some(vec![(1, 'b'), (2, 'a')]), "{text}");
        }
        for text in [
            "",
            "1. B",
            "1. Because 2. A",
            "1. B 1. A",
            "See above",
            "1. 2. A",
        ] {
            assert_eq!(all(text), None, "{text}");
        }
    }
}
