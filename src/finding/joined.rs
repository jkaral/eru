//! "Data base" and "database", "e-mail" and "email", "hash map" and "HashMap": the word index has
//! one word on one side, and two on the other.

use super::db::is_common;

/// Two words that a page can write as one, or one that it can write as two.
#[derive(Debug, PartialEq)]
pub struct Joined {
    letters: String,
    is_two: bool,
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Joined> {
    let words = words(query);
    let mut out = vec![];
    for (i, &(from, to)) in words.iter().enumerate() {
        let word = &query[from..to];
        if word.len() >= 4 {
            // "Wavelengths" is "wave length" on a page too.
            let word = match word.strip_suffix('s') {
                Some(one) if one.len() > 6 && !one.ends_with(['s', 'u', 'i']) => one,
                _ => word,
            };
            out.push(Joined {
                letters: word.to_ascii_lowercase(),
                is_two: false,
            });
        }
        let Some(&(next, end)) = words.get(i + 1) else {
            continue;
        };
        let (other, gap) = (&query[next..end], &query[to..next]);
        let letters = format!("{word}{other}").to_ascii_lowercase();
        if fits(word, other, gap) {
            let is_two = true;
            out.push(Joined { letters, is_two });
        }
    }
    out
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Joined) -> Option<(usize, usize)> {
    let wanted = asked.letters.as_bytes();
    let bytes = text.as_bytes();
    let is_letter = |b: &u8| b.is_ascii_alphabetic() || !b.is_ascii();
    let is_start = |at: usize| {
        // "HashMap" also starts at its second capital, but "hash" in "rehash" doesn't.
        at == 0 || !(is_letter(&bytes[at - 1]) || bytes[at - 1].is_ascii_digit())
    };
    let starts = (0..bytes.len()).filter(|&at| bytes[at].eq_ignore_ascii_case(&wanted[0]));
    starts.filter(|&at| is_start(at)).find_map(|from| {
        let mut gap = None;
        let mut at = from;
        for (i, letter) in wanted.iter().enumerate() {
            if gap.is_none() && i > 0 && matches!(bytes.get(at), Some(b' ' | b'-')) {
                gap = Some((i, at));
                at += 1;
            }
            if !bytes.get(at)?.eq_ignore_ascii_case(letter) {
                return None;
            }
            at += 1;
        }
        let end = at + usize::from(bytes.get(at) == Some(&b's'));
        if bytes.get(end).is_some_and(is_letter) {
            return None;
        }
        // Written like in the search, the word index finds it.
        let is_other = match gap {
            None => asked.is_two,
            Some((_, place)) => {
                let (one, two) = (&text[from..place], &text[place + 1..at]);
                !asked.is_two && fits(one, two, &text[place..=place])
            }
        };
        is_other.then_some((from, end))
    })
}

/// Can these two be one word? "In to" and "a part" say something else than "into" and "apart".
fn fits(one: &str, other: &str, gap: &str) -> bool {
    let long = one.len() + other.len();
    match gap {
        "-" => long >= 4 && other.len() > 1,
        " " => long >= 6 && one.len().min(other.len()) > 2 && !is_common(one) && !is_common(other),
        _ => false,
    }
}

/// The words of English letters only.
fn words(text: &str) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut at = 0;
    for word in text.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let bare = word.trim_end_matches(|c: char| !c.is_alphanumeric());
        if !bare.is_empty() && bare.bytes().all(|b| b.is_ascii_alphabetic()) {
            out.push((at, at + bare.len()));
        }
        at += word.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_found_written_as_one_and_as_two() {
        for (query, text, yes) in [
            ("data base", "a database stores", true),
            ("database", "a data base stores", true),
            ("hash map", "a HashMap stores", true),
            ("hashmap", "two hash maps", true),
            ("wavelengths", "a long wave length", true),
            ("wavelengths", "two wave lengths", true),
            ("e-mail", "an email came", true),
            ("email", "an E-mail came", true),
            ("pre-war", "in prewar Germany", true),
            ("prewar", "in pre-war Germany", true),
            ("co-op", "the coop", true),
            ("database", "a database stores", false),
            ("apart", "a part of it", false),
            ("in to", "into it", false),
            ("therapist", "the rapist", false),
            ("data base", "databased", false),
            ("hash map", "a rehashmap", false),
            ("éclair", "é clair", false),
        ] {
            let found = asked(query).iter().any(|j| find(text, j).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in ["", "é", "a b", "the cat", "ab-"] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é two hash maps é";
        let (from, to) = find(text, &asked("hashmap")[0]).unwrap();
        assert_eq!(&text[from..to], "hash maps");
    }
}
