//! What kind of note is it? A note of a day has meals and the weather next to a lecture, and a
//! syllabus says when things are due. "Weather" can also be what a course is about, so such names
//! only count in a note of that kind.

use super::abroad;
use super::parts::marked_up;
use super::worth::heading_of;
use super::{LABELS, only_words_of};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Day,
    Syllabus,
    Other,
}

/// Folders and titles of notes about days.
const DIARIES: [&str; 8] = [
    "daily",
    "daily note",
    "daily notes",
    "dailies",
    "daily log",
    "journal",
    "journals",
    "diary",
];
/// Parts that a note of a day has. Two of them tell what it is.
const SIGNS: [&str; 26] = [
    "to do",
    "todo",
    "to-do",
    "todos",
    "to-do list",
    "todo list",
    "to do list",
    "tasks",
    "gratitude",
    "grateful for",
    "habits",
    "habit tracker",
    "shopping",
    "shopping list",
    "groceries",
    "errands",
    "meals",
    "food",
    "workout",
    "gym",
    "mood",
    "sleep",
    "weather",
    "priorities",
    "tomorrow",
    "quote of the day",
];
/// More of them. A lecture can have these too, so they tell nothing about the note.
const DAY: [&str; 20] = [
    "schedule",
    "agenda",
    "exercise",
    "energy",
    "water",
    "goals",
    "today's goals",
    "goals for today",
    "daily goals",
    "today's priorities",
    "top priorities",
    "top 3",
    "top 3 priorities",
    "plan for tomorrow",
    "journal",
    "diary",
    "reflection",
    "reflections",
    "daily reflection",
    "homework",
];
/// Parts of a syllabus. One of them tells a syllabus from a list of what to learn for an exam.
const SYLLABUS: [&str; 15] = [
    "grading",
    "grading policy",
    "grading scale",
    "assessment",
    "assessments",
    "office hours",
    "policies",
    "course policies",
    "late policy",
    "late work",
    "attendance",
    "academic integrity",
    "course description",
    "required materials",
    "required texts",
];

pub fn kind(notebook: &str, note: &str) -> Kind {
    let mut path: Vec<&str> = notebook.split('/').collect();
    let file = path.pop().unwrap_or("");
    let names = || {
        let lines = marked_up(note).filter(|(_, code)| !code);
        lines.filter_map(|(line, _)| heading_of(line))
    };
    let titles = || [file].into_iter().chain(names().take(1));

    let is_syllabus = |title: &str| {
        let title = title.to_lowercase();
        let mut words = title.split(|c: char| !c.is_alphanumeric());
        words.any(|word| word == "syllabus")
    };
    if titles().any(is_syllabus) && names().any(|name| is_one_of(name, &SYLLABUS)) {
        return Kind::Syllabus;
    }
    let is_date = |title: &str| {
        let says = title.chars().any(char::is_alphanumeric);
        says && only_words_of(title, &[LABELS])
    };
    let is_diary = path
        .iter()
        .any(|folder| is_one_of(folder, &DIARIES) || is_one_of(folder, abroad::DIARIES))
        || titles().any(|title| is_one_of(title, &DIARIES) || is_one_of(title, abroad::DIARIES));
    let is_sign = |name: &&str| is_one_of(name, &SIGNS) || is_one_of(name, abroad::SIGNS);
    let signs = names().filter(is_sign).count();
    if titles().any(is_date) && (is_diary || signs >= 2) {
        return Kind::Day;
    }
    Kind::Other
}

impl Kind {
    /// Is this the name of a part that says nothing about a subject? `under` is there when the part
    /// belongs to another one: "Physics: Reflection" is about light.
    pub fn is_around(self, name: &str, under: bool) -> bool {
        match self {
            Kind::Day => {
                let lists: [&[&str]; 4] = [&SIGNS, &DAY, abroad::SIGNS, abroad::DAY];
                !under && lists.iter().any(|names| is_one_of(name, names))
            }
            Kind::Syllabus => true,
            Kind::Other => false,
        }
    }
}

/// "✅ Tasks:" is "tasks".
pub fn is_one_of(name: &str, names: &[&str]) -> bool {
    let name = name.replace('’', "'").to_lowercase();
    names.contains(&name.trim_matches(|c: char| !c.is_alphanumeric()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_of_a_day_is_known_by_its_date_and_its_parts() {
        let two = "# Friday\n\n## Meals\n\noats\n\n## 😴 Sleep\n\n6h\n";
        for (notebook, note) in [
            ("Daily/2026-12-07", "Osmosis"),
            ("Notes/2026-12-07", two),
            ("Notes/Some day", two),
            ("Journal/December 7, 2026", ""),
            ("Tagebuch/Montag, 7. Dezember", ""),
            ("Notas/2026-12-07", "## Tareas\n\n## Ósmosis\n\n## Clima\n"),
        ] {
            assert_eq!(kind(notebook, note), Kind::Day, "{notebook}");
        }
        for (notebook, note) in [
            ("Psychology/2026-12-07", "# Sleep\n\n## REM\n"),
            ("Health/Habits", "# Habits\n\n## Sleep\n\n## Food\n"),
            ("Daily/Osmosis", "# Osmosis"),
            ("Physics/2026-12-07", "## Reflection\n\n## Energy\n"),
            ("", ""),
        ] {
            assert_eq!(kind(notebook, note), Kind::Other, "{notebook}");
        }
        let syllabus = "# BIO 101 Syllabus\n\n## Assessment\n";
        assert_eq!(kind("Bio/Info", syllabus), Kind::Syllabus);
        let exam = "# Physics syllabus\n\n## Waves\n\n## Energy\n";
        assert_eq!(kind("Physics/Syllabus", exam), Kind::Other);
    }
}
