//! Titles that are too long for one line: "Changes in the" above "price of bread". In a PDF these are
//! two lines, and the first one alone is half a question.

/// A line of a title is no longer than this.
const MOST_WORDS: usize = 9;
const LONGEST: usize = 90;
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
        ] {
            assert_eq!(title_in_one(page), one);
        }
        for page in [
            "Osmosis\nWater moves to the salt",
            "Vitamin A\nGood for the eyes",
            "VS VS\nX\nA circuit",
            "Where it goes to\n• the salt",
            "for x in the\nlist = []",
        ] {
            assert_eq!(title_in_one(page), page);
        }
    }
}
