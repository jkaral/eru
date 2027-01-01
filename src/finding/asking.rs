//! "Explain recursion to me" is about recursion. A note rarely has the words of the question, and one
//! that says "explain" somewhere is about something else.

use std::borrow::Cow;

use super::equations;
use crate::db;

/// How a question can begin.
const BEFORE: [&str; 46] = [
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
    "formula for",
    "the formula for",
    "equation for",
    "the equation for",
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

/// What people call their notes.
const NOTES: [&str; 6] = [
    "note",
    "notes",
    "notebook",
    "notebooks",
    "class",
    "lectures",
];
const MINE: [&str; 3] = ["my", "our", "the"];

/// A search without the words around what it is about: "osmosis in biology" for "explain osmosis from
/// my biology notes".
pub fn topic(query: &str) -> Cow<'_, str> {
    match place(query) {
        Some((about, place)) => Cow::Owned(format!("{about} in {place}")),
        None => Cow::Borrowed(without_question(query)),
    }
}

/// What a search is about, and where it asks to look: "osmosis" and "biology" for "osmosis in
/// biology", "osmosis from my biology notes" and "biology notes on osmosis". The place can also be
/// something else: "change in entropy".
pub fn place(query: &str) -> Option<(String, String)> {
    const MOST: usize = 4;
    let words: Vec<&str> = without_question(query)
        .split_whitespace()
        .map(|w| w.trim_matches(['?', '.', '!', ',', '"']))
        .filter(|w| !w.is_empty())
        .collect();
    let is = |word: &str, list: &[&str]| list.iter().any(|w| w.eq_ignore_ascii_case(word));
    let bare = |mut words: &'_ [&str]| -> String {
        while let [first, rest @ ..] = words
            && is(first, &MINE)
        {
            words = rest;
        }
        words.join(" ")
    };
    let on = |two: &[&str]| is(two[0], &NOTES) && is(two[1], &["on", "about", "for"]);
    let (about, place) = if let Some(at) = words.windows(2).position(on) {
        (bare(&words[at + 2..]), bare(&words[..at]))
    } else {
        let at = words.iter().rposition(|w| is(w, &["in", "from"]))?;
        let place = &words[at + 1..];
        // "The working class" is one.
        let is_one = is(place.last()?, &["class"]) && is(place[0], &["the", "a"]);
        if is_one {
            return None;
        }
        let end = place.len() - usize::from(is(place[place.len() - 1], &NOTES));
        (bare(&words[..at]), bare(&place[..end]))
    };
    let says = |text: &str| db::words(text).any(|w| !db::is_common(w));
    let is_short = place.split(' ').count() <= MOST;
    (says(&about) && says(&place) && is_short).then_some((about, place))
}

fn without_question(query: &str) -> &str {
    let mut left = query.trim();
    loop {
        let before = left.len();
        if let Some(rest) = BEFORE.iter().find_map(|words| begins(left, words)) {
            left = rest;
        }
        if let Some(rest) = BEHIND.iter().find_map(|words| ends(left, words)) {
            left = rest;
        }
        // "Photosynthesis equation", but not "chemical formula".
        if let Some(rest) = ["formula", "equation"].iter().find_map(|w| ends(left, w))
            && equations::is_name(&format!(" {} ", rest.to_lowercase()))
        {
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
            ("what's the formula for density?", "density?"),
            ("Kinetic energy formula", "Kinetic energy"),
            ("chemical formula", "chemical formula"),
            ("quadratic formula", "quadratic formula"),
            ("equation of a circle", "equation of a circle"),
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
            ("bio notes about osmosis", "osmosis in bio"),
            ("osmosis in my biology notes?", "osmosis in biology"),
            ("heat from physics class", "heat in physics"),
            ("biology lecture notes", "biology lecture notes"),
            ("who is in the working class", "who is in the working class"),
            ("binary search", "binary search"),
            ("é", "é"),
            ("éé to me é", "éé to me é"),
            ("", ""),
        ] {
            assert_eq!(topic(query), about, "{query}");
        }
    }
}
