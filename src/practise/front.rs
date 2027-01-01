//! What stands around the title of an essay: the writer, the teacher, the course and the day. Nobody
//! has to know these by heart, and without them the title is the first thing in the text.

use super::{around, is_print_date};

/// Longer lines say something.
const LONGEST: usize = 70;
/// No essay has more of these lines.
const MOST: usize = 8;
/// What stands in front of a colon, in small letters.
const LABELS: [&str; 34] = [
    "author",
    "authors",
    "name",
    "student",
    "student name",
    "student number",
    "student id",
    "candidate number",
    "candidate name",
    "class",
    "course",
    "course code",
    "module",
    "teacher",
    "instructor",
    "professor",
    "supervisor",
    "tutor",
    "date",
    "due",
    "due date",
    "submitted",
    "submitted by",
    "submitted to",
    "submission date",
    "word count",
    "words",
    "datum",
    "autor",
    "klasse",
    "matrikelnummer",
    "auteur",
    "fecha",
    "docente",
];

/// The text of a document without these lines. A title below them gets its "#".
pub fn without_writer(text: &str) -> String {
    let mut lines = text.lines().skip_while(|l| l.trim().is_empty());
    let Some(title) = lines.next() else {
        return text.to_string();
    };
    let rest: Vec<&str> = lines.collect();
    if title.starts_with("# ") {
        let gone = front(&rest);
        if gone == 0 {
            return text.to_string();
        }
        return format!("{title}\n{}", rest[gone..].join("\n"));
    }
    // "Ann Lee", "Professor Hill", "History 101", "12 March 2026" and the title.
    let all: Vec<&str> = std::iter::once(title).chain(rest).collect();
    let gone = front(&all);
    let count = all[..gone].iter().filter(|l| !l.trim().is_empty()).count();
    let is_teacher = |l: &&str| {
        let first = l.split_whitespace().next().unwrap_or("");
        [
            "Professor",
            "Prof.",
            "Dr.",
            "Dr",
            "Mr.",
            "Mr",
            "Ms.",
            "Ms",
            "Mrs.",
            "Mrs",
        ]
        .contains(&first)
    };
    let has_teacher = all[..gone].iter().any(is_teacher);
    if count < 3 || count == 3 && !has_teacher || !is_person(title) {
        return text.to_string();
    }
    let below = &all[gone..];
    let Some(at) = below.iter().position(|l| !l.trim().is_empty()) else {
        return text.to_string();
    };
    let line = below[at].trim();
    let is_title = line.starts_with(char::is_alphanumeric)
        && line.chars().count() <= 120
        && !line.ends_with(['.', ':', ',', ';']);
    let has_more = below[at + 1..].iter().any(|l| !l.trim().is_empty());
    let mark = if is_title && has_more { "# " } else { "" };
    format!("{mark}{line}\n{}", below[at + 1..].join("\n"))
}

/// The same for the first page of an essay that was saved as a PDF, where nothing marks the title.
pub fn of_pdf(page: &str) -> String {
    // The first page of a lecture has its own rules.
    let mut top = page.lines().filter(|l| !l.trim().is_empty()).take(MOST);
    let is_lecture =
        |l: &str| around::is_part_of_school(l) || around::names_course(l) && !l.starts_with("Prof");
    if top.any(|l| is_lecture(l.trim())) {
        return page.to_string();
    }
    let as_note = without_writer(page);
    if as_note != page {
        return as_note.trim_start_matches("# ").to_string();
    }
    let (title, rest) = page.trim_start().split_once('\n').unwrap_or_default();
    let lines: Vec<&str> = rest.lines().collect();
    match front(&lines) {
        0 => page.to_string(),
        gone => format!("{title}\n\n{}", lines[gone..].join("\n").trim_start()),
    }
}

/// How many lines at the start are about who wrote it and when.
fn front(lines: &[&str]) -> usize {
    let mut gone = 0;
    let mut seen = 0;
    for (at, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        seen += 1;
        if seen > MOST || line.starts_with('#') || line.chars().count() > LONGEST {
            break;
        }
        if is_detail(line) {
            gone = at + 1;
        } else if !is_names(line) {
            break;
        }
    }
    gone
}

