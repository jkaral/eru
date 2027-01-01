//! Titles that are too long for one line: "Changes in the" above "price of bread". In a PDF these are
//! two lines, and the first one alone is half a question.

/// A line of a title is no longer than this.
const MOST_WORDS: usize = 9;
const LONGEST: usize = 90;
/// A question is asked whole, or nobody can answer it.
pub const LONGEST_QUESTION: usize = 220;
/// No title ends with one of these.
const GOES_ON: [&str; 57] = [
    "and", "or", "of", "the", "a", "an", "to", "for", "in", "on", "with", "from", "by", "at", "as",
    "is", "are", "was", "have", "has", "that", "which", "between", "into", "than", "vs", "vs.",
    "versus", "&", "+", "und", "oder", "der", "die", "das", "des", "den", "dem", "von", "für",
    "mit", "im", "zum", "zur", "et", "ou", "du", "de", "le", "les", "pour", "y", "el", "los",
    "del", "para", "van",
];

/// The same page, with its title on one line.
pub fn title_in_one(page: &str) -> String {
    let says = |line: &str| line.chars().filter(|c| c.is_alphabetic()).count() >= 3;
    let lines: Vec<&str> = page.lines().collect();
    let Some(at) = lines.iter().position(|l| says(l)) else {
        return page.to_string();
    };
    if let Some((question, next)) = question(&lines[at..]) {
        let (above, below) = (lines[..at].join("\n"), lines[at + next..].join("\n"));
        let parts = [above, question, below];
        let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        return parts.join("\n");
    }
    let mut title = lines[at].trim_end().to_string();
    let mut next = at + 1;
    while goes_on(&title) {
        // A title can have a lot of space between its lines.
        let is_empty = lines.get(next).is_some_and(|l| l.trim().is_empty());
        let after = next + usize::from(is_empty);
        let Some(rest) = lines.get(after).map(|l| l.trim()).filter(|l| is_rest(l)) else {
            break;
        };
        if title.chars().count() + rest.chars().count() > LONGEST {
            break;
        }
        if !title.ends_with('-') {
            title.push(' ');
        }
        title += rest;
        next = after + 1;
    }
    if next == at + 1 {
        return page.to_string();
    }
    let mut out: Vec<&str> = lines[..at].to_vec();
    out.push(&title);
    out.extend(&lines[next..]);
    out.join("\n")
}

/// A question whose "?" is some lines below where it begins, on one line, and how many lines it had.
fn question(lines: &[&str]) -> Option<(String, usize)> {
    const ASKS: [&str; 24] = [
        "how", "what", "what's", "what’s", "why", "when", "where", "which", "who", "can", "could",
        "do", "does", "did", "is", "are", "should", "would", "will", "have", "has", "define", "if",
        "in",
    ];
    // "12. Do clones have"
    let first = lines.first()?.trim();
    let is_number = |w: &&str| w.chars().all(|c| !c.is_alphabetic());
    let mut words = first.split_whitespace().skip_while(is_number);
    let begins = words.next()?;
    let is_asked = begins.starts_with(char::is_uppercase)
        && ASKS.contains(&begins.to_lowercase().as_str())
        && words.count() >= 2;
    if !is_asked || first.contains('?') {
        return None;
    }
    let mut question = first.to_string();
    for (at, line) in lines.iter().enumerate().take(4).skip(1) {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['•', '-', '–', '*', '|']) {
            return None;
        }
        // Another sentence, and not the rest of this one.
        if line.contains(". ") || line.ends_with('.') {
            return None;
        }
        question.push(' ');
        question += line;
        if question.chars().count() > LONGEST_QUESTION {
            return None;
        }
        if line.ends_with('?') {
            return Some((question, at + 1));
        }
    }
    None
}

fn goes_on(title: &str) -> bool {
    let words: Vec<&str> = title.split_whitespace().collect();
    let Some(last) = words
        .last()
        .filter(|_| (2..=MOST_WORDS * 2).contains(&words.len()))
    else {
        return false;
    };
    let is_text = !title.contains(['=', '|', '{']) && !title.trim_start().starts_with(['•', '-']);
    let small = last.to_lowercase();
    // "Vitamin A" and "Part A" end with a capital letter. In a title of capitals, "CIRCUITS AND" does too.
    let is_name = last.chars().count() == 1 && *last != small || *last == "VS";
    is_text
        && !is_name
        && (GOES_ON.contains(&small.as_str())
            || ["’s", "'s", ",", "-", "–"]
                .iter()
                .any(|e| last.ends_with(e)))
}

fn is_rest(line: &str) -> bool {
    line.starts_with(char::is_alphanumeric)
        && line.contains(char::is_alphabetic)
        && !line.contains(['=', '|', '{'])
        && line.split_whitespace().count() <= MOST_WORDS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_on_two_lines_is_one() {
        for (page, one) in [
            (
                "The brain and\nspinal cord,\nfrom below\nFig 1",
                "The brain and spinal cord, from below\nFig 1",
            ),
            (
                "CIRCUITS AND\n\nELECTRONICS\nText",
                "CIRCUITS AND ELECTRONICS\nText",
            ),
            (
                "3\nChanges in the\nprice of bread\n\n• It rose",
                "3\nChanges in the price of bread\n\n• It rose",
            ),
            (
                "CIRCUITS AND\nELECTRONICS\nText",
                "CIRCUITS AND ELECTRONICS\nText",
            ),
            (
                "A look at the baker’s\nmonthly income",
                "A look at the baker’s monthly income",
            ),
            ("Goal-\n", "Goal-\n"),
            (
                "2. How can you tell a good baker\nfrom a bad one when both\nsell bread?\nTaste it",
                "2. How can you tell a good baker from a bad one when both sell bread?\nTaste it",
            ),
        ] {
            assert_eq!(title_in_one(page), one);
        }
        for page in [
            "Osmosis\nWater moves to the salt",
            "Vitamin A\nGood for the eyes",
            "VS VS\nX\nA circuit",
            "Where it goes to\n• the salt",
            "How water moves\nThrough a pore. Is it fast?\nYes",
            "How water moves\n\nIs it fast?",
            "for x in the\nlist = []",
        ] {
            assert_eq!(title_in_one(page), page);
        }
    }
}
