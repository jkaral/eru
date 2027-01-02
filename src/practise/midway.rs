//! The parts of a page in a typed PDF, such as a chapter of a book, a paper or a formula sheet.
//! Nothing marks their titles, but they stand alone above a text. Most pages begin in the middle of
//! a part, or even of a sentence: that piece belongs to the last title before it. Its first line is
//! no question, and gives part of the answer away.

use std::ops::Range;

use super::parts::Part;
use super::{ASKS, LABELS, PLACES, around, below_title, general, heading, letters, only_words_of};
use crate::ingest::is_flagged;

/// Longer lines are sentences.
const MOST_WORDS: usize = 10;
/// Less under a title than this is nothing to remember.
const EMPTY: usize = 8;
/// A page with more text than this is read, not looked at. Its first line can't stand for it.
const LONG: usize = 900;
/// The lines of a page from a book or of a teacher's notes are longer than the ones of a slide.
const WIDE: usize = 75;
/// A longer point can go on in the next line.
const SHORT_POINT: usize = 45;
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
    let goes_on = before.is_some() && is_prose(below_picture(&rest));
    if is_midway(&rest) && (long >= LONG || begins_small(&rest)) || goes_on {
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

/// The parts of one slide of a handout. Most have one, with the title of the slide.
pub fn slide(text: &str) -> Vec<Part> {
    let parts = parts(text, &mut None);
    if !parts.is_empty() {
        return parts;
    }
    let name = heading(text);
    let below = below_title(text, &name).trim().to_string();
    // "70%", "of the body is water": without one line there is nothing left to ask.
    let is_short = below == text.trim() && lines_of(&below) <= 2;
    let says = !name.is_empty() && !is_short && letters(&below, char::is_alphanumeric) >= EMPTY;
    let part = says.then(|| Part {
        name,
        marked: is_flagged(text),
        text: below,
    });
    part.into_iter().collect()
}

/// A page of a text can begin with a picture. What it belongs to stands on the page before.
fn below_picture(text: &str) -> &str {
    let first = text.trim_start();
    let word = first.split_whitespace().next().unwrap_or("").to_lowercase();
    let is_picture = BESIDE.contains(&word.as_str());
    let rest = first.split_once("\n\n").filter(|_| is_picture);
    rest.map_or(first, |(_, rest)| rest.trim_start())
}

/// "Figure 5. Salt and water" and "∂G/∂n = 0" can be at the top of a page, but aren't what it is about.
pub fn says_little(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let first = words.first().map_or(String::new(), |w| w.to_lowercase());
    let has_digit = |w: &&str| w.starts_with(|c: char| c.is_ascii_digit());
    let is_caption = BESIDE.contains(&first.as_str()) && words.get(1).is_some_and(has_digit);
    let is_word = |w: &&str| w.chars().count() >= 4 && w.chars().all(char::is_alphabetic);
    let has_sign = line.contains(['=', '≠', '≈', '∼', '≤', '≥', '∂', '∫', '∑', '→']);
    is_caption || has_sign && !words.iter().any(is_word)
}

/// Long lines without points: a text that is read, and no slide.
fn is_prose(text: &str) -> bool {
    let paragraph = text.lines().take_while(|l| !l.trim().is_empty());
    let lines: Vec<&str> = paragraph.collect();
    let (Some(first), true) = (lines.first(), lines.len() >= 2) else {
        return false;
    };
    first.starts_with(char::is_alphabetic)
        && first.trim_end().chars().count() >= WIDE
        && !lines.iter().any(|l| is_point(l))
}

fn lines_of(text: &str) -> usize {
    text.lines().filter(|l| !l.trim().is_empty()).count()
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

/// Of a long text that begins in the middle of a sentence, what comes after that paragraph.
pub fn next_paragraph(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let (_, next) = text.split_once("\n\n").filter(|_| begins_small(text))?;
    let next = next.trim_start();
    (is_midway(text) && letters(next, char::is_alphabetic) >= LONG && is_whole(next))
        .then_some(next)
}

/// Does it begin like a sentence?
fn is_whole(text: &str) -> bool {
    text.starts_with(char::is_uppercase)
        && text
            .lines()
            .next()
            .is_some_and(|l| l.split_whitespace().count() > 3)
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
    let mut with_colon = vec![];
    // "Cardiac" above "Only in the heart, never tires".
    let mut short = vec![];
    for (at, line) in lines.iter().enumerate() {
        let is_near = !is_empty(at + 1);
        // Without space between the paragraphs, the one above ends with its sentence.
        let is_after_text = at > 0 && lines[at - 1].trim_end().ends_with('.');
        // The title of the page can stand right above the first of its parts.
        let is_below_title =
            at > 0 && (at == 1 || is_empty(at - 2)) && is_title(lines[at - 1].trim());
        // "Calvin cycle" between the points of the part above and its own.
        let is_after_points = || {
            let above = lines[at - 1].trim();
            is_point(above)
                && above.chars().count() <= SHORT_POINT
                && is_point(lines[at + 1])
                && line.split_whitespace().count() <= 5
                && !is_point(line)
                && line.contains(char::is_lowercase)
        };
        let is_after = is_after_text || is_below_title || at > 0 && is_near && is_after_points();
        let is_first = at == 0 || is_empty(at - 1) || is_near && is_after;
        let words = line.trim();
        // The title of a slide, above its points.
        let is_question = || {
            let next = lines[at + 1..].iter().find(|l| !l.trim().is_empty());
            let is_long = words.split_whitespace().count() > 2 || around::is_end(words);
            is_long && next.is_some_and(|l| is_point(l))
        };
        let question = words.strip_suffix(ASKS).filter(|_| is_question());
        let name = of_points(words);
        if is_empty(at)
            || !is_first
            || !(is_title(name.or(question).unwrap_or(words)) || at == 0 && is_numbered(words))
            || is_in_contents(words)
            || is_definition(words)
        {
            continue;
        }
        // "Material: a balance and water" in a lab report says it all itself.
        let label = words
            .split_once(':')
            .filter(|(_, text)| !text.trim().is_empty());
        if label.is_some_and(|(l, _)| general::is_general(l) && !general::is_part(l)) {
            continue;
        }
        if is_near && !is_right_above(words, &lines[at + 1..]) {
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
        let is_sentence = next.ends_with('.') && next.split_whitespace().count() > 3;
        let is_over = is_title(next.trim()) && is_right_above(next.trim(), &below[1..]);
        let has_text = is_near
            || is_sentence
            || below.len() > 1 && !is_over
            || next.split_whitespace().count() > 6
            || is_point(next);
        if name.is_some() {
            with_colon.push(at);
        }
        let name = heading(name.unwrap_or(line));
        if !has_text {
            over = over.or(Some(name));
            let is_short = words.split_whitespace().count() <= 3;
            if is_short && next.split_whitespace().count() > 3 {
                short.push(at);
            }
            continue;
        }
        // "Advantages" alone could be about anything.
        out.push(match &over {
            Some(over) if general::is_general(&name) => (at, format!("{over}: {name}")),
            _ => (at, name),
        });
    }
    // Next to others that have more text, it is one of them.
    if out.len() > 1 {
        out.extend(short.into_iter().map(|at| (at, heading(lines[at]))));
        out.sort_by_key(|(at, _)| *at);
    }
    // One line with a colon belongs to the text above it.
    if with_colon.len() < 2 {
        out.retain(|(at, _)| !with_colon.contains(at));
    }
    // "Chapter 3" at the top of a page.
    let says = |name: &str| !name.is_empty() && !only_words_of(name, &[LABELS, PLACES]);
    out.retain(|(_, name): &(usize, String)| says(name));
    out
}

/// In a PDF made from Word, a title stands right above its text: "Causes", and "Bread was dear in 1789." on the
/// next line. The first line of a paragraph looks the same when it is short.
fn is_right_above(title: &str, below: &[&str]) -> bool {
    const SHORT: usize = 60;
    let below: Vec<&str> = below
        .iter()
        .take_while(|l| !l.trim().is_empty())
        .map(|l| l.trim())
        .collect();
    let next = below.first().copied().unwrap_or_default();
    // A poem and an address have lines that are all as short.
    let begins = |c: char| c.is_uppercase() || c.is_ascii_digit() || "“\"„«".contains(c);
    // "7.012: Biology" is the name of a course.
    let first = next.split_whitespace().next().unwrap_or("");
    let is_code = first.starts_with(|c: char| c.is_ascii_digit()) && first.contains('.');
    let is_quote = next.starts_with(['“', '„', '«']) && next.split_whitespace().count() > 3;
    let is_text = next.starts_with(begins)
        && !is_code
        && next.split_whitespace().count() > 3
        && !title.contains(": ")
        && below
            .iter()
            .any(|l| l.ends_with(['.', '!', '?']) || l.chars().count() > SHORT);
    // "1789: the Bastille falls", and then other years.
    let is_list = below.len() > 1
        && !title.starts_with(|c: char| c.is_ascii_digit())
        && below
            .iter()
            .all(|l| l.starts_with(|c: char| c.is_ascii_digit()));
    title.chars().count() <= SHORT && (is_point(next) || is_text || is_list || is_quote)
}

/// "Alliances:" above a list or a text, without its colon.
fn of_points(line: &str) -> Option<&str> {
    let name = line.strip_suffix(':')?;
    (name.split_whitespace().count() <= 3 && !general::is_general(name)).then_some(name)
}

/// "2 Methods 14"
fn is_in_contents(line: &str) -> bool {
    let is_number = |w: Option<&str>| {
        w.is_some_and(|w| w.chars().all(|c| c.is_ascii_digit() || c == '.') && w != ".")
    };
    let mut words = line.split_whitespace();
    is_number(words.next()) && is_number(words.next_back())
}

/// "1 de Broglie wavelength": with a number, a title can begin with a small letter.
pub fn is_numbered(line: &str) -> bool {
    let (number, name) = line.trim().split_once(' ').unwrap_or_default();
    let is_number = number.starts_with(|c: char| c.is_ascii_digit())
        && number.chars().all(|c| c.is_ascii_digit() || c == '.');
    let mut letters = name.trim_start().chars();
    let first = letters.next().filter(|c| c.is_alphabetic());
    let first = first.map(|c| c.to_uppercase().chain(letters).collect::<String>());
    is_number && first.is_some_and(|name| is_title(&name))
}

pub fn is_title(line: &str) -> bool {
    let name = line.trim_start_matches(|c: char| c.is_ascii_digit() || ". )".contains(c));
    let first = name.split_whitespace().next().unwrap_or("").to_lowercase();
    // Chinese and Arabic have no capitals.
    name.starts_with(|c: char| c.is_alphabetic() && !c.is_lowercase())
        && name.split_whitespace().count() <= MOST_WORDS
        && name.chars().count() <= 90
        && !name.ends_with(['.', ',', '،', ';', '؛', ':', '?', '؟', '!', '。'])
        && !name.contains(['=', '→', '|', '…', '@', '©', '≠', '≈', '∼', '≤', '≥', '∂', '∫', '∑'])
        && !has_number(name)
        && !is_sentence(name)
        && letters(name, char::is_alphabetic) >= 3
        // "A C E B D" are the points of a graph.
        && !name.split_whitespace().all(|w| w.len() == 1)
        // "Finally, 1 1" stands above a formula.
        && !(first.ends_with(',')
            && name.split_whitespace().skip(1).all(|w| letters(w, char::is_alphabetic) < 2))
        && !BESIDE.contains(&first.as_str())
        // Who teaches it stands above the title.
        && !["professor", "prof.", "cite"].contains(&first.as_str())
        // "TOTAL 600", below the points of an exam.
        && !(first == "total" && name.ends_with(|c: char| c.is_ascii_digit()))
}

/// "Julia: works in the office and rebels", "Diffusion - movement of particles from high to low".
fn is_definition(line: &str) -> bool {
    [": ", " - ", " – "].iter().any(|sign| {
        let said = line.split_once(sign).map_or("", |(_, said)| said.trim());
        said.starts_with(char::is_lowercase) && said.split_whitespace().count() >= 4
    })
}

/// The piece of a sentence above a formula: "Now consider the force on", "The energy of this state is".
/// Two words can be a title: "So what", "Consider Phlebas".
fn is_sentence(line: &str) -> bool {
    const BEGINS: [&str; 20] = [
        "we",
        "so",
        "now",
        "consider",
        "let’s",
        "let's",
        "let",
        "then",
        "thus",
        "therefore",
        "hence",
        "note",
        "suppose",
        "recall",
        "since",
        "assume",
        "similarly",
        "however",
        "if",
        "where",
    ];
    const ENDS: [&str; 20] = [
        "is", "are", "was", "be", "by", "to", "of", "the", "a", "an", "that", "which", "have",
        "has", "also", "as", "and", "can", "with", "written",
    ];
    let small = line.to_lowercase();
    let words: Vec<&str> = small.split_whitespace().collect();
    let has = |word: Option<&&str>, list: &[&str]| {
        word.is_some_and(|w| list.contains(&w.trim_end_matches([',', ':'])))
    };
    // "VITAMIN A", and "Part A".
    let is_name = line.ends_with(char::is_uppercase);
    words.len() >= 4 && (has(words.first(), &BEGINS) || !is_name && has(words.last(), &ENDS))
}

/// A formula of a text has its number behind it: "p = mv , (1.13)".
fn has_number(line: &str) -> bool {
    let number = line.rsplit_once('(').map(|(_, n)| n.trim_end());
    let number = number.and_then(|n| n.strip_suffix(')')?.split_once(['.', '-']));
    let is_it = |n: &str| (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit());
    number.is_some_and(|(chapter, count)| is_it(chapter) && is_it(count))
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
    fn a_long_text_is_asked_from_its_first_whole_paragraph() {
        let whole = "Water moves to the side with more salt. ".repeat(30);
        let page = format!("and so it goes on with this.\nIt ends here.\n\n{whole}");
        assert_eq!(next_paragraph(&page), Some(whole.as_str()));
        assert_eq!(next_paragraph(&whole), None);
        assert_eq!(
            next_paragraph("and so it goes on.\n\nWater is wet here"),
            None
        );
    }

    #[test]
    fn the_parts_of_a_document_from_word_are_known() {
        let page = "Cells at work\n\nLight reactions\n• happen in the thylakoid\n• make ATP\nCalvin cycle\n\
            • happens in the stroma\n• makes sugar\n\nMethod\n60 students slept or stayed awake.\n\n\
            Quotes\n“Sleep protects new memories” (p. 52)";
        let page = format!("{page}\n\nSteps\n1. Prophase: threads\n2. Metaphase: a line");
        assert_eq!(
            names(&page, &mut None),
            [
                "Light reactions",
                "Calvin cycle",
                "Cells at work: Method",
                "Cells at work: Quotes",
                "Cells at work: Steps"
            ]
        );
        assert!(is_definition("Julia: works in the office and rebels"));
        assert!(is_definition("Diffusion - movement of water to the salt"));
        assert!(!is_definition("Sleep: what it does"));
    }

    #[test]
    fn a_page_of_a_text_goes_on_with_the_title_before() {
        let wide = "We can show how the water moves as a function of the salt on the other side,\nand it moves faster when there is more.";
        let mut above = Some("3.2 Diffusion".to_string());
        assert_eq!(names(wide, &mut above), ["3.2 Diffusion"]);
        let drawn = format!("Figure 3: The water on both sides\n\n{wide}");
        assert_eq!(names(&drawn, &mut above), ["3.2 Diffusion"]);
        // Nobody knows what came before, or it is a slide.
        assert!(names(wide, &mut None).is_empty());
        let slide = "Water moves to the salt\nand faster when there is more";
        assert!(names(slide, &mut above).is_empty());
        assert!(!is_title("TOTAL 600"));
        assert!(!is_title("A   C    E    B     D"));
        assert!(!is_title("Finally,  1 1"));
        assert!(is_title("Cells, Tissues"));
        assert!(is_title("Total energy"));
        assert!(says_little("Figure 5. Salt and water"));
        assert!(says_little("∂G/∂n = 0"));
        assert!(!says_little("Figure of speech"));
        assert!(!says_little("Energy E = mc2"));
        assert!(!is_title("The energy of this state is"));
        assert!(!is_title("Now consider the force on one side"));
        assert!(is_title("Now and then"));
        assert!(is_numbered("1 de Broglie waves"));
        assert!(!is_numbered("3 of them went home."));
        assert!(is_title("What to do with Vitamin A"));
        assert!(!is_title("Ψ(x, t) ≠ Ψ(y, t)"));
        assert!(!is_title("Ψ goes to Φ , (1.13)"));
        assert!(is_title("The First World War (1914-1918)"));
        assert!(!is_title("Professor Ann B. Lee"));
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
    fn a_title_can_stand_right_above_its_text() {
        let page = "Cells\n\nStructure\nA membrane keeps the inside apart.\n\nOrganelles\n• Mitochondria\n• Ribosomes\n\n\
                    Summary of it\nEvery cell has a membrane.";
        let wanted = ["Cells: Structure", "Organelles", "Summary of it"];
        assert_eq!(names(page, &mut None), wanted);
        let page = "Causes of the war\n\nMilitarism:\n\n- arms race\n- generals\n\nAlliances:\n- two blocks\n- a chain";
        assert_eq!(names(page, &mut None), ["Militarism", "Alliances"]);
    }

    #[test]
    fn a_slide_of_a_handout_keeps_its_title() {
        let all = |text: &str| -> Vec<(String, String)> {
            let parts = slide(text).into_iter();
            parts.map(|p| (p.name, p.text)).collect()
        };
        let steps = "1. Sodium flows in\n2. Potassium flows out";
        let wanted = ("How a nerve cell fires".to_string(), steps.to_string());
        assert_eq!(all(&format!("How a nerve cell fires\n\n{steps}")), [wanted]);
        assert!(all("Part 2: The heart").is_empty());
        assert!(all("70%\n\nof the body is water").is_empty());
        let two = all("Which vessel?\n\nArteries\n\n• Thick walls\n\nVeins\n\n• Have valves");
        let names: Vec<_> = two.iter().map(|(name, _)| &**name).collect();
        assert_eq!(names, ["Arteries", "Veins"]);
    }

    #[test]
    fn a_title_above_a_few_words_is_one_next_to_others() {
        let page = "Three kinds of muscle\n\nSkeletal\n\nMoves the bones, and we control\nit\n\nCardiac\n\n\
                    Only in the heart, never tires\n\nSmooth\n\nIn the walls of organs, works by\nitself";
        assert_eq!(names(page, &mut None), ["Skeletal", "Cardiac", "Smooth"]);
    }

    #[test]
    fn a_slide_can_have_a_question_as_its_title() {
        let page = "Le Chatelier\n\n• More pressure: fewer molecules\n\nWhat does a catalyst do to K?\n\n• Nothing: both get faster\n\n\
                    Questions?\n\n• Office hours: Tuesday";
        let wanted = [
            "Le Chatelier",
            "What does a catalyst do to K?",
            "Questions?",
        ];
        assert_eq!(names(page, &mut None), wanted);
        // One of a few words belongs to the points above it.
        let page = "Le Chatelier\n\n• More pressure\n\nWhy?\n\n• Fewer molecules";
        assert_eq!(names(page, &mut None), [""; 0]);
    }

    #[test]
    fn a_slide_and_a_poem_stay_whole() {
        for page in [
            "The fog comes\nOn little cat feet\n\nIt sits looking\nOver harbor and city\n\nAnd then it goes",
            "Meiosis\nFour cells\nHalf the chromosomes\n\nBoth begin with a copy of the DNA.",
            "Report\n\nMaterial: a balance\nMethod: we weigh it three times.\n\nResults: 99 g\nConclusion: it is as heavy as we thought.",
            "Contents\n1 Start 1\n\n2 Middle 2\n\n3 End 9",
            "Water moves.\n\nFor example:\n• salt\n• sugar\n\nAnd that is all of it, more or less, for now.",
            "Osmosis\n\n• Water moves\n• Salt stays",
            "Roses\n\nViolets\n\nSugar\n\nYou",
            "Figure 2 A cell\n\nWater moves to the side with more salt in it.",
        ] {
            assert_eq!(names(page, &mut None), [""; 0], "{page}");
        }
    }
}
