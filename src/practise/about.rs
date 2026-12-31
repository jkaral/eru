//! What a notebook is about when its name doesn't say so. "2026-12-07" and "Lecture 5" tell a
//! student nothing in a list of twenty, but their headings do.

use super::kinds::{self, Kind};
use super::parts;
use super::worth::is_worth;
use super::{
    LABELS, PLACES, general, heading, is_note, is_numbered_work, only_words_of, title_of_file,
};
use crate::db::PageText;
use crate::typed::without_properties;

/// More subjects of one day than this don't fit on a line.
const MOST: usize = 3;

/// Does the name of a notebook only say when or where in a course it is from?
pub fn says_nothing(notebook: &str) -> bool {
    title_of_file(notebook).is_none_or(is_numbered_work)
}

/// The subjects of a notebook, from its first page.
pub fn about(notebook: &str, first: &PageText) -> Option<String> {
    // What a note app made of handwriting is often no words at all.
    if first.rough_text {
        return None;
    }
    let says = |name: &str| {
        !name.is_empty() && !only_words_of(name, &[LABELS, PLACES]) && !is_numbered_work(name)
    };
    let title = heading(&first.text);
    let mut names: Vec<String> = vec![];
    if is_note(first) {
        let body = without_properties(&first.text);
        let kind = kinds::kind(notebook, body);
        let all = parts::filled(body);
        // The title is about the whole note, unless it is the first of several parts.
        let is_part = all.iter().any(|part| part.name == title);
        // "Report 1" has "Aim" and "Results" like every other report.
        let is_work = is_numbered_work(&title);
        if kind == Kind::Day || is_work || is_part || parts::only_filled(body, &title).is_some() {
            let worth = all.iter().filter(|p| is_worth(kind, &p.name, &p.text));
            let worth: Vec<_> = worth.collect();
            for part in &worth {
                // "Biology: Osmosis" and "Biology: Cells" are both about biology.
                let above = part.name.split(": ").next();
                let above = above.filter(|name| worth.len() > 1 && says(name));
                let name = above.unwrap_or(&part.name);
                let tells = !is_work || !general::is_general(name);
                if says(name) && tells && !names.iter().any(|n| n == name) {
                    names.push(name.to_string());
                }
            }
            names.truncate(MOST);
            return (!names.is_empty()).then(|| names.join(", "));
        }
    }
    says(&title).then_some(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(text: &str) -> PageText {
        PageText {
            page: 1,
            text: text.into(),
            handwritten: false,
            rough_text: false,
            picture: None,
            image_path: None,
            in_pdf: false,
        }
    }

    #[test]
    fn a_name_that_is_only_a_date_or_a_number_says_nothing() {
        for name in [
            "Daily Notes/2026-12-07",
            "Biology/Week 3",
            "Lecture 5.pptx",
            "Monday, December 7",
            "Untitled 2",
            "Chemistry/Lab report 1",
            "Homework 3",
        ] {
            assert!(says_nothing(name), "{name}");
        }
        for name in [
            "Biology/Osmosis",
            "2026-12-07 Osmosis",
            "Lecture 5 Cells",
            "Set theory 1",
            "Lab safety",
        ] {
            assert!(!says_nothing(name), "{name}");
        }
    }

    #[test]
    fn a_note_is_about_its_title_or_its_parts() {
        let day = "# Monday, December 7\n\n## Tasks\n- [ ] email Sam about the lab\n\n";
        for (name, text, wanted) in [
            (
                "Daily/2026-12-07",
                format!(
                    "{day}## Biology\n### Osmosis\nWater moves\n### Cells\nHave walls\n## History\nVersailles, 1919\n## Journal\nTired today\n"
                ),
                Some("Biology, History"),
            ),
            (
                "Daily/2026-12-07",
                format!("{day}## Osmosis\nWater moves\n"),
                Some("Osmosis"),
            ),
            ("Daily/2026-12-07", day.to_string(), None),
            (
                "Bio/Week 3",
                "# Week 3: Cell division\n\n## Prophase\nOne thing\n\n## Anaphase\nAnother thing\n"
                    .into(),
                Some("Week 3: Cell division"),
            ),
            (
                "Bio/Week 3",
                "## Prophase\nOne thing\n\n## Anaphase\nAnother thing\n".into(),
                Some("Prophase, Anaphase"),
            ),
            (
                "Chem/Report 1",
                "# Report 1\n\n## Aim\nFind the acid\n\n## Titration curve\nIt is steep\n\n## Results\n0.1 M\n"
                    .into(),
                Some("Titration curve"),
            ),
            (
                "Chem/Report 1",
                "# Report 1\n\n## Aim\nFind the acid\n\n## Results\n0.1 M\n".into(),
                None,
            ),
            (
                "Untitled",
                "Remember: water moves to the salt\n".into(),
                Some("Remember: water moves to the salt"),
            ),
            ("Lecture 5", "# Lecture 5\n".into(), None),
            ("Lecture 5", String::new(), None),
        ] {
            assert_eq!(about(name, &note(&text)).as_deref(), wanted, "{text}");
        }
        let mut page = note("Mitosis");
        page.rough_text = true;
        assert_eq!(about("Lecture 5", &page), None);
    }
}
