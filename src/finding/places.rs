//! "Lec 5", "chapter three" and "HW4": the ways to say which lecture, chapter or week it is. The
//! name of the notebook often has another one.

/// Words for the same, in the languages most notes are in, without their accents.
const KINDS: [&[&str]; 23] = [
    &[
        "chapter",
        "chapters",
        "ch",
        "chap",
        "chp",
        "chapitre",
        "kapitel",
        "kap",
        "capitulo",
        "cap",
        "capitolo",
        "hoofdstuk",
    ],
    &[
        "lecture",
        "lectures",
        "lec",
        "lect",
        "l",
        "vorlesung",
        "vl",
        "cours",
        "lezione",
    ],
    &[
        "week",
        "weeks",
        "wk",
        "w",
        "woche",
        "semaine",
        "semana",
        "settimana",
    ],
    &[
        "homework",
        "homeworks",
        "hw",
        "hausaufgabe",
        "devoir",
        "tarea",
    ],
    &["pset", "psets", "ps"],
    &["assignment", "assignments", "assn", "asgn"],
    &["section", "sections", "sec", "sect"],
    &["tutorial", "tutorials", "tut"],
    &[
        "exercise",
        "exercises",
        "ex",
        "ubung",
        "uebung",
        "exercice",
        "ejercicio",
    ],
    &["lesson", "lessons", "les", "lektion", "lecon", "leccion"],
    &["module", "modules", "mod", "modul", "modulo"],
    &["unit", "units", "unite", "unidad"],
    &["topic", "topics", "thema", "tema"],
    &["part", "parts", "pt", "teil", "partie", "parte"],
    &["seminar", "seminars", "sem"],
    &["practical", "practicals", "prac"],
    &["sheet", "sheets", "blatt"],
    &["volume", "vol", "band"],
    &["quiz", "quizzes"],
    &["lab", "labs"],
    &["class", "classes"],
    &["session", "sessions"],
    &["exam", "exams"],
];

const NUMBERS: [(&str, &str, &str); 20] = [
    ("one", "first", "i"),
    ("two", "second", "ii"),
    ("three", "third", "iii"),
    ("four", "fourth", "iv"),
    ("five", "fifth", "v"),
    ("six", "sixth", "vi"),
    ("seven", "seventh", "vii"),
    ("eight", "eighth", "viii"),
    ("nine", "ninth", "ix"),
    ("ten", "tenth", "x"),
    ("eleven", "eleventh", "xi"),
    ("twelve", "twelfth", "xii"),
    ("thirteen", "thirteenth", "xiii"),
    ("fourteen", "fourteenth", "xiv"),
    ("fifteen", "fifteenth", "xv"),
    ("sixteen", "sixteenth", "xvi"),
    ("seventeen", "seventeenth", "xvii"),
    ("eighteen", "eighteenth", "xviii"),
    ("nineteen", "nineteenth", "xix"),
    ("twenty", "twentieth", "xx"),
];

/// "Lecture 5": the kind by its place in `KINDS`, and the number.
#[derive(Debug, PartialEq)]
struct Place {
    kind: usize,
    number: String,
}

/// The places in the `pieces` of a text, and the words around them.
fn split(pieces: &[String]) -> (Vec<Place>, Vec<&str>) {
    let mut words: Vec<&str> = vec![];
    for word in pieces {
        // "Problem set 3" has two words for it.
        if (word == "set" || word == "sets") && words.last() == Some(&"problem") {
            words.pop();
            words.push("pset");
        } else {
            words.push(word);
        }
    }
    let kind = |w: Option<&&str>| {
        KINDS
            .iter()
            .position(|all| w.is_some_and(|w| all.contains(w)))
    };
    let (mut places, mut rest) = (vec![], vec![]);
    let mut at = 0;
    while at < words.len() {
        let (one, two) = (words[at], words.get(at + 1));
        let is_after = matches!(two, Some(&("st" | "nd" | "rd" | "th")));
        let behind = |by: usize, number: Option<String>| {
            let (kind, number) = (kind(words.get(at + by))?, number?);
            Some((Place { kind, number }, by + 1))
        };
        let found = kind(Some(&one))
            .zip(two.and_then(|w| number(w)))
            .map(|(kind, number)| (Place { kind, number }, 2))
            // "The third lecture" and "5th lecture".
            .or_else(|| behind(1, ordinal(one)))
            .or_else(|| behind(2, number(one).filter(|_| is_after)));
        match found {
            Some((place, long)) => {
                places.push(place);
                at += long;
            }
            None => {
                rest.push(one);
                at += 1;
            }
        }
    }
    (places, rest)
}

fn number(word: &str) -> Option<String> {
    if word.bytes().all(|b| b.is_ascii_digit()) {
        return Some(word.to_string());
    }
    let at = NUMBERS
        .iter()
        .position(|(said, _, roman)| *said == word || *roman == word)?;
    Some((at + 1).to_string())
}

fn ordinal(word: &str) -> Option<String> {
    let at = NUMBERS.iter().position(|(_, nth, _)| *nth == word)?;
    Some((at + 1).to_string())
}

/// Does a search ask for a lecture or chapter by its number, and is it this notebook? Both are the
/// `pieces` of a `plain` text. The other words of the search have to be in the name too.
pub fn is_named(name: &[String], wanted: &[String]) -> bool {
    let (asked, rest) = split(wanted);
    if asked.is_empty() {
        return false;
    }
    let (places, _) = split(name);
    asked.iter().all(|place| places.contains(place))
        && rest
            .iter()
            .all(|w| *w == "the" || name.iter().any(|n| n == w))
}

pub fn has_one(wanted: &[String]) -> bool {
    !split(wanted).0.is_empty()
}

/// What the notebooks with these names call the places in a search: "lecture" and "3" for "lec
/// three".
pub fn other_words(names: &[Vec<String>], wanted: &[String]) -> Vec<String> {
    let asked = split(wanted).0;
    let mut out: Vec<String> = vec![];
    for name in names {
        for place in split(name).0.iter().filter(|p| asked.contains(p)) {
            let same = name
                .iter()
                .filter(|w| KINDS[place.kind].contains(&w.as_str()));
            for word in same.chain([&place.number]) {
                if !wanted.contains(word) && !out.contains(word) {
                    out.push(word.clone());
                }
            }
        }
    }
    out
}
