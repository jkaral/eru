//! Study guides where every question is a paragraph, and the next one answers it: "What is an
//! allele?", an empty line, "One of the forms of a gene." In a PDF the lines are as long as the
//! paper is wide, so a question can have a few of them, and its answer can begin on the next line.

use std::collections::HashMap;

use super::super::midway::is_title;
use super::super::shown_line;
use super::super::written::{Written, add, tidy};
use super::{Found, answer, asks, has_choices, is_heading, lettered, question};

const LONGEST_QUESTION: usize = 240;
/// A longer text is about more than the question.
const LONGEST: usize = 800;

/// The questions of a typed page in a PDF, and the page without them.
pub fn in_pdf(page: &str, out: &mut Vec<Written>) -> String {
    let lines: Vec<(&str, bool)> = page.split_inclusive('\n').map(|l| (l, false)).collect();
    let mut found = all(&lines, true);
    let mut rest = String::new();
    let mut at = 0;
    while at < lines.len() {
        if let Some((front, back, long)) = lettered(&lines[at..]).or_else(|| found.remove(&at))
            && back.chars().count() <= LONGEST
            && add(out, question(&front).unwrap_or(&front), &back, false)
        {
            at += long;
            continue;
        }
        rest += lines[at].0;
        at += 1;
    }
    rest
}

/// Where each question begins, with its answer. One question alone can be one that a text asks its
/// reader, and a list of questions at the end of a chapter has no answers.
pub fn all(lines: &[(&str, bool)], in_pdf: bool) -> HashMap<usize, Found> {
    let mut blocks = blocks(lines);
    // The title of a sheet stands right above its first question.
    for (from, to) in blocks.iter_mut().filter(|_| in_pdf) {
        let has_number = |line: &str| without_number(line).len() < line.len();
        let (first, next) = (lines[*from].0, lines.get(*from + 1).map_or("", |l| l.0));
        if *from + 1 < *to && is_title(first.trim()) && !has_number(first) && has_number(next) {
            *from += 1;
        }
    }
    let text = |(from, to): (usize, usize)| -> Vec<&str> {
        lines[from..to].iter().map(|l| l.0.trim_end()).collect()
    };
    // How many lines of each paragraph are a question.
    let asks: Vec<usize> = blocks
        .iter()
        .map(|block| {
            if lines[block.0..block.1].iter().any(|l| l.1) {
                return 0;
            }
            let words = text(*block);
            let long = (1..=words.len()).find(|n| words[n - 1].ends_with(['?', '？']));
            // "3. Name the parts of a neuron."
            let long = long.or_else(|| is_order(&words.join(" ")).then_some(words.len()));
            let is_it = |long: &usize| {
                let is_all = *long == words.len();
                let words = words[..*long].join(" ");
                (is_all || in_pdf) && (is_question(&words) || is_order(&words))
            };
            long.filter(is_it).unwrap_or(0)
        })
        .collect();
    let mut out = HashMap::new();
    let mut without = 0;
    for (i, (from, to)) in blocks.iter().enumerate().filter(|(i, _)| asks[*i] > 0) {
        let start = from + asks[i];
        let mut end = *to;
        if start == *to {
            let mut next = i + 1;
            while let Some(block) = blocks.get(next).filter(|_| asks[next] == 0) {
                let words = text(*block);
                let is_new = is_heading(words[0]) || is_rule(words[0]);
                // "Mitochondria" can be an answer, or the title of what comes next.
                let is_next = in_pdf && next > i + 1 && words.len() == 1 && is_title(words[0]);
                if is_new || is_next {
                    break;
                }
                end = block.1;
                next += 1;
            }
        }
        let back = tidy(&text((start, end)));
        let is_answer = !back.is_empty()
            && back.chars().count() <= LONGEST
            && !has_choices(&back)
            && answer(&back).is_none();
        if !is_answer {
            without += 1;
            continue;
        }
        let front = text((*from, start));
        let front = front.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
        let front = without_number(&front).to_string();
        out.insert(*from, (front, back, end - from));
    }
    if out.len() < 2 || without * 3 > out.len() {
        out.clear();
    }
    out
}

