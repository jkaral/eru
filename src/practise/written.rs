//! Flashcards that are in a note already: "ATP::Carries energy" and "?" between a question and its
//! answer, as Obsidian's Spaced Repetition reads them, and "#card" as in Logseq. They are asked
//! instead of "what do you remember about this part?". Words to guess in a sentence are cards too:
//! "==ATP==" for that plugin, "{{c1::ATP}}" for Anki and "{{cloze ATP}}" in Logseq. The note itself is never changed.
//! Questions with answers that need no such signs are in `answered.rs`.

use super::answered;
use super::parts::marked_up;
use super::shown_line;
use crate::typed::without_properties;
use std::ops::Range;

#[derive(Debug, PartialEq)]
pub struct Written {
    pub front: String,
    pub back: String,
    /// Asked after the others, because they would give each other's answer away: the other way round
    /// of a card, or the next gap in a sentence.
    pub later: bool,
}

impl Written {
    /// The question on one line, the way it reads.
    pub fn topic(&self) -> String {
        let lines = self.front.lines().map(shown_line);
        let lines: Vec<String> = lines.filter(|l| !l.is_empty()).collect();
        lines.join(" ")
    }
}

/// The cards in a note, and the note without them.
pub fn cards(note: &str) -> (Vec<Written>, String) {
    let body = without_properties(note);
    let properties = &note[..note.len() - body.len()];
    let in_properties = properties.to_lowercase().contains("flashcards");
    let mut out = vec![];
    let rest = answered::take(&with_tag(body, &mut out), &mut out);
    let is_marked = in_properties || body.split_whitespace().any(is_deck);
    let rest = if is_marked {
        with_marks(&rest, &mut out)
    } else {
        rest
    };
    let rest = with_gaps(&rest, is_marked, &mut out);
    (out, format!("{properties}{rest}"))
}

/// "#flashcards" and "#flashcards/biology".
fn is_deck(word: &str) -> bool {
    let word = word.to_lowercase();
    word.strip_prefix("#flashcards")
        .is_some_and(|after| after.is_empty() || after.starts_with(['/', ',', '.']))
}

fn is_card_tag(word: &str) -> bool {
    ["#card", "[[card]]", "#[[card]]"]
        .iter()
        .any(|tag| word.eq_ignore_ascii_case(tag))
}

/// A line without the tags that only say that it is a card.
fn untagged(line: &str) -> String {
    let start = line.len() - line.trim_start().len();
    let mut out = line.to_string();
    let tags = line.split_whitespace();
    for tag in tags.filter(|w| is_deck(w) || is_card_tag(w)) {
        out = out.replacen(tag, "", 1);
    }
    if out == line {
        return out;
    }
    format!("{}{}", &line[..start], out.trim())
}

/// How far a line stands from the left. A tab is as much as four spaces.
pub fn indent(line: &str) -> usize {
    let start = line.chars().take_while(|c| c.is_whitespace());
    start.map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

pub fn point(line: &str) -> Option<&str> {
    let line = line.trim_start();
    ["- ", "* ", "+ "].iter().find_map(|m| line.strip_prefix(m))
}

/// "What is ATP? #card" with the answer in the points below it, or in the lines right below when
/// it isn't a point.
fn with_tag(body: &str, out: &mut Vec<Written>) -> String {
    let lines: Vec<(&str, bool)> = marked_up(body).collect();
    let mut rest = String::with_capacity(body.len());
    let mut at = 0;
    while let Some((line, code)) = lines.get(at).copied() {
        at += 1;
        if code || !line.split_whitespace().any(is_card_tag) {
            rest += line;
            continue;
        }
        let front = untagged(line);
        let in_list = point(&front).is_some();
        let front = point(&front).unwrap_or(front.trim());
        let front = front.trim_start_matches('#').trim().to_string();
        let deep = indent(line);
        let below = lines[at..].iter().take_while(|(l, code)| {
            if in_list {
                *code || l.trim().is_empty() || indent(l) > deep
            } else {
                *code || !l.trim().is_empty()
            }
        });
        let below = below.count();
        let back: Vec<&str> = lines[at..at + below].iter().map(|l| l.0).collect();
        let back = tidy(&back);
        // The words to guess are in the line itself.
        let has_gap = !gaps(line, false).is_empty();
        if back.is_empty() || !says(&front) || has_gap {
            rest += line;
            continue;
        }
        out.push(Written {
            front,
            back,
            later: false,
        });
        at += below;
    }
    rest
}

/// "ATP::Carries energy" on a line, and "?" on its own line between the two sides. With ":::" and
/// "??" they are asked in both directions.
fn with_marks(body: &str, out: &mut Vec<Written>) -> String {
    let lines: Vec<(&str, bool)> = marked_up(body).collect();
    let mut rest = String::with_capacity(body.len());
    // The lines since the last empty one, which can turn out to be a question.
    let mut before: Vec<&str> = vec![];
    let mut at = 0;
    while let Some((line, code)) = lines.get(at).copied() {
        at += 1;
        let mark = line.trim();
        if !code && ["?", "??"].contains(&mark) && !before.is_empty() {
            let below = lines[at..]
                .iter()
                .take_while(|(l, code)| *code || !l.trim().is_empty());
            let below = below.count();
            let back: Vec<&str> = lines[at..at + below].iter().map(|l| l.0).collect();
            let front: Vec<String> = before.iter().map(|l| untagged(l)).collect();
            let front: Vec<&str> = front.iter().map(String::as_str).collect();
            if add(out, &tidy(&front), &tidy(&back), mark == "??") {
                before.clear();
                at += below;
                continue;
            }
        }
        if !code
            && let Some((front, back, both)) = sides(line)
            && add(out, &untagged(front), back, both)
        {
            rest.extend(before.drain(..));
            continue;
        }
        before.push(line);
        if !code && mark.is_empty() {
            rest.extend(before.drain(..));
        }
    }
    rest.extend(before);
    rest
}

/// Words to guess in a sentence.
struct Gap<'a> {
    place: Range<usize>,
    /// Those with the same number are guessed together.
    number: Option<&'a str>,
    answer: &'a str,
    hint: Option<&'a str>,
}

