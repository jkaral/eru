//! Lectures that were written down word by word: who speaks is in front of what they say, and the
//! first page says who may use it. Nobody has to know that by heart.

/// Who speaks in a lecture. In a play or a court case, the names are what it is about.
const WHO: [&str; 8] = [
    "PROFESSOR",
    "AUDIENCE",
    "STUDENT",
    "STUDENTS",
    "LECTURER",
    "INSTRUCTOR",
    "SPEAKER",
    "GUEST SPEAKER",
];
/// Fewer names than this can be something else.
const FEWEST: usize = 3;
/// A name is no longer than this.
const MOST_WORDS: usize = 4;

/// Are these the pages of a lecture that was written down?
pub fn is_lecture<'a>(pages: impl Iterator<Item = &'a str> + Clone) -> bool {
    let lines = pages.clone().flat_map(str::lines);
    let who = lines.filter_map(speaker);
    let first = pages.take(1).flat_map(str::lines);
    who.filter(|(name, _)| WHO.contains(name)).count() >= FEWEST
        || first.take(3).any(|l| l.starts_with("MITOCW |"))
}

/// "PROFESSOR" and what they say.
fn speaker(line: &str) -> Option<(&str, &str)> {
    let (name, said) = line.trim().split_once(':')?;
    let is_end = said.is_empty() || said.starts_with(' ');
    let is_who = is_name(name) || WHO.contains(&name.to_uppercase().as_str());
    (is_end && is_who).then_some((name, said.trim_start()))
}

/// "CATHERINE DRENNAN", "PROFESSOR" and "SPEAKER 1".
fn is_name(name: &str) -> bool {
    let is_sign = |c: char| c.is_uppercase() || c.is_ascii_digit() || " .'’-".contains(c);
    name.chars().filter(|c| c.is_uppercase()).count() >= 3
        && name.chars().all(is_sign)
        && name.split_whitespace().count() <= MOST_WORDS
}

/// What was said on a page, without the names and the licence.
pub fn said(page: &str) -> String {
    let mut out: Vec<&str> = vec![];
    for paragraph in page.split("\n\n") {
        let small = paragraph.to_lowercase();
        if small.contains("provided under a creative commons")
            || small.trim_start().starts_with("mitocw |")
        {
            continue;
        }
        if !out.is_empty() {
            out.push("");
        }
        for line in paragraph.lines() {
            let Some((_, said)) = speaker(line) else {
                out.push(line);
                continue;
            };
            // "CATHERINE" can stand on a line of its own, above "DRENNAN:".
            if said.is_empty() && out.last().is_some_and(|l| is_name(l)) {
                out.pop();
            }
            if !said.is_empty() {
                out.push(said);
            }
        }
    }
    out.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lecture_is_what_was_said() {
        let page = "MITOCW | Lecture 3\n\nThe following content is provided under a Creative Commons license.\nYour support will help.\n\nANN\nSMITH:\nSo what is supply?\n\nAUDIENCE: How much there is.\n\nPROFESSOR: Right. And demand?\nNote: it falls";
        assert!(is_lecture([page].into_iter()));
        assert_eq!(
            said(page),
            "So what is supply?\n\nHow much there is.\n\nRight. And demand?\nNote: it falls"
        );
        let talk = "PROFESSOR: One.\nAUDIENCE: Two?\nPROFESSOR: Yes.\nProfessor: No.";
        assert!(is_lecture([talk].into_iter()));
        assert_eq!(said(talk), "One.\nTwo?\nYes.\nNo.");
        let play = "HAMLET: To be.\nOPHELIA: My lord?\nHAMLET: Words.\nOPHELIA: What?";
        assert!(!is_lecture([play].into_iter()));
    }
}
