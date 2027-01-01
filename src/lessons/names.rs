//! What someone means by the name of a course or a lesson: "bio110" for "BIO 110", "Calculus 2" for
//! "Calculus II".

use crate::drive::percent_decode;
use crate::finding::{pieces, plain};
use crate::spelling;

const ROMAN: [&str; 12] = [
    "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii",
];

/// The words of a name in small letters, without accents and signs, and with its numbers as digits.
fn words(name: &str) -> Vec<String> {
    let mut words = pieces(&plain(name));
    for word in words.iter_mut().skip(1) {
        if let Some(at) = ROMAN.iter().position(|r| r == word) {
            *word = (at + 1).to_string();
        }
    }
    words
}

/// Are these two ways to write one name?
pub fn is_same(a: &str, b: &str) -> bool {
    // C, C++ and C# are three courses.
    let signs = |name: &str| -> String { name.chars().filter(|c| "+#".contains(*c)).collect() };
    let (one, other) = (words(a), words(b));
    signs(a) == signs(b) && one == other && !one.is_empty()
}

/// Does this name have all the words of the other? The start of a word is enough: "calc 2".
pub fn fits(name: &str, wanted: &str) -> bool {
    const SHORTEST: usize = 3;
    let (name, wanted) = (words(name), words(wanted));
    let has = |wanted: &String| {
        let can_start = wanted.chars().count() >= SHORTEST && !is_number(wanted);
        let is_it = |word: &String| word == wanted || can_start && word.starts_with(&**wanted);
        name.iter().any(is_it)
    };
    !wanted.is_empty() && wanted.iter().all(has)
}

/// The same when the name itself is short: "Bio" for "biology", "Econ 101" for "economics 101".
pub fn fits_short(name: &str, wanted: &str) -> bool {
    const SHORTEST: usize = 3;
    let (name, wanted) = (words(name), words(wanted));
    let is_short = |word: &String, whole: &String| {
        let long = word.chars().count();
        let is_word = long >= SHORTEST && word.chars().all(char::is_alphabetic);
        // "The" isn't short for "theory", nor "art" for "arts".
        is_word
            && !crate::db::is_common(word)
            && whole.starts_with(&**word)
            && whole.len() > long + 1
    };
    let has = |wanted: &String| name.iter().any(|w| w == wanted || is_short(w, wanted));
    !wanted.is_empty() && wanted.iter().all(has)
}

/// Is this word short for one in the name of a course? "Chem" for "Organic Chemistry", "stats" for
/// "Statistics", and "biology" for "Bio 101".
pub fn is_short_for(word: &str, course: &str) -> bool {
    let word = plain(word);
    let bare = word.strip_suffix('s').filter(|w| w.len() > 3);
    let is_short = |short: &str, whole: &str| {
        let long = short.chars().count();
        long >= 3
            && short.chars().all(char::is_alphabetic)
            && !crate::db::is_common(short)
            && whole.starts_with(short)
            && whole.chars().count() > long + 1
    };
    words(course).iter().any(|name| {
        is_short(&word, name) || bare.is_some_and(|w| is_short(w, name)) || is_short(name, &word)
    })
}

/// The folders someone can mean with "physics", "chem" or "calc 2", with a "/" at their end. Of
/// folders inside each other, the outer one.
pub fn folders_meant<'a>(notebooks: impl Iterator<Item = &'a str>, wanted: &str) -> Vec<&'a str> {
    let mut out: Vec<&str> = vec![];
    for notebook in notebooks {
        let mut start = 0;
        for (at, _) in notebook.match_indices('/') {
            let name = &notebook[start..at];
            start = at + 1;
            if fits(name, wanted) || fits_short(name, wanted) || is_short_for(wanted, name) {
                let folder = &notebook[..start];
                if !out.contains(&folder) {
                    out.push(folder);
                }
                break;
            }
        }
    }
    out
}

/// Does this name have all the whole words of the other?
pub fn has_words(name: &str, wanted: &str) -> bool {
    let (name, wanted) = (words(name), words(wanted));
    !wanted.is_empty() && wanted.iter().all(|word| name.contains(word))
}

/// Is this the number of that course, such as "BIO 110" for "BIO 110 Cell Biology"?
pub fn is_code_of(course: &str, code: &str) -> bool {
    let (course, code) = (words(course), words(code));
    code.len() > 1 && code.last().is_some_and(|w| is_number(w)) && course.starts_with(&code)
}

