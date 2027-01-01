//! The parts of a page in a typed PDF, such as a chapter of a book, a paper or a formula sheet.
//! Nothing marks their titles, but they stand alone above a text. Most pages begin in the middle of
//! a part, or even of a sentence: that piece belongs to the last title before it. Its first line is
//! no question, and gives part of the answer away.

use std::ops::Range;

use super::parts::Part;
use super::{LABELS, PLACES, general, heading, letters, only_words_of};
use crate::ingest::is_flagged;

/// Longer lines are sentences.
const MOST_WORDS: usize = 10;
/// Less under a title than this is nothing to remember.
const EMPTY: usize = 8;
/// A page with more text than this is read, not looked at. Its first line can't stand for it.
const LONG: usize = 900;
/// What stands above or below a picture.
const BESIDE: [&str; 10] = [
    "figure",
    "fig.",
    "fig",
    "table",
    "box",
    "abbildung",
    "abb.",
    "tabelle",
    "tabla",
    "tableau",
];

/// The parts of this page. `above` is the last title of the pages before, and becomes the last one
/// of this page. Empty when the page is best asked about whole, under its first line.
pub fn parts(page: &str, above: &mut Option<String>) -> Vec<Part> {
    let lines: Vec<&str> = page.lines().collect();
    let titles = titles(&lines);
    let first = titles.first().map_or(lines.len(), |t| t.0);
    let text = |range: Range<usize>| lines[range].join("\n").trim().to_string();
    let rest = text(0..first);
    let before = above.clone();
    if let Some((_, name)) = titles.last() {
        *above = Some(name.clone());
    }
    let mut out = vec![];
    let long = letters(page, char::is_alphabetic);
    if is_midway(&rest) && (long >= LONG || begins_small(&rest)) {
        // At the start of a file nobody knows what it belongs to.
        let Some(name) = before.or_else(|| Some(titles.first()?.1.clone())) else {
            return vec![];
        };
        out.push((name, rest));
    } else if titles.len() < 2 && long < LONG || titles.is_empty() {
        return vec![];
    }
    for (i, (at, name)) in titles.iter().enumerate() {
        let end = titles.get(i + 1).map_or(lines.len(), |next| next.0);
        out.push((name.clone(), text(at + 1..end)));
    }
    out.retain(|(_, text)| letters(text, char::is_alphanumeric) >= EMPTY);
    let part = |(name, text): (String, String)| Part {
        name,
        marked: is_flagged(&text),
        text,
    };
    out.into_iter().map(part).collect()
}

fn begins_small(text: &str) -> bool {
    text.starts_with(char::is_lowercase)
}

/// Does this begin with a piece of a paragraph, and not with a title or a list?
fn is_midway(text: &str) -> bool {
    let paragraph = text.lines().skip_while(|l| l.trim().is_empty());
    let mut paragraph = paragraph.take_while(|l| !l.trim().is_empty());
    let Some(first) = paragraph.next() else {
        return false;
    };
    let goes_on = paragraph.next().is_some_and(goes_on_here);
    let words = first.split_whitespace().count();
    words >= 4 && (begins_small(first) || words > 6 && (goes_on || first.ends_with('.')))
}

fn goes_on_here(line: &str) -> bool {
    line.split_whitespace().count() > 1 && !is_point(line)
}

fn is_point(line: &str) -> bool {
    line.trim_start()
        .starts_with(['•', '◦', '▪', '–', '-', '*', '○', '●', '■'])
}

/// The lines that stand alone above a text, and where they are.
fn titles(lines: &[&str]) -> Vec<(usize, String)> {
    let is_empty = |at: usize| lines.get(at).is_none_or(|l| l.trim().is_empty());
    let mut out = vec![];
    // The title of the page, with others right below it.
    let mut over = None;
    for (at, line) in lines.iter().enumerate() {
        let alone = !is_empty(at) && (at == 0 || is_empty(at - 1)) && is_empty(at + 1);
        if !alone || !is_title(line.trim()) {
            continue;
        }
        let below = (at + 1..lines.len()).skip_while(|i| is_empty(*i));
        let below: Vec<&str> = below
            .take_while(|i| !is_empty(*i))
            .map(|i| lines[i])
            .collect();
        let Some(next) = below.first() else {
            continue;
        };
        let has_text = below.len() > 1 || next.split_whitespace().count() > 6 || is_point(next);
        let name = heading(line);
        if !has_text {
            over = over.or(Some(name));
            continue;
        }
        // "Advantages" alone could be about anything.
        out.push(match &over {
            Some(over) if general::is_general(&name) => (at, format!("{over}: {name}")),
            _ => (at, name),
        });
    }
    // "Chapter 3" at the top of a page.
    let says = |name: &str| !name.is_empty() && !only_words_of(name, &[LABELS, PLACES]);
    out.retain(|(_, name): &(usize, String)| says(name));
    out
}

pub fn is_title(line: &str) -> bool {
    let name = line.trim_start_matches(|c: char| c.is_ascii_digit() || ". )".contains(c));
    let first = name.split_whitespace().next().unwrap_or("").to_lowercase();
    // Chinese and Arabic have no capitals.
    name.starts_with(|c: char| c.is_alphabetic() && !c.is_lowercase())
        && name.split_whitespace().count() <= MOST_WORDS
        && name.chars().count() <= 90
        && !name.ends_with(['.', ',', ';', ':', '?', '!', '。'])
        && !name.contains(['=', '→', '|', '…', '@', '©'])
        && letters(name, char::is_alphabetic) >= 3
        && !BESIDE.contains(&first.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELLS: &str = "Cells are the smallest units of life, and every living thing is\nmade of \
        one or more of them.";

    fn names(page: &str, above: &mut Option<String>) -> Vec<String> {
        let parts = parts(page, above);
        parts.into_iter().map(|p| p.name).collect()
    }

    #[test]
    fn a_page_of_a_book_is_asked_by_its_titles() {
        let mut above = None;
        let page =
            format!("3.1 Membranes\n\n{CELLS}\n\nChapter 3\n\n{CELLS}\n\n3.2 Diffusion\n\n{CELLS}");
        assert_eq!(names(&page, &mut above), ["3.1 Membranes", "3.2 Diffusion"]);
        // The next page goes on in the middle of a sentence.
        let page = format!("other side of the membrane is\nthe same.\n\n{CELLS}");
        assert_eq!(names(&page, &mut above), ["3.2 Diffusion"]);
        assert_eq!(names(&page, &mut None), [""; 0]);
        let page = format!("{page}\n\nOsmosis\n\n• Water moves");
        assert_eq!(names(&page, &mut above), ["3.2 Diffusion", "Osmosis"]);
        assert_eq!(above.as_deref(), Some("Osmosis"));
    }

    #[test]
    fn what_any_subject_has_is_named_with_the_title_of_its_page() {
        let page = "Nuclear power\n\nAdvantages\n\n• Little carbon\n• Steady\n\nReactors\n\n• Rods slow it down";
        assert_eq!(
            names(page, &mut None),
            ["Nuclear power: Advantages", "Reactors"]
        );
    }

    #[test]
    fn a_slide_and_a_poem_stay_whole() {
        for page in [
            "Osmosis\n\n• Water moves\n• Salt stays",
            "Roses\n\nViolets\n\nSugar\n\nYou",
            "Figure 2 A cell\n\nWater moves to the side with more salt in it.",
        ] {
            assert_eq!(names(page, &mut None), [""; 0], "{page}");
        }
    }
}
