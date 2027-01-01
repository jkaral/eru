//! Titles in a typed note that nothing marks as such: "2.1 Structure" above a text, the points of an
//! outline that others belong to, and a few words alone above a paragraph. Each kind counts only
//! when the whole note is written that way, because one such line can be anything.

use super::{MOST_WORDS, is_name, title};
use crate::practise::letters;
use crate::practise::written::{indent, point};

/// Where a title is, how far below the others, and its words.
type Found<'a> = (usize, usize, &'a str);

pub fn titles<'a>(lines: &[(&'a str, bool)]) -> Vec<Found<'a>> {
    [numbered, in_roman, outline, alone]
        .iter()
        .map(|find| find(lines))
        .find(|found| found.len() >= 2)
        .unwrap_or_default()
}

fn is_empty(line: &str) -> bool {
    line.trim().is_empty() || title(line).is_some()
}

/// "2. Membranes" and "2.1 Structure", each with something below it.
fn numbered<'a>(lines: &[(&'a str, bool)]) -> Vec<Found<'a>> {
    let mut out: Vec<Found> = vec![];
    let mut before: Vec<u32> = vec![];
    for (at, (line, code)) in lines.iter().enumerate() {
        let Some((number, name)) = number(line).filter(|_| !code) else {
            continue;
        };
        let above = at.checked_sub(1).map_or("", |at| lines[at].0);
        // In a document from Word there is no empty line between the parts.
        let is_short = name.split_whitespace().count() <= MOST_WORDS + 1;
        let is_after_text = is_short
            && above.trim_end().ends_with('.')
            && before.len() == 1
            && number == [before[0] + 1];
        let is_first = number.len() > 1
            || is_empty(above)
            || is_after_text
            || out.last().is_some_and(|l| l.0 + 1 == at);
        let below = lines[at + 1..].iter().find(|l| !l.0.trim().is_empty());
        let has_text = below.is_some_and(|(l, code)| *code || title(l).is_none());
        // A point of a list has no small letter at its start either, but nothing below it.
        let is_point = below.is_some_and(|(l, _)| self::number(l).is_some_and(|n| n.0.len() == 1))
            && number.len() == 1;
        if !is_first || !has_text || is_point {
            continue;
        }
        // The numbers of chapters go up.
        if number <= before {
            return vec![];
        }
        out.push((at, number.len() - 1, name));
        before = number;
    }
    out
}

fn number(line: &str) -> Option<(Vec<u32>, &str)> {
    let (front, _) = line.split_once([' ', '\t'])?;
    let digits = front.trim_end_matches(['.', ')']);
    let parts: Option<Vec<u32>> = digits.split('.').map(|n| n.parse().ok()).collect();
    let parts = parts.filter(|p| p.len() <= 4 && p.iter().all(|n| *n < 100))?;
    // "3 kg of salt"
    if parts.len() == 1 && front == digits {
        return None;
    }
    let name = line.trim_end();
    let words = line[front.len()..].trim();
    is_title(words).then_some((parts, name))
}

/// "I. Causes of the war" with "A. Slavery" and more below it, and then "II. The war", as in the outline of a
/// chapter.
fn in_roman<'a>(lines: &[(&'a str, bool)]) -> Vec<Found<'a>> {
    const NUMBERS: [&str; 15] = [
        "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV",
        "XV",
    ];
    let mut out: Vec<Found> = vec![];
    for (at, (line, code)) in lines.iter().enumerate() {
        let front = line.split_once([' ', '\t']).filter(|_| !code);
        let Some((number, words)) =
            front.and_then(|(n, w)| Some((n.strip_suffix(['.', ')'])?, w.trim())))
        else {
            continue;
        };
        if !NUMBERS.contains(&number) {
            continue;
        }
        // "A. …", "B. …" up to "I. …" counts in letters, and has no "I" in front.
        if NUMBERS.get(out.len()) != Some(&number) || !is_title(words) {
            return vec![];
        }
        out.push((at, 0, line.trim_end()));
    }
    let below = |at: usize| lines[at + 1..].iter().find(|l| !l.0.trim().is_empty());
    let is_filled =
        |found: &&Found| below(found.0).is_some_and(|l| out.iter().all(|o| lines[o.0] != *l));
    if out.iter().filter(is_filled).count() < 2 {
        return vec![];
    }
    out
}

/// "- New Deal" with points of its own below it, when all points at the left have some.
fn outline<'a>(lines: &[(&'a str, bool)]) -> Vec<Found<'a>> {
    let mut out = vec![];
    for (at, (line, code)) in lines.iter().enumerate() {
        if *code || is_empty(line) || indent(line) > 0 {
            continue;
        }
        let below = lines[at + 1..].iter().find(|l| !l.0.trim().is_empty());
        let has_points = below.is_some_and(|(l, code)| !code && indent(l) > 0);
        let words = point(line).map(|words| words.trim().trim_end_matches(':'));
        match words.filter(|words| has_points && !words.starts_with('[') && is_title(words)) {
            Some(words) => out.push((at, 0, words)),
            // "1. First" or a text between the points.
            None => return vec![],
        }
    }
    out
}

