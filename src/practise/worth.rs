//! What in a typed note is there to be remembered? A list of tasks, of links or of empty headings,
//! and the office hours of a teacher, are not.

use super::abroad;
use super::kinds::{Kind, is_one_of};
use super::letters;
use super::parts::marked_up;

/// With fewer letters than this, a text says nothing.
const LEAST: usize = 8;
/// A task longer than this says something about the subject.
const LONG_TASK: usize = 60;
/// Parts of any note that are about the course or the day, in small letters.
const NAMES: [&str; 37] = [
    "to do",
    "todo",
    "to-do",
    "todos",
    "to-do list",
    "todo list",
    "to do list",
    "tasks",
    "action items",
    "next steps",
    "attendees",
    "shopping list",
    "groceries",
    "errands",
    "quote of the day",
    "office hours",
    "grading",
    "grading policy",
    "late policy",
    "course policies",
    "course description",
    "academic integrity",
    "required materials",
    "textbook",
    "textbooks",
    "deadlines",
    "due dates",
    "attendance",
    "gratitude",
    "links",
    "related notes",
    "see also",
    "rubric",
    "citation",
    "full citation",
    "mla citation",
    "apa citation",
];
/// What stands in front of a line about the note itself: "Lecturer: Smith", "**Date:** 7 December".
const DETAILS: [&str; 15] = [
    "date",
    "created",
    "updated",
    "due",
    "lecturer",
    "instructor",
    "professor",
    "prof",
    "teacher",
    "attendees",
    "related",
    "tags",
    "woke up",
    "mood",
    "sleep",
];
/// Longer lines say something about it: "Sleep: the brain sorts what it learned".
const LONG_DETAIL: usize = 40;

fn is_part_around(name: &str) -> bool {
    is_one_of(name, &NAMES) || is_one_of(name, abroad::ANY_NOTE)
}

/// Is this part of a note, with this name, something to ask about?
pub fn is_worth(kind: Kind, name: &str, text: &str) -> bool {
    let (under, last) = match name.rsplit_once(": ") {
        Some((_, last)) => (true, last),
        None => (false, name),
    };
    let is_around = is_part_around(last) || kind.is_around(last, under);
    !is_around && letters_in(text) >= LEAST
}

/// Are there only tasks and links in a note, and at most a few words of the day around them? One with
/// nothing but headings can be the plan of an essay, and isn't meant.
pub fn is_only_tasks(kind: Kind, note: &str) -> bool {
    let mut has_tasks = kind == Kind::Syllabus;
    let mut is_around = has_tasks;
    // How high the last heading is that a subject has. The first one is the title.
    let mut subject = None;
    let mut is_first = true;
    let mut left = String::new();
    for (line, code) in marked_up(note) {
        if !code && let Some(name) = heading_of(line) {
            let level = line.trim().len() - line.trim().trim_start_matches('#').len();
            let under = subject.is_some_and(|subject| level > subject);
            is_around = is_part_around(name) || kind.is_around(name, under);
            if !is_around && !is_first {
                subject = Some(level);
            }
            is_first = false;
            continue;
        }
        let has_link = line.contains("[[") || line.contains("](") || line.contains("://");
        has_tasks |= code || is_around || has_link || task(line).is_some();
        if !is_around {
            left += line;
        }
    }
    // "F = ma" is short, and something to know.
    has_tasks && letters_in(&left) < 2
}

/// How many letters there are in a text to learn something from.
fn letters_in(text: &str) -> usize {
    let mut count = 0;
    let mut in_comment = false;
    // The block of code that this line is in: does it only tell an app what to show?
    let mut in_query = false;
    let mut was_code = false;
    for (line, code) in marked_up(text) {
        if code {
            if !was_code {
                let kind = line.trim().trim_start_matches(['`', '~']).to_lowercase();
                let apps = [
                    "dataview", "tasks", "query", "button", "calendar", "base", "tracker",
                ];
                in_query = apps.iter().any(|app| kind.starts_with(app));
            }
            was_code = true;
            if !in_query && !in_comment {
                count += letters(line, char::is_alphanumeric);
            }
            continue;
        }
        was_code = false;
        // Obsidian hides what is between two "%%".
        let marks = line.matches("%%").count();
        let is_hidden = in_comment || marks > 0;
        if !marks.is_multiple_of(2) {
            in_comment = !in_comment;
        }
        if !is_hidden {
            count += letters_of(line);
        }
    }
    count
}