/// The gaps in a line. A ==highlight== is one only in a note for Spaced Repetition.
fn gaps(line: &str, highlights: bool) -> Vec<Gap<'_>> {
    let mut out = vec![];
    let mut at = 0;
    while let Some(found) = line[at..].find(['{', '=', '`']) {
        let from = at + found;
        let rest = &line[from..];
        at = from + 1;
        if let Some(code) = rest.strip_prefix('`') {
            at += code.find('`').map_or(0, |end| end + 1);
            continue;
        }
        let gap = if let Some(inside) = rest.strip_prefix("{{") {
            braces(inside)
        } else if highlights && let Some(inside) = rest.strip_prefix("==") {
            highlight(inside)
        } else {
            None
        };
        if let Some((number, answer, hint, long)) = gap.filter(|(_, answer, ..)| says(answer)) {
            at = from + 2 + long + 2;
            out.push(Gap {
                place: from..at,
                number,
                answer,
                hint: hint.map(str::trim).filter(|h| !h.is_empty()),
            });
        }
    }
    out
}

/// A number, the answer, a hint, and how many letters that takes up.
type Inside<'a> = (Option<&'a str>, &'a str, Option<&'a str>, usize);

/// "c1::ATP::a carrier}}" and "cloze ATP}}".
fn braces(from: &str) -> Option<Inside<'_>> {
    let end = from.find("}}")?;
    // In "{{c1::\frac{a}{b}}}", the first of the three belongs to the formula.
    let end = end + from[end + 2..].chars().take_while(|c| *c == '}').count();
    let inside = &from[..end];
    if let Some(words) = inside.strip_prefix("cloze ") {
        return Some((None, words.trim(), None, end));
    }
    let (number, words) = inside.strip_prefix('c')?.split_once("::")?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (answer, hint) = match words.split_once("::") {
        Some((answer, hint)) => (answer, Some(hint)),
        None => (words, None),
    };
    Some((Some(number), answer.trim(), hint, end))
}

/// "ATP==", "ATP;;a carrier==" and "1;;ATP;;a carrier==".
fn highlight(from: &str) -> Option<Inside<'_>> {
    let end = from.find("==")?;
    let inside = &from[..end];
    // "a == b" compares two things.
    if inside.trim() != inside {
        return None;
    }
    let (first, rest) = match inside.split_once(";;") {
        Some((first, rest)) => (first, Some(rest)),
        None => return Some((None, inside, None, end)),
    };
    let is_number = first.parse::<u32>().is_ok_and(|n| n <= 50);
    let is_order = !first.is_empty() && first.chars().all(|c| "ash".contains(c));
    let (number, words) = match rest {
        Some(rest) if is_number => (Some(first), rest),
        Some(rest) if is_order => (None, rest),
        _ => (None, inside),
    };
    let (answer, hint) = match words.split_once(";;") {
        Some((answer, hint)) => (answer, Some(hint)),
        None => (words, None),
    };
    Some((number, answer, hint, end))
}

