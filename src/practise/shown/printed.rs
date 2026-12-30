//! The text of a printed page, which has a line for every line on the paper.

use super::{escape, is_listed, lowered};

/// Shorter lines ended because the writer wanted it.
const FULL: usize = 35;

/// The same text with paragraphs instead of lines, and lists and formulas that Markdown knows.
/// Programs stay as they are.
pub fn as_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut blocks: Vec<(bool, String)> = vec![];
    for block in text.split("\n\n") {
        let further_in = block.lines().all(|l| l.starts_with("  "));
        let goes_on = further_in && blocks.last().is_some_and(|b| b.0);
        let program = goes_on || is_program(block);
        match blocks.last_mut().filter(|b| b.0 == program) {
            Some((_, last)) => {
                *last += "\n\n";
                *last += block;
            }
            None => blocks.push((program, block.to_string())),
        }
    }
    for (program, block) in blocks {
        if !out.is_empty() {
            out += "\n\n";
        }
        if program {
            out += &format!("```\n{}\n```", block.trim_matches('\n'));
        } else {
            // A star that is printed is a star.
            let plain = lowered(&block, true).replace('*', "\\*");
            out += &paragraphs(&plain).replace("\n\\* ", "\n* ");
        }
    }
    out
}

/// What has small letters above or below the line in an excerpt from search, as it stands there and
/// drawn. What was found stands between two stars.
pub fn formulas(text: &str, in_pdf: bool) -> Vec<(&str, String)> {
    let small = |word: &str| {
        let drawn = lowered(&escape(&word.replace("**", "")), in_pdf).replace("\\_", "_");
        drawn.contains("<su").then_some(drawn)
    };
    text.split_whitespace()
        .filter(|word| word.contains(['_', '^']))
        .map(|word| {
            let whole = |w: &&str| w.matches("**").count().is_multiple_of(2);
            let (from, to) = (word.strip_prefix("**"), word.strip_suffix("**"));
            let inside = from.and_then(|w| w.strip_suffix("**"));
            [inside.filter(|w| !w.contains("**")), Some(word), from, to]
                .into_iter()
                .flatten()
                .find(whole)
                .unwrap_or(word)
        })
        .filter(|word| word.matches("**").count() % 2 == 0)
        .filter_map(|word| Some((word, small(word)?)))
        .collect()
}

/// Only the lines of a program begin further in, see `layout.rs`.
fn is_program(block: &str) -> bool {
    let ends = |l: &str| l.trim_end().ends_with([':', '{', '}', ';', ')', '(', ',']);
    let deeper = |two: (&str, &str)| !two.0.starts_with("  ") && two.1.starts_with("  ");
    let mut two = block.lines().zip(block.lines().skip(1));
    let begins = two.any(|t| deeper(t) && ends(t.0));
    begins && !block.contains("```")
}

fn paragraphs(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut above = "";
    let mut in_list = false;
    // Two lists next to each other on a slide share their lines.
    let one_each = |line: &str| match line.trim_start().starts_with('•') {
        true => line.replace(" •", "\n•"),
        false => line.to_string(),
    };
    let text = text.lines().map(one_each).collect::<Vec<_>>().join("\n");
    for line in text.lines().map(str::trim_end) {
        let words = line.trim_start();
        let point = point(words, in_list);
        let listed = point.is_some() || is_listed(words);
        if words.is_empty() {
            // Nothing more to add to this line.
        } else if !listed && goes_on(above, words) {
            out.push(' ');
            out += words;
            above = words;
            continue;
        } else if in_list && !listed {
            out.push('\n');
        }
        // A blank line between two points, as where a page is printed with much space, stays.
        in_list = listed || (in_list && words.is_empty());
        if !out.is_empty() {
            out.push('\n');
        }
        match point {
            Some((deep, words)) => {
                out += if deep { "  - " } else { "- " };
                out += words;
            }
            None => out += line,
        }
        above = words;
    }
    out
}

/// A point of a list with the sign that is printed there, and if it belongs to the one above.
fn point(line: &str, in_list: bool) -> Option<(bool, &str)> {
    let (sign, words) = line.split_once(' ')?;
    let deep = match sign {
        "•" | "●" | "▪" | "■" | "‣" | "➢" | "" => false,
        // In a text this is a dash.
        "◦" | "○" | "–" if in_list => true,
        _ => return None,
    };
    Some((deep, words.trim_start()))
}

/// Does a sentence go on in the next line, because the paper was full?
fn goes_on(above: &str, line: &str) -> bool {
    let long = above.chars().count() >= FULL;
    let open = above.ends_with(|c: char| c.is_lowercase() || c == ',');
    let next = line.chars().next();
    let lower = next.is_some_and(char::is_lowercase);
    long && !above.ends_with(':') && (lower || (open && above.chars().count() >= 2 * FULL))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_the_lines_of_a_paragraph_together() {
        for (printed, text) in [
            (
                "Left column tells about the membrane\npotential that drives protons across it.\nAnother line.",
                "Left column tells about the membrane potential that drives protons across it.\nAnother line.",
            ),
            // Short lines are the way someone wrote them.
            (
                "First stage: glycolysis\nsplits glucose",
                "First stage: glycolysis\nsplits glucose",
            ),
            (
                "A name at the start of a line that is as long as the paper is wide, by\nJohn Keynes",
                "A name at the start of a line that is as long as the paper is wide, by John Keynes",
            ),
            (
                "• bullet\n– nested\n• a point that needs more than one line\nof the paper\nThe end",
                "- bullet\n  - nested\n- a point that needs more than one line of the paper\n\nThe end",
            ),
            (
                "• left\n• two • right\n9:00 • Room 3",
                "- left\n- two\n- right\n\n9:00 • Room 3",
            ),
            ("The end\n– or not", "The end\n– or not"),
            (
                "Krebs cycle Mitochondrial matrix 2\nElectron transport chain Inner membrane 34",
                "Krebs cycle Mitochondrial matrix 2\nElectron transport chain Inner membrane 34",
            ),
        ] {
            assert_eq!(as_markdown(printed), text);
        }
    }
}