/// The words of a heading.
pub fn heading_of(line: &str) -> Option<&str> {
    let line = line.trim();
    let words = line.trim_start_matches('#');
    (words.len() < line.len() && words.starts_with(' ')).then_some(words)
}

/// What is behind the box of a task.
fn task(line: &str) -> Option<&str> {
    let point = line.trim().trim_start_matches(['-', '*', '+', ' ', '>']);
    let boxes = ["[ ]", "[x]", "[X]", "[/]", "[-]"];
    boxes.iter().find_map(|b| point.strip_prefix(b))
}

/// The top of an exam, without "Name: ____", "Answer all questions" and "Section A: Multiple choice".
pub fn without_forms(exam: &str) -> String {
    const LONGEST: usize = 8;
    let is_section = |line: &str| {
        let small = line.trim().to_lowercase();
        let is_it = ["section ", "part ", "teil "]
            .iter()
            .any(|n| small.starts_with(n));
        is_it && small.split_whitespace().count() <= LONGEST && !small.ends_with('.')
    };
    let lines = exam.split_inclusive('\n');
    lines
        .filter(|l| !is_form(l) && !is_instruction(l) && !is_section(l))
        .collect()
}

/// How many letters of a line are its own: not of a heading, a short task or a link.
fn letters_of(line: &str) -> usize {
    if heading_of(line).is_some() {
        return 0;
    }
    if let Some(task) = task(line) {
        let long = letters(task, char::is_alphanumeric);
        return if long > LONG_TASK { long } else { 0 };
    }
    if is_form(line) || is_instruction(line) {
        return 0;
    }
    if line.len() <= LONG_DETAIL
        && line
            .split_once(':')
            .is_some_and(|d| is_one_of(d.0, &DETAILS))
    {
        return 0;
    }
    letters(&without_links(line), char::is_alphanumeric)
}

/// "Name: ______   Period: ___", the top of a worksheet.
pub fn is_form(line: &str) -> bool {
    let mut names = line
        .split("__")
        .map(|name| name.trim_matches(['_', ' ', '*', '\n', '\r', '\t']));
    line.contains("__")
        && !line.contains("**")
        && names.all(|name| name.is_empty() || name.ends_with(':'))
}

/// "Answer all questions. You have 60 minutes.", at the top of an exam.
fn is_instruction(line: &str) -> bool {
    const STARTS: [&str; 14] = [
        "answer all",
        "answer any",
        "answer the following",
        "answer each",
        "time allowed",
        "time limit",
        "total marks",
        "total points",
        "show your work",
        "show all your",
        "circle the correct",
        "choose the correct",
        "choose the best",
        "calculators are",
    ];
    const LONGEST: usize = 120;
    let words = line
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    words.len() <= LONGEST && STARTS.iter().any(|start| words.starts_with(start))
}