/// "Consideration" above a paragraph or a list about it.
fn alone<'a>(lines: &[(&'a str, bool)]) -> Vec<Found<'a>> {
    let mut out = vec![];
    for (at, (line, code)) in lines.iter().enumerate() {
        let above = at.checked_sub(1).map_or("", |at| lines[at].0);
        let words = line.trim();
        let is_other = |line: &str| line.starts_with(['|', '>', '<', '`', '$', '\\', '!', '[']);
        let is_bare = point(line).is_none() && number(line).is_none() && indent(line) == 0;
        let is_short = words.split_whitespace().count() <= MOST_WORDS;
        if *code || !is_empty(above) || is_empty(line) || is_other(words) || !is_bare || !is_short {
            continue;
        }
        let text = lines[at + 1..].iter();
        let text = text.take_while(|(l, code)| !code && !is_empty(l));
        let text: Vec<&str> = text.map(|l| l.0.trim_end()).collect();
        let Some(first) = text.first() else {
            continue;
        };
        // Lines as short as the first one are a poem, an address or a list.
        let is_text = point(first).is_some()
            || first.ends_with('.')
            || first.split_whitespace().count() > MOST_WORDS && first.len() > words.len() * 2;
        let long: usize = text.iter().map(|l| letters(l, char::is_alphabetic)).sum();
        if is_text && long >= 20 && is_title(words) && !words.contains([':', ',']) {
            out.push((at, 0, words));
        }
    }
    out
}

/// Could these words be a title? A sentence isn't one, nor is a formula.
fn is_title(words: &str) -> bool {
    let first = words.chars().find(|c| c.is_alphabetic());
    first.is_some_and(|c| !c.is_lowercase())
        && is_name(words)
        && !words.ends_with(['.', '?', '!', ';', ','])
        && !words.contains(['=', '→', '|', '…'])
        && !words.contains("::")
}

#[cfg(test)]
mod tests {
    use super::super::marked_up;
    use super::*;

    fn found(note: &str) -> Vec<String> {
        let lines: Vec<(&str, bool)> = marked_up(note).collect();
        let all = titles(&lines).into_iter();
        all.map(|(_, deep, name)| format!("{deep} {name}"))
            .collect()
    }

    #[test]
    fn numbered_titles_are_found() {
        let note = "1. Introduction\nCells are small.\n\n2. Membranes\n2.1 Structure\nTwo layers.\n2.2 Transport\nPassive.\n";
        let wanted = [
            "0 1. Introduction",
            "0 2. Membranes",
            "1 2.1 Structure",
            "1 2.2 Transport",
        ];
        assert_eq!(found(note), wanted);
        let note = "# Enzymes\n1. Aim\nSee what heat does.\n2. Results\nFastest at 37 °C.\n3. End\nIt breaks.\n";
        assert_eq!(found(note), ["0 1. Aim", "0 2. Results", "0 3. End"]);
    }

    #[test]
    fn the_roman_numbers_of_an_outline_are_titles() {
        let note = "Chapter 4\nI. Causes of the war\n\tA. Slavery\n\t\t1. Kansas\nII. The war\n\tA. Fort Sumter\n";
        assert_eq!(found(note), ["0 I. Causes of the war", "0 II. The war"]);
        for note in [
            "I. Causes\nII. The war\nIII. After it\n",
            "I. It began in 1861.\n\tA. Slavery\nII. It ended in 1865.\n\tA. Gettysburg\n",
            "H. Helium\nA gas.\nI. Iodine\nA solid.\nK. Krypton\nA gas.\n",
        ] {
            assert!(found(note).is_empty(), "{note}: {:?}", found(note));
        }
    }

    #[test]
    fn the_points_of_an_outline_are_titles() {
        let note = "# Depression\n- Causes\n\t- Bank failures\n- New Deal:\n  - Social Security\n";
        assert_eq!(found(note), ["0 Causes", "0 New Deal"]);
    }

    #[test]
    fn a_few_words_above_a_paragraph_are_a_title() {
        let note = "Offer\nAn offer is a clear promise to be bound.\n\nIt can end.\n\n🧠 Memory\n- encoding and storage\n- retrieval\n";
        assert_eq!(found(note), ["0 Offer", "0 🧠 Memory"]);
    }

    #[test]
    fn other_notes_have_no_such_titles() {
        for note in [
            "",
            "é",
            "1. Olfactory\n2. Optic\n3. Oculomotor\n",
            "1. Mix the salt\n   with water\n2. heat it\n   slowly\n",
            "1. Cut the potato into six cylinders\nUse a knife.\n2. Weigh all of them one by one\nNote it.\n",
            "3 kg of Salt\nwas added to it\n\n5 l of Water\nwent in after that\n",
            "2. Second\nThe text of it.\n\n1. First\nThe text of it.\n",
            "- Causes\n\t- Banks\n- Nobody knew what to do about it\n",
            "- [ ] Essay\n\t- find sources\n- [ ] Lab\n\t- write it up\n",
            "- Causes\n\t- Banks\n\nA text about it.\n\n- Effects\n\t- Laws\n",
            "Roses are red\nViolets are blue\n\nSugar is sweet\nAnd so are you\n",
            "Anna Smith\n12 Long Street\nBoston\n\nBen Jones\n3 Short Street\nParis\n",
            "Only one\nhas a longer text below it to read.\n\nAnd this is a text as well.\n",
            "```\nOne\nhas a longer text below it to read.\n\nTwo\nhas a longer text below it.\n```",
        ] {
            assert!(found(note).is_empty(), "{note}: {:?}", found(note));
        }
    }
}
