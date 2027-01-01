//! "Lec 5", "chapter three" and "HW4": the ways to say which lecture, chapter or week it is. The
//! name of the notebook often has another one.

/// Words for the same, in the languages most notes are in, without their accents.
const KINDS: [&[&str]; 25] = [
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
    &["act"],
    &["scene"],
    &["quiz", "quizzes"],
    &["lab", "labs"],
    &["class", "classes"],
    &["session", "sessions"],
    &["exam", "exams"],
];

/// The numbers up to twenty, their order, and how Rome wrote them.
pub const NUMBERS: [(&str, &str, &str); 20] = [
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

/// The months as people write them, in the languages of `KINDS`.
const MONTHS: [&[&str]; 12] = [
    &["january", "jan", "januar", "janvier", "enero"],
    &["february", "feb", "februar", "fevrier", "febrero"],
    &["march", "mar", "marz", "mars", "marzo"],
    &["april", "apr", "avril", "abril"],
    &["may", "mai", "mayo"],
    &["june", "jun", "juni", "juin", "junio"],
    &["july", "jul", "juli", "juillet", "julio"],
    &["august", "aug", "aout", "agosto"],
    &["september", "sept", "sep", "septembre", "septiembre"],
    &["october", "oct", "oktober", "okt", "octobre", "octubre"],
    &["november", "nov", "novembre", "noviembre"],
    &[
        "december",
        "dec",
        "dezember",
        "dez",
        "decembre",
        "diciembre",
    ],
];

/// Is this a word for a lecture or a chapter, or a month?
pub fn is_name(word: &str) -> bool {
    KINDS.iter().any(|all| all.contains(&word)) || MONTHS.iter().any(|all| all.contains(&word))
}

/// "Lecture 5": the kind by its place in `KINDS`, and the number. A day has its month behind those.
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
        let days = days(&words[at..]);
        if let Some((_, long)) = days.first() {
            at += long;
            places.extend(days.into_iter().map(|(day, _)| day));
            continue;
        }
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

/// The day that these words begin with, and how many words that takes: "October 5", "5th of October"
/// or 2026-10-05. In 05.10.2026 nobody knows which one is the month, so it is both.
fn days(words: &[&str]) -> Vec<(Place, usize)> {
    let number = |at: usize, least: u32, most: u32| -> Option<u32> {
        let digits = words.get(at).filter(|w| w.len() <= 4)?;
        let number = digits.parse().ok()?;
        (least..=most).contains(&number).then_some(number)
    };
    let month = |at: usize| {
        let word = words.get(at)?;
        MONTHS.iter().position(|all| all.contains(word))
    };
    let place = |month: u32, day: u32| Place {
        kind: KINDS.len() + month as usize - 1,
        number: day.to_string(),
    };
    let year = |at: usize| number(at, 1900, 2099).is_some();
    if let (Some(month), Some(day)) = (month(0), number(1, 1, 31)) {
        return vec![(place(month as u32 + 1, day), 2)];
    }
    if let Some(day) = number(0, 1, 31) {
        let between = |w: &&&str| matches!(**w, "st" | "nd" | "rd" | "th" | "of" | "de");
        let far = 1 + words[1..].iter().take(2).take_while(between).count();
        if let Some(month) = month(far) {
            return vec![(place(month as u32 + 1, day), far + 1)];
        }
        if let (Some(other), true) = (number(1, 1, 31), year(2)) {
            let both = [(day, other), (other, day)];
            let real = both.into_iter().filter(|(month, _)| *month <= 12);
            return real.map(|(month, day)| (place(month, day), 3)).collect();
        }
    }
    if let (true, Some(month), Some(day)) = (year(0), number(1, 1, 12), number(2, 1, 31)) {
        return vec![(place(month, day), 3)];
    }
    // "20261005".
    let whole = words[0];
    if whole.len() == 8 && whole.bytes().all(|b| b.is_ascii_digit()) {
        let parts = [&whole[..4], &whole[4..6], &whole[6..]];
        if parts[1] != "00" && parts[2] != "00" {
            return days(&parts).into_iter().map(|(day, _)| (day, 1)).collect();
        }
    }
    vec![]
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
    // "20261005" has its year in it.
    let is_in = |word: &str, name: &String| {
        name == word || name.len() == 8 && word.len() == 4 && name.starts_with(word)
    };
    asked.iter().all(|place| places.contains(place))
        && rest
            .iter()
            .all(|w| crate::db::is_common(w) || name.iter().any(|n| is_in(w, n)))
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
        let places = split(name).0;
        let numbered = places.iter().filter(|p| p.kind < KINDS.len());
        for place in numbered.filter(|p| asked.contains(p)) {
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
