//! Questions with the answer behind them on the same line: "- What is osmosis? Water moves …",
//! "Capital of Peru? (Lima)", "Who was it? → Churchill" and "**What is power?** The chance to …".

use std::collections::HashMap;

use super::super::written::{indent, point, tidy};
use super::super::{ASKS, shown_line};
use super::{Found, has_choices, is_heading};

/// More than this behind a question is a paragraph that begins with one.
const LONGEST: usize = 300;
const LONGEST_QUESTION: usize = 160;
/// What can stand between the two.
const SIGNS: [&str; 10] = ["->", "=>", "→", "⇒", "- ", "– ", "— ", ": ", "= ", ">> "];

/// Every such line, and where it is. One alone can be a question a text asks its reader.
pub fn all(lines: &[(&str, bool)]) -> HashMap<usize, Found> {
    let mut out = HashMap::new();
    for (at, (line, code)) in lines.iter().enumerate() {
        let Some((front, back)) = sides(line).filter(|_| !code) else {
            continue;
        };
        // What is indented below it belongs to the answer.
        let deep = indent(line);
        let is_below = |l: &&(&str, bool)| !l.0.trim().is_empty() && indent(l.0) > deep;
        let more = lines[at + 1..].iter().take_while(is_below).count();
        let below: Vec<&str> = lines[at + 1..=at + more].iter().map(|l| l.0).collect();
        // Smaller questions are asked on their own.
        if below.iter().any(|l| l.contains(ASKS)) {
            continue;
        }
        let back = format!("{back}\n{}", tidy(&below));
        out.insert(at, (front.to_string(), back.trim().to_string(), more + 1));
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

fn sides(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if is_heading(line) || line.starts_with(['|', '>']) {
        return None;
    }
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let number = digits.strip_prefix(['.', ')']).filter(|_| digits != line);
    let in_list = number.and_then(|l| l.strip_prefix(' ')).or(point(line));
    let text = in_list.unwrap_or(line).trim_start();
    // A task, and a link to a page that is called like a question.
    if text.starts_with(['[', '`', '$']) {
        return None;
    }
    let bold = text.strip_prefix("**").and_then(|t| t.find("**"));
    let end = match bold {
        Some(end) if text[2..2 + end].trim_end().ends_with(ASKS) => end + 4,
        _ => {
            let (end, sign) = text.match_indices(ASKS).next()?;
            let end = end + sign.len();
            let signs = text[end..].chars();
            let signs = signs.take_while(|c| "\"”»*_)".contains(*c));
            end + signs.map(char::len_utf8).sum::<usize>()
        }
    };
    let (front, back) = text.split_at(end);
    let is_bold = front.starts_with("**") && front.ends_with("**");
    // "Why??" is something the student doesn't know yet, and "a?b:c" is code.
    if !back.starts_with([' ', '\t']) || front.contains("://") {
        return None;
    }
    let back = back.trim();
    let sign = SIGNS.iter().find_map(|sign| back.strip_prefix(sign));
    let hidden = [("(", ")"), ("||", "||"), (">!", "!<")]
        .iter()
        .find_map(|(a, b)| back.strip_prefix(a)?.strip_suffix(b));
    let answer = sign.or(hidden).unwrap_or(back).trim();
    // In a text, a question can be followed by anything.
    if in_list.is_none() && !is_bold && sign.is_none() && hidden.is_none() {
        return None;
    }
    let words = shown_line(front).split_whitespace().count();
    let is_fine = words >= 2
        && front.chars().count() <= LONGEST_QUESTION
        && back.chars().count() <= LONGEST
        && !back.contains(ASKS)
        && !has_choices(back);
    is_fine.then_some((front, answer))
}

#[cfg(test)]
mod tests {
    use super::super::super::parts::marked_up;
    use super::*;

    fn found(note: &str) -> Vec<(String, String)> {
        let lines: Vec<(&str, bool)> = marked_up(note).collect();
        let mut all: Vec<_> = all(&lines).into_iter().collect();
        all.sort_by_key(|(at, _)| *at);
        let pairs = all.into_iter().map(|(_, (front, back, _))| (front, back));
        pairs.collect()
    }

    #[test]
    fn an_answer_behind_its_question_is_found() {
        for note in [
            "- What is ATP? Energy\n- Where is DNA? In the nucleus\n",
            "1. What is ATP? (Energy)\n2. Where is DNA? (In the nucleus)\n",
            "What is ATP? → Energy\nWhere is DNA? - In the nucleus\n",
            "# Cells\nWhat is ATP? ||Energy||\n\nWhere is DNA? => In the nucleus",
        ] {
            let found = found(note);
            let found: Vec<_> = found.iter().map(|(a, b)| (&**a, &**b)).collect();
            let wanted = [
                ("What is ATP?", "Energy"),
                ("Where is DNA?", "In the nucleus"),
            ];
            assert_eq!(found, wanted, "{note}");
        }
        let bold = found("**What is ATP?** Energy.\n\n**Where is DNA?** In the nucleus.");
        assert_eq!(bold[0], ("**What is ATP?**".into(), "Energy.".into()));
        let more = found("- Who said \"so\"? Two men:\n  - Ali\n  - Bo\n- Where is it? Here");
        assert_eq!(more[0].0, "Who said \"so\"?");
        assert_eq!(more[0].1, "Two men:\n- Ali\n- Bo");
    }

    #[test]
    fn a_text_with_questions_in_it_stays() {
        for note in [
            "",
            "é?",
            "- What is ATP? Energy\n- DNA is in the nucleus",
            "Why did Rome fall? Historians disagree.\n\nIs that right? The east lived on.",
            "- [ ] email Sam? Maybe later\n- [ ] call Bo? No time",
            "- Which is it? a) a cat b) a dog\n- Which now? a) a cow b) a pig",
            "- Why?? no idea\n- How so?? no idea",
            "- Really? Yes\n- Sure? No",
            "- What is ATP? Where is it?\n- What is DNA? Why so long?",
            "- https://a.b/c?d e\n- https://a.b/c? f",
            "```\n- What is ATP? Energy\n- Where is DNA? There\n```",
            "| What is ATP? | Energy |\n| Where is DNA? | There |",
            "## What is ATP? Energy\n## Where is DNA? There",
        ] {
            assert!(found(note).is_empty(), "{note}: {:?}", found(note));
        }
    }
}