fn without_links(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find('[') {
        let from = &rest[at..];
        // A picture is something to look at, and what is written on it is in the note.
        let is_picture = rest[..at].ends_with('!');
        let end = if from.starts_with("[[") {
            from.find("]]").map(|end| end + 2)
        } else {
            let close = from.find("](");
            close.and_then(|close| Some(close + from[close..].find(')')? + 1))
        };
        let Some(end) = end.filter(|_| !is_picture) else {
            out += &rest[..=at];
            rest = &rest[at + 1..];
            continue;
        };
        out += &rest[..at];
        rest = &from[end..];
    }
    out += rest;
    let is_tag = |word: &str| word.starts_with('#') && word.contains(char::is_alphabetic);
    let is_address =
        |word: &&str| !(word.contains("://") || word.starts_with("www.") || is_tag(word));
    out.split_whitespace()
        .filter(is_address)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_to_fill_in_says_nothing() {
        assert_eq!(letters_in("Name: ______   Period: ___\n"), 0);
        assert!(letters_in("The ____ makes: ATP") > 0);
        assert!(letters_in("__Mitosis:__ makes two cells") > 0);
    }

    #[test]
    fn what_is_there_to_be_learned_is_worth_a_question() {
        for (name, text) in [
            ("Tasks", "Know the phases of mitosis and what happens"),
            ("Monday: Office hours", "Tuesday 2 to 4 PM"),
            ("", "- [ ] email Sam\n- [x] laundry\n"),
            (
                "Biology",
                "# Biology\n\n- [[Mitosis]]\n- [[Cell cycle|The cycle]]\n",
            ),
            ("Links", "- https://en.wikipedia.org/wiki/Mitosis"),
            (
                "More",
                "- https://en.wikipedia.org/wiki/Mitosis\n- [Crash](https://a.b/c)",
            ),
            (
                "Papers",
                "```dataview\nTABLE author, year FROM #paper SORT year\n```\n",
            ),
            (
                "Board",
                "%% kanban:settings\n```\n{\"kanban-plugin\":\"basic\"}\n```\n%%",
            ),
            ("", "# Title\n\n## Key ideas\n\n## Summary of it\n"),
            ("", ""),
            ("é", "é"),
        ] {
            assert!(!is_worth(Kind::Other, name, text), "{name}: {text}");
        }
        for (name, text) in [
            ("Mitosis", "Prophase, metaphase"),
            ("Mitosis", "- [[Prophase]]: chromosomes condense"),
            (
                "Sorting",
                "```python\ndef merge_sort(a):\n    return a\n```",
            ),
            (
                "Week 3",
                "- [ ] Prove that every bounded sequence of real numbers has a subsequence that converges",
            ),
            ("Board", "![[board.jpg]]"),
            ("Vectors", "a[i] and b[j] multiply"),
            ("Grading of diamonds", "Cut, colour, clarity, carat"),
        ] {
            assert!(is_worth(Kind::Other, name, text), "{name}: {text}");
        }
    }

    #[test]
    fn a_note_with_only_tasks_and_links_is_nothing_to_review() {
        for note in [
            "- [ ] email Sam\n- [x] laundry\n",
            "# Thursday\n\n#daily\n\n## Tasks\n\nemail Sam\n\n## Notes\n",
            "# Biology\n\n- [[Mitosis]]\n- [[Cell cycle|The cycle]]\n",
            "```dataview\nTABLE author FROM #paper\n```\n",
        ] {
            assert!(is_only_tasks(Kind::Other, note), "{note}");
        }
        for note in [
            "",
            "# Causes of the war\n\n## Militarism\n\n## Alliances\n",
            "F = ma",
            "- [ ] email Sam\n\nF = ma\n",
            "## Tasks\n\n- [ ] email Sam\n\n## Lecture\n\nOsmosis moves water\n",
            "![[board.jpg]]\n- [[Mitosis]]\n",
            "```python\nprint(1)\n```\n",
        ] {
            assert!(!is_only_tasks(Kind::Other, note), "{note}");
        }
    }

    #[test]
    fn the_parts_of_a_day_are_nothing_to_learn() {
        for (name, text) in [
            ("Meals", "oats, pasta and salad"),
            ("🌧 Weather", "Rain, 4 degrees"),
            ("Reflection", "Pretty tired today"),
            ("Top 3 priorities", "1. Finish the essay\n2. Run"),
        ] {
            assert!(!is_worth(Kind::Day, name, text), "{name}");
            assert!(is_worth(Kind::Other, name, text), "{name}");
        }
        assert!(is_worth(
            Kind::Day,
            "Physics: Reflection",
            "Angles are equal"
        ));
        for (name, text) in [
            (
                "Lecture 3",
                "**Date:** 2026-12-07\nLecturer: Anna Smith\nRelated: [[Osmosis]]",
            ),
            ("Action items:", "- Leo books the room"),
            ("See also", "- [[Diffusion]] for the simple case"),
        ] {
            assert!(!is_worth(Kind::Other, name, text), "{name}");
        }
        let day = "# 2026-12-10\n\n## Meals\n\noats and pasta\n\n## Mood\n\nvery good\n";
        assert!(is_only_tasks(Kind::Day, day));
        assert!(!is_only_tasks(Kind::Other, day));
        let physics = format!("{day}\n## Physics\n\n### Energy\n\nIt is never lost\n");
        assert!(!is_only_tasks(Kind::Day, &physics));
        let syllabus = "# Syllabus\n\n## Assessment\n\nMidterm 30%, final 70%\n";
        assert!(is_only_tasks(Kind::Syllabus, syllabus));
    }
}
