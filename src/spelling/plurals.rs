//! One of something and more of it, in the languages the search knows no endings of: "cel" and
//! "cellen", "flor" and "flores", "cellula" and "cellule". In an English note "list" is not
//! "listen", so each language counts only when the notes have words that no other one has.

/// Words that say the notes have this language, and its rules.
type Language = (&'static [&'static str], fn(&str) -> Vec<String>);

pub const LANGUAGES: [Language; 5] = [
    (&["het", "een", "niet", "zijn"], dutch),
    (&["und", "nicht", "werden", "auch"], german),
    (&["della", "sono", "nella", "questo"], italian),
    (&["não", "uma", "também", "una", "también", "los"], iberian),
    (&["avec", "sont", "cette", "dans"], french),
];

/// The other forms of a word without accents. Most of them are no words, so only what is in the
/// notes counts.
fn swapped(word: &str, ends: &[(&str, &str)]) -> Vec<String> {
    let pairs = ends
        .iter()
        .flat_map(|(one, more)| [(one, more), (more, one)]);
    let others = pairs.filter_map(|(from, to)| {
        let start = word.strip_suffix(from)?;
        (word.chars().count() >= 3 && !start.is_empty()).then(|| format!("{start}{to}"))
    });
    others.collect()
}

fn german(word: &str) -> Vec<String> {
    let ends = [
        ("", "n"),
        ("", "en"),
        ("", "e"),
        ("", "er"),
        ("in", "innen"),
    ];
    swapped(word, &ends)
}

fn italian(word: &str) -> Vec<String> {
    let ends = [
        ("a", "e"),
        ("o", "i"),
        ("e", "i"),
        ("co", "chi"),
        ("go", "ghi"),
        ("ca", "che"),
        ("ga", "ghe"),
    ];
    swapped(word, &ends)
}

/// Portuguese and Spanish.
fn iberian(word: &str) -> Vec<String> {
    let ends = [
        ("", "es"),
        ("m", "ns"),
        ("il", "eis"),
        ("il", "is"),
        ("el", "eis"),
        ("ol", "ois"),
        ("ul", "uis"),
        ("ao", "aes"),
    ];
    swapped(word, &ends)
}

fn french(word: &str) -> Vec<String> {
    swapped(word, &[("", "x"), ("ail", "aux")])
}

fn dutch(word: &str) -> Vec<String> {
    let mut out = more_in_dutch(word);
    let Some(start) = word.strip_suffix("en") else {
        return out;
    };
    let mut ones = vec![start.to_string()];
    ones.extend(start.strip_suffix("er").map(String::from));
    ones.extend(start.strip_suffix("hed").map(|w| format!("{w}heid")));
    let mut letters: Vec<char> = start.chars().collect();
    if let Some(last) = letters.pop() {
        let last = match last {
            'v' => 'f',
            'z' => 's',
            other => other,
        };
        let short: String = letters.iter().collect();
        ones.push(format!("{short}{last}"));
        // "Cellen": the letter was only doubled.
        if letters.last() == Some(&last) {
            ones.push(short);
        } else if let Some(vowel) = letters.last() {
            ones.push(format!("{short}{vowel}{last}"));
        }
    }
    ones.retain(|one| one.len() >= 2 && more_in_dutch(one).iter().any(|w| w == word));
    out.append(&mut ones);
    out
}

/// More of something in Dutch: "cellen", "bomen", "huizen", "brieven", "kinderen", "eenheden".
fn more_in_dutch(word: &str) -> Vec<String> {
    let mut out = vec![format!("{word}en"), format!("{word}eren")];
    out.extend(word.strip_suffix("heid").map(|w| format!("{w}heden")));
    let mut letters: Vec<char> = word.chars().collect();
    let Some(last) = letters.pop().filter(|c| !"aeiou".contains(*c)) else {
        return out;
    };
    let start: String = letters.iter().collect();
    let soft = match last {
        'f' => 'v',
        's' => 'z',
        other => other,
    };
    out.push(format!("{start}{soft}en"));
    if let [.., before, vowel] = letters[..]
        && "aeiou".contains(vowel)
    {
        if before == vowel {
            out.push(format!(
                "{}{soft}en",
                &start[..start.len() - vowel.len_utf8()]
            ));
        } else {
            out.push(format!("{word}{last}en"));
        }
    } else if letters.len() == 1 {
        out.push(format!("{word}{last}en"));
    }
    out
}
