//! What in a typed note is there to be remembered? A list of tasks, of links or of empty headings,
//! and the office hours of a teacher, are not.

use super::letters;
use super::parts::marked_up;

/// With fewer letters than this, a text says nothing.
const LEAST: usize = 8;
/// A task longer than this says something about the subject.
const LONG_TASK: usize = 60;
/// Parts of a note that are about the course or the day, in small letters.
const NAMES: [&str; 14] = [
    "to do",
    "todo",
    "to-do",
    "todos",
    "tasks",
    "office hours",
    "grading",
    "textbook",
    "textbooks",
    "deadlines",
    "due dates",
    "attendance",
    "gratitude",
    "links",
];

/// Is this part of a note, with this name, something to ask about?
pub fn is_worth(name: &str, text: &str) -> bool {
    let last = name
        .rsplit(": ")
        .next()
        .unwrap_or(name)
        .trim()
        .to_lowercase();
    !NAMES.contains(&last.as_str()) && says_something(text)
}

fn says_something(text: &str) -> bool {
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
        if count >= LEAST {
            return true;
        }
    }
    count >= LEAST
}

/// How many letters of a line are its own: not of a heading, a short task or a link.
fn letters_of(line: &str) -> usize {
    let line = line.trim();
    let words = line.trim_start_matches('#');
    if words.len() < line.len() && words.starts_with(' ') {
        return 0;
    }
    let point = line.trim_start_matches(['-', '*', '+', ' ', '>']);
    let boxes = ["[ ]", "[x]", "[X]", "[/]", "[-]"];
    if let Some(task) = boxes.iter().find_map(|b| point.strip_prefix(b)) {
        let long = letters(task, char::is_alphanumeric);
        return if long > LONG_TASK { long } else { 0 };
    }
    letters(&without_links(point), char::is_alphanumeric)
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
    let is_address = |word: &&str| !(word.contains("://") || word.starts_with("www."));
    out.split_whitespace()
        .filter(is_address)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(!is_worth(name, text), "{name}: {text}");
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
            assert!(is_worth(name, text), "{name}: {text}");
        }
    }
}
