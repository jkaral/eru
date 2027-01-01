//! Lecture notes often begin with what is in them: "Contents", "1 Stationary states 1", and the first
//! part right below it. Nobody has to know that list, but the page isn't only that list either.

use super::CONTENTS;

/// A page without the list, when there is more below it.
pub fn without_contents(page: &str) -> Option<String> {
    let lines: Vec<&str> = page.lines().collect();
    let is_empty = |at: usize| lines[at].trim().is_empty();
    let from = lines.iter().position(|l| {
        let title = l.trim().trim_end_matches(':').to_lowercase();
        CONTENTS.contains(&title.as_str())
    })?;
    let mut end = from + 1;
    let mut count = 0;
    let mut last = 0;
    let mut at = end;
    while at < lines.len() {
        if is_empty(at) {
            at += 1;
            continue;
        }
        // A long name goes on in the next line, and its page is there.
        let wraps = || lines.get(at + 1).filter(|l| !l.trim().is_empty());
        let (page, next) = match page_of(lines[at]) {
            Some(page) => (page, at + 1),
            None => match wraps().and_then(|l| number_behind(l)?.1.parse().ok()) {
                Some(page) if begins_with_number(lines[at]) => (page, at + 2),
                _ => break,
            },
        };
        if page < last {
            break;
        }
        (last, count, end, at) = (page, count + 1, next, next);
    }
    let rest = lines[end..].join("\n");
    let has_more = rest.chars().filter(|c| c.is_alphabetic()).count() >= 100;
    if count < 2 || !has_more {
        return None;
    }
    // Above it are the name of the lecture, the teacher and the day.
    let front = lines[..from].join("\n");
    let is_short = front.chars().filter(|c| c.is_alphabetic()).count() <= 120;
    let begins = rest.trim_start().lines().next();
    if is_short && begins.is_some_and(begins_with_number) {
        return Some(rest.trim_start().to_string());
    }
    Some(format!("{front}\n{rest}"))
}

/// The page that an entry ends with: 12 for "2.1 Free particles ..... 12".
fn page_of(line: &str) -> Option<u32> {
    let (name, page) = number_behind(line)?;
    let has_name = name.chars().filter(|c| c.is_alphabetic()).count() >= 3;
    let is_entry = begins_with_number(line) || name.trim_end().ends_with(['.', '…', '·']);
    page.parse().ok().filter(|_| has_name && is_entry)
}

/// "The box" and "3" of "The box ..... 3".
fn number_behind(line: &str) -> Option<(&str, &str)> {
    let (name, page) = line.trim().rsplit_once([' ', '.', '\t'])?;
    page.parse::<u32>().is_ok().then_some((name, page))
}

/// "1", "2.1" and "3." in front of a name.
fn begins_with_number(line: &str) -> bool {
    let word = line.split_whitespace().next().unwrap_or("");
    word.starts_with(|c: char| c.is_ascii_digit())
        && word.chars().all(|c| c.is_ascii_digit() || c == '.')
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "1 Free particles\n\nA particle that no force acts on keeps its speed and its \
        direction, and its wave is spread out over all of space. We begin with one of these.";

    #[test]
    fn what_is_in_the_notes_is_no_question() {
        for list in [
            "1 Free particles 1\n\n2 The box 3\n\n3 Springs 6",
            "1 Free particles ..... 1\n1.1 Waves . ...... 2\n2 The box ...3",
            "1 Free particles 1\n2 A box with walls that are\nvery high 3",
        ] {
            let page = format!("Lecture 4\n\nContents\n\n{list}\n\n{TEXT}");
            let left = without_contents(&page).unwrap();
            assert_eq!(left, TEXT, "{list}");
        }
        let text = TEXT.trim_start_matches("1 ");
        let page = format!("Lecture 4\n\nContents\n1 Free particles 1\n2 The box 3\n\n{text}");
        let left = without_contents(&page).unwrap();
        assert_eq!(left, format!("Lecture 4\n\n\n{text}"));
        // Only the list, and what only looks like one.
        for page in [
            "Contents\n\n1 Free particles 1\n\n2 The box 3",
            &format!("Contents\n\n{TEXT}"),
            &format!("1 Free particles 1\n\n2 The box 3\n\n{TEXT}"),
        ] {
            assert_eq!(without_contents(page), None);
        }
    }
}
