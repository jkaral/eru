//! What students write next to something they don't understand yet: "I don't get this", "ask the
//! teacher", "❓", "- [ ] go over chapter 3", "#revise".

/// Tags that say it.
const TAGS: [&str; 9] = [
    "#revise",
    "#revisit",
    "#relearn",
    "#confused",
    "#confusing",
    "#unclear",
    "#unsure",
    "#weak",
    "#dontunderstand",
];
/// What they say about themselves, anywhere in a line.
const SAID: [&str; 12] = [
    "i don't understand",
    "i do not understand",
    "i still don't understand",
    "i don't get this",
    "i don't get why",
    "i don't get how",
    "i still don't get",
    "i'm confused",
    "i'm not sure",
    "i'm lost",
    "don't understand this",
    "don't get this",
];
/// How such a line starts. A sentence in the middle of a text can say the same about others.
const STARTS: [&str; 23] = [
    "don't understand",
    "don't get why",
    "don't get how",
    "didn't understand",
    "didn't get this",
    "not sure about",
    "not sure why",
    "not sure how",
    "unsure about",
    "unsure why",
    "unsure how",
    "confused about",
    "ask teacher",
    "ask the teacher",
    "ask my teacher",
    "ask prof",
    "ask the prof",
    "ask my prof",
    "ask in class",
    "ask the ta",
    "come back to this",
    "need to review",
    "need to revise",
];
/// Books say "Review this chapter", so these need one of `WHEN` behind them, or nothing.
const AGAIN: [&str; 4] = ["review this", "revise this", "go over this", "look at this"];
const WHEN: [&str; 6] = ["again", "later", "before", "tonight", "tomorrow", "for"];

/// What they plan, after "TODO" or in a box that isn't ticked.
const PLANS: [&str; 7] = [
    "review",
    "revise",
    "relearn",
    "go over",
    "ask",
    "understand",
    "memorize",
];

/// Does this line of a note, in small letters, say that its writer isn't sure?
pub fn says(line: &str) -> bool {
    if line.contains(['❓', '❔']) || line.contains(" (?)") || line.contains(" (??)") {
        return true;
    }
    let is_tag = |word: &str| {
        let word = word.trim_end_matches(|c: char| !c.is_alphanumeric());
        TAGS.contains(&word)
    };
    if line.contains('#') && line.split_whitespace().any(is_tag) {
        return true;
    }
    // "He said: 'I don't understand'" is in a story. A line of code can have anything.
    if line.contains(['"', '“', '”', '`', ';']) {
        return false;
    }
    let line = line
        .replace(['’', '‘'], "'")
        .replace("dont ", "don't ")
        .replace("didnt ", "didn't ");
    let words = line.trim_start_matches(|c: char| !c.is_alphabetic());
    let begins = |text: &str, start: &str| {
        let rest = text.strip_prefix(start);
        rest.is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
    };
    // "[x] review this" is done.
    let front = &line[..line.len() - words.len()];
    if line.contains("[x]") {
        return false;
    }
    let plan = if front.contains("[ ]") {
        Some(words)
    } else {
        let rest = words.strip_prefix("todo").or(words.strip_prefix("to do"));
        rest.filter(|rest| rest.starts_with([':', ' ', '-']))
    };
    let plan = plan.map(|plan| plan.trim_start_matches(|c: char| !c.is_alphabetic()));
    let is_alone = |word: &str| {
        let rest = words.strip_prefix(word);
        rest.is_some_and(|rest| !rest.contains(char::is_alphanumeric))
    };
    SAID.iter().any(|said| {
        let mut places = line.match_indices(said);
        places.any(|(at, _)| {
            !line[..at].ends_with(char::is_alphanumeric) && begins(&line[at..], said)
        })
    }) || STARTS.iter().any(|start| begins(words, start))
        || AGAIN.iter().any(|start| {
            let rest = words.strip_prefix(start).map(str::trim_start);
            rest.is_some_and(|rest| {
                !rest.contains(char::is_alphanumeric) || WHEN.iter().any(|w| begins(rest, w))
            })
        })
        || plan.is_some_and(|plan| PLANS.iter().any(|p| begins(plan, p)))
        || words.starts_with("revise:")
        || words.starts_with("to revise:")
        || ["revise", "to revise", "to review", "unclear", "confusing"]
            .into_iter()
            .any(is_alone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubts_are_seen_in_a_students_own_words() {
        for line in [
            "❓ why is this exothermic",
            "entropy (?)",
            "i don't understand this step",
            "- i dont get why n-1",
            "so here i’m confused",
            "ask teacher about the sign",
            "ask prof: why n-1",
            "todo: go over this again",
            "- [ ] review eigenvalues",
            "- [ ] go over chapter 3",
            "need to review this",
            "revise: photosynthesis",
            "**to revise**",
            "review this again before the exam",
            "review this!",
            "come back to this",
            "(confused about signs)",
            "integrals #revise",
            "#confused.",
        ] {
            assert!(says(line), "{line}");
        }
        for line in [
            "",
            "é",
            "people don't understand risk",
            "students revise their essays",
            "review of literature",
            "he asked the teacher",
            "- [x] review eigenvalues",
            "- [ ] buy bread",
            "- [ ] redo the lab",
            "peer review this year",
            "f(?) = 3",
            "voters were confused about the ballot",
            "a todo app in react",
            "\"i don't understand this\", said nick",
            "unclear results came in",
            "#weakness",
            "review this chapter and answer the questions",
            "ask teachers what they think",
        ] {
            assert!(!says(line), "{line}");
        }
    }
}