/// Where the paragraphs begin and end.
fn blocks(lines: &[(&str, bool)]) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut from = None;
    for (at, (line, code)) in lines.iter().enumerate() {
        let is_empty = line.trim().is_empty() && !code;
        match from {
            None if !is_empty => from = Some(at),
            Some(start) if is_empty => {
                out.push((start, at));
                from = None;
            }
            _ => {}
        }
    }
    out.extend(from.map(|start| (start, lines.len())));
    out
}

/// "3. What is a gene?"
fn without_number(line: &str) -> &str {
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = digits.strip_prefix(['.', ')']).map(str::trim_start);
    rest.filter(|_| digits.len() < line.len()).unwrap_or(line)
}

/// What a numbered question of an exam or a review sheet says to do.
fn is_order(text: &str) -> bool {
    let bare = without_number(text);
    let is_short = bare.chars().count() <= LONGEST_QUESTION;
    bare.len() < text.len() && is_short && bare.ends_with('.') && !bare.contains(". ") && asks(bare)
}

fn is_question(text: &str) -> bool {
    let bare = without_number(text);
    let plain = shown_line(bare);
    bare.starts_with(|c: char| c.is_alphanumeric() || "*_\"“¿".contains(c))
        && bare.chars().count() <= LONGEST_QUESTION
        && !bare.starts_with(char::is_lowercase)
        // "Why??" is something the student doesn't know yet, and "It rains. Why?" is a text.
        && plain.ends_with(['?', '？'])
        && !plain.ends_with("??")
        && !plain.trim_end_matches('?').contains(". ")
}

fn is_rule(line: &str) -> bool {
    line.len() >= 3 && line.chars().all(|c| "-*_ ".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(page: &str) -> (Vec<(String, String)>, String) {
        let mut out = vec![];
        let rest = in_pdf(page, &mut out);
        let cards = out.into_iter().map(|w| (w.front, w.back)).collect();
        (cards, rest.trim().to_string())
    }

    #[test]
    fn a_review_sheet_can_say_what_to_do() {
        let page = "Review\n1. Name the parts of a neuron.\n\nDendrites, soma, axon.\n\n2. What is GABA?\n\nIt calms.\n";
        for (page, in_pdf) in [(page, true), (&page[7..], false)] {
            let lines: Vec<(&str, bool)> = page.split_inclusive('\n').map(|l| (l, false)).collect();
            let found = all(&lines, in_pdf);
            assert_eq!(found.len(), 2, "{found:?}");
        }
        let without = "1. Name two acids.\n\n2. Define a base.\n\n3. List two salts.\n";
        let lines: Vec<(&str, bool)> = without.split_inclusive('\n').map(|l| (l, false)).collect();
        assert!(all(&lines, true).is_empty());
    }

    #[test]
    fn a_study_guide_is_asked_question_by_question() {
        let wanted = [
            ("What is an allele?", "One of the forms of a gene."),
            ("What is a genotype?", "The alleles\nsomeone has."),
        ]
        .map(|(front, back)| (front.to_string(), back.to_string()));
        for page in [
            "Genetics\n\nWhat is an allele?\n\nOne of the forms of a gene.\n\nWhat is a genotype?\n\nThe alleles\nsomeone has.\n",
            "Genetics\n\nWhat is an allele?\nOne of the forms of a gene.\n\nWhat is a genotype?\nThe alleles\nsomeone has.\n",
            "Genetics\n\n1. What is\nan allele?\nOne of the forms of a gene.\n\n2. What is a genotype?\n\nThe alleles\nsomeone has.\n",
            "Genetics\n\nQ: What is an allele?\nA: One of the forms of a gene.\n\nQ: What is a genotype?\nA: The alleles\nsomeone has.\n",
        ] {
            assert_eq!(asked(page), (wanted.to_vec(), "Genetics".into()), "{page}");
        }
    }

    #[test]
    fn questions_without_answers_stay_in_the_text() {
        for page in [
            "What is a cell?\n\nAll of this began with one question.",
            "Review\n\n1. What is a cell?\n\n2. What is a wall?\n\n3. What is a gene?\n\nChapter 4 is about tissue.",
            "It rains. Why?\n\nBecause.\n\nIt snows. Why?\n\nBecause.",
        ] {
            assert_eq!(asked(page), (vec![], page.into()));
        }
    }
}
