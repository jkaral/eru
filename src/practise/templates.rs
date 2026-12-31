//! Notes that others are made from: "# {{title}}", "## Key ideas", "## Summary". The folder that
//! Obsidian takes them from is left out when eru looks for notes. These lie somewhere else.

use super::kinds::is_one_of;
use super::letters;
use super::parts::marked_up;
use super::worth::heading_of;
use crate::typed::without_properties;

/// With this many letters of its own, a note says something.
const SAYS_SOMETHING: usize = 8;
const FOLDERS: [&str; 8] = [
    "template",
    "templates",
    "note templates",
    "vorlagen",
    "modèles",
    "plantillas",
    "modelli",
    "modelos",
];
const WORDS: [&str; 5] = ["template", "vorlage", "modèle", "plantilla", "modello"];
/// What Obsidian and other apps put in when a note is made.
const FIELDS: [&str; 6] = ["title", "date", "time", "yesterday", "tomorrow", "name"];

/// Is this a note to make others from, and not one to look at again? A name alone doesn't say so:
/// "Lease template" can be about law. Nor does one "{{date}}" that was left standing.
pub fn is_template(notebook: &str, note: &str) -> bool {
    let has_field = marked_up(note).any(|(line, code)| !code && has_field(line));
    let is_named = is_named(notebook);
    has_field && is_named || (has_field || is_named) && says_nothing(without_properties(note))
}

fn is_named(notebook: &str) -> bool {
    let mut folders = notebook.split('/');
    let file = folders.next_back().unwrap_or("").to_lowercase();
    let mut words = file.split(|c: char| !c.is_alphanumeric());
    words.any(|word| WORDS.contains(&word)) || folders.any(|folder| is_one_of(folder, &FOLDERS))
}

/// "{{title}}", "{{date:YYYY-MM-DD}}" or "<% tp.file.title %>". Flashcards have "{{c1::ATP}}".
fn has_field(line: &str) -> bool {
    let is_field = |rest: &str| {
        let name = rest.split(['}', ':']).next().unwrap_or("").trim();
        rest.contains("}}") && FIELDS.contains(&name.to_lowercase().as_str())
    };
    line.split("{{").skip(1).any(is_field) || line.contains("<%") && line.contains("tp.")
}

/// Are there only headings, places to fill in and empty tables?
fn says_nothing(body: &str) -> bool {
    let mut count = 0;
    let mut is_in_table = false;
    for (line, code) in marked_up(body) {
        let line = line.trim();
        // The first row of a table says what comes below it.
        let is_first = line.starts_with('|') && !is_in_table;
        is_in_table = line.starts_with('|');
        let is_label = line.trim_end_matches(['*', '_', ' ']).ends_with(':');
        let is_field = has_field(line);
        if code || !(is_first || is_label || is_field || heading_of(line).is_some()) {
            count += letters(line, char::is_alphanumeric);
        }
    }
    count < SAYS_SOMETHING
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_to_make_others_from_is_a_template() {
        let lecture = "# {{title}}\n\n**Date:** {{date}}\n\n## Summary\nWrite two sentences.\n";
        let empty = "# Lecture\n\n**Topic:**\n\n## Words\n| Word | Meaning |\n|---|---|\n|  |  |\n\n## Questions\n- \n";
        for (notebook, note) in [
            ("Templates/Lecture", lecture),
            ("Biology/Lecture template", lecture),
            ("Biology/Lecture template", empty),
            ("Vorlagen/Vorlesung", empty),
            (
                "Daily/New day",
                "# {{date:YYYY-MM-DD}}\n\n## Tasks\n- [ ] \n\n## Notes\n",
            ),
            (
                "Reading",
                "---\ndate: {{date}}\n---\n# <% tp.file.title %>\n\n## Main idea\n",
            ),
        ] {
            assert!(is_template(notebook, note), "{notebook}: {note}");
        }
        for (notebook, note) in [
            // It was filled in by hand.
            ("Biology/Osmosis", lecture),
            ("Biology/Lecture 4", empty),
            (
                "Law/Lease template",
                "# Lease\n\nNames the landlord and the rent.\n",
            ),
            (
                "Templates/Cornell",
                "# Cornell\n\nCover the notes, and use the cues.\n",
            ),
            ("Bio/Cards", "The cell gets {{c1::ATP}} from sugar"),
            ("Web/Jinja", "# Jinja\n\n```\n{{ title }}\n```\n"),
            ("CS/Templates in C++", "# Causes\n\n## One\n\n## Two\n"),
            ("", ""),
        ] {
            assert!(!is_template(notebook, note), "{notebook}: {note}");
        }
    }
}