/// The notebook that this file on the computer is, or this link. AI apps that can open files know
/// where the notes are, and ask for them that way.
pub fn in_path<'a>(all: impl Iterator<Item = &'a str>, path: &str) -> Option<&'a str> {
    let path = path.trim();
    let is_link = path.contains("://");
    let has_drive = path.as_bytes().get(1) == Some(&b':') && path.contains(['\\', '/']);
    if !is_link && !has_drive && !path.starts_with(['/', '~', '\\']) {
        return None;
    }
    let path = if is_link {
        percent_decode(&path.replace('+', "%2B"))
    } else {
        path.to_string()
    };
    let path = plain(&path.replace('\\', "/"));
    let bare = path.rsplit_once('.').map_or(&*path, |(bare, _)| bare);
    let ends = |notebook: &str| {
        [&*path, bare].iter().any(|path| {
            let before = path.strip_suffix(notebook);
            before.is_some_and(|b| b.ends_with(['/', '=']))
        })
    };
    all.filter(|n| ends(&plain(n))).max_by_key(|n| n.len())
}

/// What a name is without the words people put around it: "the osmosis notes" is "osmosis".
pub fn without_talk(name: &str) -> String {
    const TALK: [&str; 10] = [
        "my",
        "note",
        "notes",
        "notebook",
        "notebooks",
        "file",
        "document",
        "page",
        "pages",
        "called",
    ];
    let says = |word: &&str| {
        let word = plain(word);
        !TALK.contains(&word.as_str()) && !crate::db::is_common(&word)
    };
    name.split_whitespace()
        .filter(says)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Names that share the most words with this one, also when one is spelled wrong. They are only
/// shown, so that whoever asked can choose.
pub fn close<'a>(all: impl Iterator<Item = &'a str>, wanted: &str) -> Vec<&'a str> {
    const MOST: usize = 5;
    const SHORTEST: usize = 3;
    let wanted = words(&without_talk(wanted));
    let is_word = |word: &&String| word.chars().count() >= SHORTEST && !is_number(word);
    let mut found: Vec<(usize, &str)> = all
        .filter_map(|name| {
            let words = words(name);
            let has = |one: &&String| {
                let is_it = |word: &String| {
                    word.starts_with(&***one)
                        || word.chars().count() >= SHORTEST && one.starts_with(&**word)
                        || spelling::could_be_typo(one, word)
                };
                words.iter().any(is_it)
            };
            let shared = wanted.iter().filter(is_word).filter(has).count();
            (shared > 0).then_some((shared, name))
        })
        .collect();
    let best = found.iter().map(|f| f.0).max();
    found.retain(|f| Some(f.0) == best);
    found.truncate(MOST);
    found.into_iter().map(|f| f.1).collect()
}

fn is_number(word: &str) -> bool {
    word.chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_name_fits_the_whole_word() {
        for (name, wanted) in [
            ("Bio", "biology"),
            ("Econ 101", "Economics 101"),
            ("School/Hist", "history"),
            ("Phys Lab", "physics"),
        ] {
            assert!(fits_short(name, wanted), "{name}: {wanted}");
        }
        for (name, wanted) in [
            ("Bio", "biology 2"),
            ("Bio", "history"),
            ("The war", "theory"),
            ("CS", "csharp"),
            ("Bio", ""),
            ("", "biology"),
        ] {
            assert!(!fits_short(name, wanted), "{name}: {wanted}");
        }
    }

    #[test]
    fn knows_a_name_however_it_is_written() {
        for (a, b) in [
            ("bio110", "BIO 110"),
            ("Calculus 2", "Calculus II"),
            ("economie", "Économie"),
            ("Lecture 01: Cells", "lecture 1 - cells"),
        ] {
            assert!(is_same(a, b), "{a} = {b}");
        }
        for (a, b) in [
            ("C", "C++"),
            ("C++", "C#"),
            ("Calculus", "Calculus II"),
            ("Calculus I", "Calculus II"),
            ("Lecture 1", "Lecture 11"),
            ("!", "?"),
        ] {
            assert!(!is_same(a, b), "{a} = {b}");
        }
        assert!(fits("Calculus II", "calc 2"));
        assert!(fits("BIO 110 Cell Biology", "cell bio"));
        assert!(!fits("Microbiology", "biology"));
        assert!(!fits("BIO 110", "bio 11"));
        assert!(!fits("Biology", ""));
        assert!(is_code_of("BIO 110 Cell Biology", "bio110"));
        assert!(!is_code_of("BIO 1101 Lab", "BIO 110"));
        // A new course can start with the name of another one.
        assert!(!is_code_of("Calculus II", "Calculus"));
    }
}