/// A sentence with gaps is one card for each of them, with the words in the others filled in.
fn with_gaps(body: &str, highlights: bool, out: &mut Vec<Written>) -> String {
    let mut rest = String::with_capacity(body.len());
    for (line, code) in marked_up(body) {
        let line_gaps = if code || line.trim_start().starts_with('|') {
            vec![]
        } else {
            gaps(line, highlights)
        };
        if line_gaps.is_empty() {
            rest += line;
            continue;
        }
        let filled = |show: &dyn Fn(usize, &Gap) -> String| {
            let mut words = String::new();
            let mut at = 0;
            for (i, gap) in line_gaps.iter().enumerate() {
                words += &line[at..gap.place.start];
                words += &show(i, gap);
                at = gap.place.end;
            }
            words += &line[at..];
            let words = untagged(&words);
            let words = words.trim().trim_start_matches(['#', '>']).trim_start();
            point(words).unwrap_or(words).trim().to_string()
        };
        for (i, gap) in line_gaps.iter().enumerate() {
            let same = |other: &Gap| gap.number.is_some() && other.number == gap.number;
            if line_gaps[..i].iter().any(same) {
                continue;
            }
            let asked = |j: usize, other: &Gap| i == j || same(other);
            out.push(Written {
                front: filled(&|j, g| match (asked(j, g), g.hint) {
                    (true, Some(hint)) => format!("[{hint}]"),
                    (true, None) => "[…]".into(),
                    (false, _) => g.answer.into(),
                }),
                back: filled(&|j, g| match asked(j, g) {
                    true => format!("**{}**", g.answer),
                    false => g.answer.into(),
                }),
                later: i > 0,
            });
        }
    }
    rest
}

pub fn add(out: &mut Vec<Written>, front: &str, back: &str, both: bool) -> bool {
    let (front, back) = (front.trim(), back.trim());
    if !says(front) || !says(back) {
        return false;
    }
    let mut card = |front: &str, back: &str, later| {
        out.push(Written {
            front: front.into(),
            back: back.into(),
            later,
        });
    };
    card(front, back, false);
    if both {
        card(back, front, true);
    }
    true
}

/// "x" and "细胞" are something to ask about, "---" isn't.
fn says(text: &str) -> bool {
    text.contains(char::is_alphanumeric)
}

/// The two sides of "front::back", and whether it is asked both ways. "std::vector" in `code`,
/// Anki's "{{c1::ATP}}" and the rows of a table are no cards.
fn sides(line: &str) -> Option<(&str, &str, bool)> {
    let start = line.trim().trim_start_matches(['#', '>']).trim_start();
    let start = point(start).unwrap_or(start);
    if start.starts_with('|') {
        return None;
    }
    let mut from = 0;
    while let Some(found) = start[from..].find("::") {
        let at = from + found;
        let (front, after) = (&start[..at], &start[at..]);
        let back = after.trim_start_matches(':');
        let marks = after.len() - back.len();
        from = at + marks;
        let in_code = !front.matches('`').count().is_multiple_of(2);
        let in_gap = front.matches("{{").count() > front.matches("}}").count();
        if !in_code && !in_gap && marks <= 3 {
            return Some((front, back, marks == 3));
        }
    }
    None
}