/// Can this be nothing else?
fn is_detail(line: &str) -> bool {
    let small = line.to_lowercase();
    let is_labelled = small
        .split_once(':')
        .is_some_and(|(label, _)| LABELS.contains(&label.trim()));
    let is_by = ["by ", "von ", "par ", "por "]
        .iter()
        .any(|by| small.starts_with(by))
        && is_names(line.split_once(' ').unwrap_or_default().1);
    is_labelled || is_by || is_day(line) || around::names_course(line)
}

/// "12 March 2026", "12. März 2026" and "March 2026", but not "Crisis of 2026".
fn is_day(line: &str) -> bool {
    let is_number = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit());
    let mut words = line
        .split([' ', ',', '.', '/', '-'])
        .filter(|w| !w.is_empty());
    let count = words.clone().count();
    let has_word = words.clone().any(|w| !is_number(w));
    let is_written = (2..=5).contains(&count)
        && words.clone().filter(|w| !is_number(w)).count() == 1
        && words.any(|w| w.len() == 4 && w.starts_with("20") && is_number(w));
    if has_word {
        is_written
    } else {
        is_print_date(line)
    }
}

/// "Ann Lee" and "Ann B. Lee", but not "The First World War".
fn is_person(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let is_article = [
        "The", "A", "An", "Der", "Die", "Das", "La", "Le", "Les", "El", "Los",
    ];
    (2..=4).contains(&words.len()) && is_names(line) && !is_article.contains(&words[0])
}

/// "Ann Lee", "Ann Lee, History 101": all of it names and numbers.
fn is_names(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let is_name = |w: &&str| {
        let small = ["de", "van", "von", "der", "la", "and", "und", "et", "&"];
        small.contains(w) || w.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit())
    };
    (1..=7).contains(&words.len())
        && line.starts_with(char::is_uppercase)
        && !line.ends_with(['.', '?', '!', ':'])
        && words.iter().all(is_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_wrote_an_essay_is_nothing_to_learn() {
        let body = "\n# Causes\nTaxes and the price of bread";
        for front in [
            "Ann Lee\n12 March 2026",
            "Ann Lee, History 101\nMarch 2026",
            "By Ann Lee\nStudent number: 1234567\nSubmitted: 12/03/2026\nWord count: 1,500",
            "Anna Müller, Klasse 10b\n12. März 2026",
            "Ann Lee\n\nHill University\n\nProfessor Lee",
        ] {
            let text = format!("# The French Revolution\n{front}\n{body}");
            let left = without_writer(&text);
            assert_eq!(left, format!("# The French Revolution\n{body}"), "{front}");
        }
        // Who it is about, and what it says.
        for text in [
            "# Evolution\nCharles Darwin\n\n# Finches\nTheir beaks",
            "# Treaty of Versailles\n28 June 1919\nGermany had to pay",
            "# The French Revolution\nIt began in 1789 and ended in 1799.",
            "# Prices\nCrisis of 2026\nBread cost more",
            "# Poems\nBy the river\nIt rhymes",
            "Ann Lee\nPresident of the country from 2026",
            "Notes about bread\n12 March 2026\nIt needs salt",
        ] {
            assert_eq!(without_writer(text), text);
        }
    }

    #[test]
    fn a_pdf_of_an_essay_loses_the_writer_too() {
        let body = "The French Revolution\n\nIn 1789 bread cost more than ever.";
        let (title, text) = body.split_once("\n\n").unwrap();
        for page in [
            format!("Ann Lee\n\nProfessor Hill\n\nHistory 101\n\n12 March 2026\n\n{body}"),
            format!("{title}\nAnn Lee\n12 March 2026\n\n{text}"),
            format!("{title}\n\nBy Ann Lee\n\nWord count: 900\n\nMarch 2026\n\n{text}"),
        ] {
            let left = of_pdf(&page);
            assert_eq!(left.replace("\n\n", "\n"), body.replace("\n\n", "\n"));
        }
        assert_eq!(of_pdf(body), body);
    }

    #[test]
    fn the_title_can_stand_below_the_writer() {
        let text = "Ann Lee\nProfessor Hill\nHistory 101\n12 March 2026\n\
            Bread and the Revolution\nIn 1789 bread cost more than ever.";
        assert_eq!(
            without_writer(text),
            "# Bread and the Revolution\nIn 1789 bread cost more than ever."
        );
    }
}
