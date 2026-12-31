//! Typed notes can carry pictures and drawings as text: thousands of letters that say nothing.
//! AI apps would read them all, and searches would show them.

pub mod pictures;

use std::collections::HashSet;
use std::ops::Range;

/// Unbroken letters from here on can be data. The longest words and web addresses are shorter, or
/// have other signs in them.
const LONG: usize = 200;

/// The note without the data in it, and without what the app keeps there for itself.
pub fn without_data(text: &str) -> String {
    let text = &without_app_lines(text);
    if !has_data(text) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<String> = None;
    for line in text.split_inclusive('\n') {
        let start = line.trim();
        if let Some(end) = &fence {
            if start.starts_with(end.as_str()) {
                fence = None;
            }
            continue;
        }
        // Drawings of Obsidian's Excalidraw.
        if let Some(ticks) = start.strip_suffix("compressed-json")
            && ticks.len() >= 3
            && ticks.chars().all(|c| c == '`')
        {
            fence = Some(ticks.to_string());
            continue;
        }
        out += &short_line(line);
    }
    out
}

/// Logseq writes these under a block, and doesn't show them.
const LOGSEQ: [&str; 21] = [
    "background-color",
    "card-ease-factor",
    "card-last-interval",
    "card-last-reviewed",
    "card-last-score",
    "card-next-schedule",
    "card-repeats",
    "collapsed",
    "created-at",
    "custom-id",
    "heading",
    "hl-color",
    "hl-page",
    "hl-stamp",
    "hl-type",
    "id",
    "last-modified-at",
    "logseq.order-list-type",
    "ls-type",
    "query-table",
    "updated-at",
];

/// Folding a block or going over a flashcard changes the file, but not what the student wrote. It
/// would look as if they revised the note again and again.
fn without_app_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split_inclusive('\n');
    while let Some(line) = lines.next() {
        let start = line.trim();
        // When Logseq's timer for a task ran.
        if start == ":LOGBOOK:" {
            let mut after = lines.clone();
            if after.any(|l| l.trim() == ":END:") {
                lines = after;
                continue;
            }
        }
        let is_logseq = start
            .split_once("::")
            .is_some_and(|(name, value)| LOGSEQ.contains(&name) && value.starts_with(' '));
        // The days Obsidian's Spaced Repetition plugin plans: for a whole note, and for a card.
        let is_planned = ["sr-due: ", "sr-interval: ", "sr-ease: "]
            .iter()
            .any(|name| line.starts_with(name));
        if is_logseq || is_planned {
            continue;
        }
        let mut rest = line;
        while let Some((before, plan)) = rest.split_once("<!--SR:") {
            let Some((_, after)) = plan.split_once("-->") else {
                break;
            };
            out += before;
            rest = after;
        }
        // The plan of a card can have a line for itself.
        if rest.len() == line.len() || !rest.trim().is_empty() || !line.starts_with("<!--SR:") {
            out += rest;
        }
    }
    out
}

/// The note without the properties (tags and such) Obsidian keeps between two lines of "---" at
/// its start.
pub fn without_properties(text: &str) -> &str {
    let rest = text.trim_start_matches('\u{feff}');
    let Some((first, rest)) = rest.split_once('\n') else {
        return text;
    };
    if first.trim_end() != "---" {
        return text;
    }
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        at += line.len();
        if line.trim_end() == "---" {
            return &rest[at..];
        }
    }
    text
}

/// Nothing is in the note yet but its properties and title, as when a link to it made it.
pub fn is_empty(text: &str) -> bool {
    let mut lines = without_properties(text)
        .lines()
        .map(str::trim)
        .filter(|l| l.chars().any(char::is_alphanumeric));
    let title = |l: &str| l.trim_start_matches('#').starts_with(' ') && l.starts_with('#');
    lines.next().is_none_or(title) && lines.next().is_none()
}

/// The tag for flashcards of Obsidian's Spaced Repetition, in the text or in the properties.
pub fn has_flashcards(text: &str) -> bool {
    text.to_lowercase().contains("flashcard")
}

/// A formula between `\(` and `\)`, or `\[` and `\]` for one on its own line: where it is, and what
/// is inside. This is how AI apps write them when someone copies an answer into their notes.
pub struct Bracketed<'a> {
    pub place: Range<usize>,
    pub latex: &'a str,
    pub block: bool,
}

/// The first one in a text.
pub fn bracketed(text: &str) -> Option<Bracketed<'_>> {
    let mut from = 0;
    while let Some(at) = text[from..].find('\\') {
        let start = from + at;
        let rest = &text[start + 1..];
        // What stands behind a backslash belongs to it: "\\\\[2pt]" is a new line in a matrix.
        from = start + 1 + rest.chars().next().map_or(0, char::len_utf8);
        let (close, block) = match rest.as_bytes().first() {
            Some(b'(') => ("\\)", false),
            Some(b'[') => ("\\]", true),
            _ => continue,
        };
        let inside = &text[from..];
        let Some(length) = inside.find(close) else {
            continue;
        };
        let latex = &inside[..length];
        // Some apps write "\[1\]" for "[1]".
        let is_formula = latex.contains(['\\', '^', '_', '=', '+', '<', '>'])
            || !block && latex.trim().chars().count() == 1;
        if is_formula && !latex.contains(['$', '`']) && !latex.contains("\n\n") {
            let place = start..from + length + close.len();
            return Some(Bracketed {
                place,
                latex,
                block,
            });
        }
    }
    None
}