/// Lines without the space all of them start with. One point alone needs no dot.
pub fn tidy(lines: &[&str]) -> String {
    let full = || lines.iter().filter(|l| !l.trim().is_empty());
    let least = full().map(|l| indent(l)).min().unwrap_or(0);
    let mut out = String::new();
    for line in lines {
        let (mut left, mut cut) = (least, 0);
        for c in line.chars().take_while(|c| *c == ' ' || *c == '\t') {
            let wide = if c == '\t' { 4 } else { 1 };
            if wide > left {
                break;
            }
            left -= wide;
            cut += 1;
        }
        out += &line[cut..];
        if !line.ends_with('\n') {
            out.push('\n');
        }
    }
    if full().count() == 1
        && let Some(only) = point(&out)
    {
        return only.trim().to_string();
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(note: &str) -> Vec<(String, String)> {
        let cards = cards(note).0.into_iter();
        cards.map(|c| (c.front, c.back)).collect()
    }

    fn pair(front: &str, back: &str) -> (String, String) {
        (front.into(), back.into())
    }

    #[test]
    fn finds_cards_of_spaced_repetition() {
        let note = "#flashcards/bio\n\n# Energy\nCells need it.\n\n- What is ATP::Energy currency\n\
            Glucose:::Sugar\n\nWhat happens in\nthe matrix?\n?\n- Krebs cycle\n- Oxidation\n\n\
            Left alone.\n\nHeap\n??\n```py\na = 1\n\nb = 2\n```\nA tree";
        let (found, rest) = cards(note);
        let found: Vec<_> = found
            .iter()
            .map(|c| (c.front.as_str(), c.back.as_str(), c.later))
            .collect();
        let code = "```py\na = 1\n\nb = 2\n```\nA tree";
        let all = [
            ("What is ATP", "Energy currency", false),
            ("Glucose", "Sugar", false),
            ("Sugar", "Glucose", true),
            (
                "What happens in\nthe matrix?",
                "- Krebs cycle\n- Oxidation",
                false,
            ),
            ("Heap", code, false),
            (code, "Heap", true),
        ];
        assert_eq!(found, all);
        for gone in ["ATP", "Glucose", "Krebs", "Heap", "A tree"] {
            assert!(!rest.contains(gone), "{gone}: {rest}");
        }
        assert!(rest.contains("Cells need it.") && rest.contains("Left alone."));
        let in_properties = "---\ntags: [flashcards]\n---\nATP::Energy";
        assert_eq!(pairs(in_properties), [pair("ATP", "Energy")]);
        let same_line = "Osmosis::Water moves #flashcards\n";
        assert_eq!(pairs(same_line).len(), 1);
    }

    #[test]
    fn finds_cards_of_logseq() {
        let note = "- # Biology\n\t- What is ATP? #card\n\t\t- Energy currency\n\
            \t- Name two sugars #card\n\t\t- Glucose\n\t\t\t- in blood\n\t\t- Fructose\n\
            \t- Not a card\n- No answer yet #card\n";
        let all = [
            pair("What is ATP?", "Energy currency"),
            pair("Name two sugars", "- Glucose\n\t- in blood\n- Fructose"),
        ];
        assert_eq!(pairs(note), all);
        let rest = cards(note).1;
        assert!(rest.contains("Not a card") && rest.contains("No answer yet"));
        assert_eq!(
            pairs("## Osmosis? #card\nWater moves\n\nMore"),
            [pair("Osmosis?", "Water moves")]
        );
    }

    #[test]
    fn finds_words_to_guess() {
        let note = "Intro\n- The {{c1::cell}} makes {{c2::ATP::a carrier}}, and the {{c1::cell}} {{c3::$\\frac{a}{b}$}}\n\
            - The {{cloze wall}} is thick #card\n\t- and more\n";
        let all = [
            pair(
                "The […] makes ATP, and the […] $\\frac{a}{b}$",
                "The **cell** makes ATP, and the **cell** $\\frac{a}{b}$",
            ),
            pair(
                "The cell makes [a carrier], and the cell $\\frac{a}{b}$",
                "The cell makes **ATP**, and the cell $\\frac{a}{b}$",
            ),
            pair(
                "The cell makes ATP, and the cell […]",
                "The cell makes ATP, and the cell **$\\frac{a}{b}$**",
            ),
            pair("The […] is thick", "The **wall** is thick"),
        ];
        assert_eq!(pairs(note), all);
        let (found, rest) = cards(note);
        let later: Vec<_> = found.iter().map(|c| c.later).collect();
        assert_eq!(later, [false, true, true, false]);
        assert_eq!(rest, "Intro\n\t- and more\n");

        let highlights = "#flashcards\nThe ==Krebs cycle;;who?== is in the ==1;;matrix== and ==60;;a year==\n\n\
            What is ==ATP==?\n?\nEnergy\n";
        let found = pairs(highlights);
        assert_eq!(found[0], pair("What is ==ATP==?", "Energy"));
        assert_eq!(found[1].0, "The [who?] is in the matrix and 60");
        assert_eq!(found[2].0, "The Krebs cycle is in the […] and 60");
        assert_eq!(found[3].1, "The Krebs cycle is in the matrix and **60**");
    }

    #[test]
    fn leaves_what_is_no_card() {
        for note in [
            "What is ATP::Energy currency",
            "topic:: cells\n\nIs it?\n?\nYes",
            "I want to make flashcards::soon",
            "#flashcards\n`std::vector` grows",
            "#flashcards\n```cpp\nstd::vector<int> a;\n```",
            "a ==highlight== in a note",
            "#flashcards\nif a == b or c == d, and `x ==y== z`",
            "$x^{{2 a}}$ {{embed [[Kinetics]]}} {{c1::}} {{cloze }}",
            "#flashcards\n| a::b | c |",
            "#flashcards\nATP::\n\n?\nalone",
            "#cardiology is hard\nVery",
        ] {
            let (found, rest) = cards(note);
            assert_eq!(found, [], "{note}");
            assert_eq!(rest, note);
        }
    }
}
