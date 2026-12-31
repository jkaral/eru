//! "Explain recursion to me" is about recursion. A note rarely has the words of the question, and one
//! that says "explain" somewhere is about something else.

use crate::db;

/// How a question can begin.
const BEFORE: [&str; 42] = [
    "please",
    "can you",
    "could you",
    "would you",
    "i want to",
    "i need to",
    "help me",
    "explain",
    "define",
    "describe",
    "tell me about",
    "tell me",
    "teach me about",
    "teach me",
    "show me",
    "find me",
    "find",
    "look up",
    "search for",
    "give me",
    "remind me of",
    "remind me",
    "understand",
    "learn about",
    "summarize",
    "summarise",
    "summary of",
    "notes on",
    "notes about",
    "my notes on",
    "my notes about",
    "everything about",
    "what did i write about",
    "what did i write on",
    "what did we learn about",
    "what did we learn on",
    "what do my notes say about",
    "whats",
    "what s",
    "whos",
    "hows",
    "how many",
];
/// How it can end.
const BEHIND: [&str; 17] = [
    "to me",
    "for me",
    "please",
    "from last week",
    "last week",
    "from this week",
    "this week",
    "from yesterday",
    "yesterday",
    "from last class",
    "last class",
    "from last lecture",
    "last lecture",
    "from class",
    "in my notes",
    "from my notes",
    "in simple terms",
];

/// A search without the words around what it is about.
pub fn topic(query: &str) -> &str {
    let mut left = query.trim();
    loop {
        let before = left.len();
        if let Some(rest) = BEFORE.iter().find_map(|words| begins(left, words)) {
            left = rest;
        }
        if let Some(rest) = BEHIND.iter().find_map(|words| ends(left, words)) {
            left = rest;
        }
        if left.len() == before {
            break;
        }
    }
    // "Define" and "find me" are all there is.
    let says = db::words(left).any(|word| !db::is_common(word));
    if says { left } else { query }
}

/// What comes behind these words.
fn begins<'a>(text: &'a str, words: &str) -> Option<&'a str> {
    let mut rest = text;
    for word in words.split(' ') {
        let start = rest.trim_start_matches([' ', '\'', '’', ',', ':']);
        let end = start.get(..word.len())?;
        rest = &start[word.len()..];
        if !end.eq_ignore_ascii_case(word) || rest.starts_with(char::is_alphanumeric) {
            return None;
        }
    }
    // "Find's" and "define-macro" are names.
    let next = rest.trim_start_matches([' ', ',', ':']);
    (next.len() < rest.len()).then_some(next)
}

/// What comes before them.
fn ends<'a>(text: &'a str, words: &str) -> Option<&'a str> {
    let text = text.trim_end_matches(['?', '.', '!', ' ']);
    let at = text.len().checked_sub(words.len())?;
    let is_it = text.get(at..)?.eq_ignore_ascii_case(words);
    let before = text[..at].strip_suffix(' ')?;
    is_it.then_some(before.trim_end_matches([' ', ',']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_about_its_topic() {
        for (query, about) in [
            ("explain recursion to me", "recursion"),
            ("Can you explain osmosis, please?", "osmosis"),
            (
                "notes on supply and demand from last week",
                "supply and demand",
            ),
            ("What did we learn about enzymes last week?", "enzymes"),
            ("what's a mole?", "a mole?"),
            ("find the derivative of x^2", "the derivative of x^2"),
            ("define", "define"),
            ("find me", "find me"),
            ("explain it to me", "explain it to me"),
            ("union find", "union find"),
            ("findings", "findings"),
            ("define-macro", "define-macro"),
            ("lecture notes", "lecture notes"),
            ("binary search", "binary search"),
            ("é", "é"),
            ("éé to me é", "éé to me é"),
            ("", ""),
        ] {
            assert_eq!(topic(query), about, "{query}");
        }
    }
}