pub fn has_data(text: &str) -> bool {
    text.contains("```compressed-json") || runs(text).any(is_data)
}

/// Pieces of a text that only have letters data is written in (base64).
fn runs(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '+' && c != '/')
        .filter(|run| run.len() >= LONG)
}

/// A row of DNA is long too, but has few kinds of letters.
fn is_data(run: &str) -> bool {
    run.bytes().collect::<HashSet<_>>().len() > 30
}

fn short_line(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    for run in runs(line).filter(|r| is_data(r)) {
        let Some((before, after)) = rest.split_once(run) else {
            break;
        };
        // "data:image/png;base64," says what comes next.
        let kept = match before.rfind("data:") {
            Some(at) if before.ends_with(";base64,") => &before[..at],
            _ => before,
        };
        out += kept;
        rest = after.trim_start_matches('=');
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(letters: usize) -> String {
        const KINDS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        (0..letters)
            .map(|i| KINDS[(i * 37 + i / 64) % 64] as char)
            .collect()
    }

    #[test]
    fn takes_out_pictures_and_drawings() {
        let picture = format!(
            "ATP ![cell](data:image/png;base64,{}==) and more\n",
            data(5000)
        );
        assert_eq!(without_data(&picture), "ATP ![cell]() and more\n");
        let two = format!("a {} b {} c", data(300), data(400));
        assert_eq!(without_data(&two), "a  b  c");
        let drawing = format!(
            "## Text Elements\nKrebs cycle ^x1\n%%\n## Drawing\n```compressed-json\n{}\n\n{}\n```\n%%\nafter",
            data(256),
            data(40)
        );
        let left = "## Text Elements\nKrebs cycle ^x1\n%%\n## Drawing\n%%\nafter";
        assert_eq!(without_data(&drawing), left);
    }

    #[test]
    fn takes_out_what_apps_write_for_themselves() {
        let logseq = "- What is ATP? #card\n  card-last-interval:: 4\n  card-next-schedule:: 2026-12-22T00:00:00.000Z\n  collapsed:: true\n\t- Energy\n\t  id:: 6581c2b0-1111\n- DONE Read\n  :LOGBOOK:\n  CLOCK: [2026-12-01 Tue 10:00:00]\n  :END:\n";
        assert_eq!(
            without_data(logseq),
            "- What is ATP? #card\n\t- Energy\n- DONE Read\n"
        );
        let obsidian = "---\ntags: review\nsr-due: 2026-12-22\nsr-interval: 3\nsr-ease: 250\n---\nATP::Energy <!--SR:!2026-12-22,3,250-->\n\nCell\n?\nUnit of life\n<!--SR:!2026-12-22,3,250!2026-12-25,4,270-->\nnext";
        assert_eq!(
            without_data(obsidian),
            "---\ntags: review\n---\nATP::Energy \n\nCell\n?\nUnit of life\nnext"
        );
        // What a student wrote in the same way stays.
        for text in [
            "id::type\nheading: a\nstatus:: done\nATP:: energy\n",
            ":LOGBOOK: never ends\n:LOGBOOK:\nText",
            "a <!--SR: open\n<!-- mine -->\n\n",
        ] {
            assert_eq!(without_data(text), text);
        }
    }

    #[test]
    fn knows_a_note_without_anything_in_it() {
        for text in [
            "",
            " \n\n",
            "# Mitosis\n",
            "---\ntags: [biology]\ncreated: 2026-12-01\n---\n",
            "---\ntags: [biology]\n---\n# Mitosis\n\n- \n---\n",
        ] {
            assert!(is_empty(text), "{text:?}");
        }
        for text in [
            "Cells divide",
            "#biology",
            "![[cell.png]]",
            "# Mitosis\nprophase",
            "# Mitosis\n## Prophase\n",
            "---\ntags: [biology]\n---\nx = 2",
            "細胞",
        ] {
            assert!(!is_empty(text), "{text:?}");
        }
    }

    #[test]
    fn keeps_what_someone_wrote() {
        let address = format!(
            "https://example.com/{}",
            "some-page/and_another?x=1&".repeat(20)
        );
        for text in [
            "ACGTTGCA".repeat(100),
            "a".repeat(5000),
            "細胞は生命の基本単位".repeat(100),
            address,
            "```json\n{\"a\": 1}\n```\n".into(),
        ] {
            assert_eq!(without_data(&text), text);
        }
    }
}
