//! "q3" and "Question 3", "thm 2.1" and "Theorem 2.1", "fig 4" and "Figure 4": people type the
//! short name, and the page has the long one, or the other way around.

const KINDS: [&[&str]; 13] = [
    &["question", "questions", "q"],
    &["problem", "problems", "prob"],
    &["exercise", "exercises", "ex"],
    &["example", "examples", "ex"],
    &["theorem", "theorems", "thm"],
    &["definition", "definitions", "def", "defn"],
    &["lemma", "lemmas", "lem"],
    &["corollary", "corollaries", "cor"],
    &["proposition", "propositions", "prop"],
    &["figure", "figures", "fig", "figs"],
    &["equation", "equations", "eq", "eqn", "eqs"],
    &["table", "tables"],
    &["article", "articles", "art", "arts"],
];

/// "Question 3b": what it is, the number and the letter behind it.
#[derive(Debug, PartialEq)]
pub struct Label {
    name: String,
    number: String,
    letter: Option<char>,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Label> {
    let mut out = vec![];
    let mut at = 0;
    while let Some(digit) = query[at..].find(|c: char| c.is_ascii_digit()) {
        let from = at + digit;
        let number = number_at(&query[from..]);
        at = from + number.len();
        if let Some((_, name)) = name_before(&query[..from]) {
            let letter = letter_at(&query[at..]).map(|(_, letter)| letter);
            // "q3rd" is no question.
            if letter.is_some() || !query[at..].starts_with(char::is_alphanumeric) {
                out.push(Label {
                    name,
                    number: number.into(),
                    letter,
                });
            }
        }
    }
    out
}

/// Where it stands in a text. Question 3 is also where its parts a and b are.
pub fn find(text: &str, asked: &Label) -> Option<(usize, usize)> {
    let same = |name: &str| {
        let both = |all: &&[&str]| all.contains(&name) && all.contains(&asked.name.as_str());
        KINDS.iter().any(both)
    };
    text.match_indices(&asked.number).find_map(|(at, _)| {
        let end = at + asked.number.len();
        let goes_on = text[..at].ends_with(|c: char| c.is_ascii_digit())
            || number_at(&text[at..]).len() != asked.number.len();
        let (from, name) = name_before(&text[..at]).filter(|_| !goes_on)?;
        if !same(&name) {
            return None;
        }
        let letter = letter_at(&text[end..]);
        match (asked.letter, letter) {
            (Some(wanted), Some((long, letter))) if wanted == letter => Some((from, end + long)),
            (Some(_), _) => None,
            (None, None) if text[end..].starts_with(char::is_alphanumeric) => None,
            (None, _) => Some((from, end)),
        }
    })
}

/// "2.1" of "2.1. Then".
fn number_at(text: &str) -> &str {
    let mut end = 0;
    loop {
        let rest = &text[end..];
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        end += digits;
        let next = text[end..].strip_prefix('.');
        if digits == 0 || !next.is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit())) {
            return &text[..end];
        }
        end += 1;
    }
}

/// The "b" of "3b", "3 b)" and "3(b)", and how far it goes.
fn letter_at(text: &str) -> Option<(usize, char)> {
    let rest = text.strip_prefix(' ').unwrap_or(text);
    let (is_apart, inside) = (rest.len() < text.len(), rest.strip_prefix('('));
    let letters = inside.unwrap_or(rest);
    let letter = letters.chars().next().filter(char::is_ascii_alphabetic)?;
    let after = &letters[1..];
    // "Question 3 a word" has no part a.
    let ends = match is_apart || inside.is_some() {
        true => after.starts_with(')'),
        false => !after.starts_with(char::is_alphanumeric),
    };
    ends.then(|| (text.len() - after.len(), letter.to_ascii_lowercase()))
}

/// Is this word the name of something with a number?
pub fn is_name(word: &str) -> bool {
    KINDS.iter().any(|all| all.contains(&word))
}

/// The name that ends before a number, and where it begins.
fn name_before(text: &str) -> Option<(usize, String)> {
    let front = text.trim_end_matches([' ', '\u{a0}', '~', '(', '.', '#', '*']);
    if text.len() - front.len() > 4 {
        return None;
    }
    let rest = front.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let name = front[rest.len()..].to_ascii_lowercase();
    (is_name(&name) && !rest.ends_with(char::is_alphanumeric)).then_some((rest.len(), name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_name_finds_the_long_one() {
        for (query, text, yes) in [
            ("q3", "**Question 3** Name the parts", true),
            ("question 3", "Q3: name the parts", true),
            ("q3", "Question 3a) and 3b)", true),
            ("q3b", "Question 3 (b) Why?", true),
            ("question 3b", "Q3b. Why?", true),
            ("q3b", "Question 3 a) Why?", false),
            ("q3", "Question 13 and question 3.5", false),
            ("q3", "Question 30, FAQ 3, 3 questions", false),
            ("thm 2.1", "Theorem 2.1. Every", true),
            ("thm 2.1", "Theorem 2.1.4 and 12.1", false),
            ("theorem 2.1", "by Thm. 2.1 we", true),
            ("fig 4", "see Figure 4", true),
            ("eq 5", "from Equation (5)", true),
            ("eq (5)", "from Eqn. 5", true),
            ("ex 2", "Example 2 and Exercise 7", true),
            ("ex 7", "Example 2 and Exercise 7", true),
            ("example 7", "Example 2 and Exercise 7", false),
            ("figure 4", "Table 4", false),
            ("q3", "é Question 3", true),
        ] {
            let labels = asked(query);
            assert_eq!(labels.len(), 1, "{query}");
            assert_eq!(find(text, &labels[0]).is_some(), yes, "{query} in {text}");
        }
        for words in [
            "faq 3",
            "the 3 questions",
            "q3rd",
            "chapter 3",
            "Question",
            "",
        ] {
            assert!(asked(words).is_empty(), "{words}");
        }
        let text = "é Question 3 (b) Why?";
        let (from, to) = find(text, &asked("q3b")[0]).unwrap();
        assert_eq!(&text[from..to], "Question 3 (b");
    }
}
