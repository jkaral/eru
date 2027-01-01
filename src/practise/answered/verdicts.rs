//! Statements with "True" or "False" behind them: "2. The mean is robust to outliers. F" and
//! "Correlation implies causation. (False: both can have one cause)".

use std::collections::HashMap;

use super::super::shown_line;
use super::super::written::point;
use super::{Found, is_heading};

const LONGEST: usize = 300;
/// What is right and what is wrong, and how a student is asked which.
const WORDS: [(&str, &str, &str); 9] = [
    ("True", "False", "True or false?"),
    ("Richtig", "Falsch", "Richtig oder falsch?"),
    ("Wahr", "Falsch", "Wahr oder falsch?"),
    ("Vrai", "Faux", "Vrai ou faux ?"),
    ("Verdadero", "Falso", "¿Verdadero o falso?"),
    ("Verdadeiro", "Falso", "Verdadeiro ou falso?"),
    ("Vero", "Falso", "Vero o falso?"),
    ("Waar", "Niet waar", "Waar of niet waar?"),
    ("Juist", "Onjuist", "Juist of onjuist?"),
];
/// "Waar" alone can be "where", and "juist" is "just".
const BOTH: [&str; 2] = ["Waar", "Juist"];

/// Every such line, and where it is. One alone can be a sentence that ends that way.
pub fn all(lines: &[(&str, bool)]) -> HashMap<usize, Found> {
    let found = lines.iter().enumerate().filter(|(_, (_, code))| !code);
    let found = found.filter_map(|(at, (line, _))| Some((at, verdict(line)?)));
    let found: Vec<(usize, Verdict)> = found.collect();
    // "Falso" alone can be Spanish or Italian, and "F" anything: the other word of the note says which.
    let has = |right: &str| {
        found.iter().any(|(_, v)| {
            v.word == right.to_lowercase()
                || v.word.len() == 1 && right.starts_with(&v.word.to_uppercase())
        })
    };
    let is_sure = |w: &&(&str, &str, &str)| !BOTH.contains(&w.0) || has(w.1);
    let whole = |w: &&(&str, &str, &str)| found.iter().any(|(_, v)| v.word == w.0.to_lowercase());
    let words = || WORDS.iter().filter(is_sure);
    // "V" can be "vrai" and "vero": where one of them is written out, that is the one.
    let words = words()
        .find(whole)
        .or_else(|| words().find(|w| has(w.0)))
        .or_else(|| words().find(|w| has(w.1)));
    let cards = found.iter().filter_map(|(at, v)| {
        let (right, wrong, asks) = words?;
        let is = |name: &str| {
            let name = name.to_lowercase();
            v.word == name || v.word.len() == 1 && name.starts_with(&v.word)
        };
        let says = [right, wrong].into_iter().find(|name| is(name))?;
        Some((
            *at,
            (format!("{asks} {}", v.says), format!("{says}{}", v.why), 1),
        ))
    });
    let mut out: HashMap<usize, Found> = cards.collect();
    // "Meyer, A. R" and "Lang, B. V" are names.
    let is_letter = |letter: &str| found.iter().any(|(_, v)| v.word == letter);
    let has_word = found.iter().any(|(_, v)| v.word.len() > 1);
    if (is_letter("v") || is_letter("r")) && !is_letter("f") && !has_word {
        out.clear();
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

struct Verdict {
    says: String,
    /// "false" and "f", in small letters.
    word: String,
    why: String,
}

fn verdict(line: &str) -> Option<Verdict> {
    let line = line.trim();
    if is_heading(line) || line.starts_with(['|', '>']) || line.chars().count() > LONGEST {
        return None;
    }
    let text = point(line).unwrap_or(line);
    let digits = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let text = digits.strip_prefix(['.', ')']).filter(|_| digits != text);
    let text = text.unwrap_or_else(|| point(line).unwrap_or(line)).trim();
    if text.starts_with('[') {
        return None;
    }
    // Behind the end of the sentence, or a sign that stands between the two.
    let mut places = text.match_indices([' ', '\t']).filter_map(|(at, _)| {
        let (says, after) = (text[..at].trim_end(), text[at..].trim_start());
        let (sign, bare) = match after.strip_prefix(['(', '[', '→', '–', '—', '-', '=']) {
            Some(bare) => (true, bare.trim_start_matches(['>', ' '])),
            None => (says.ends_with(['.', '!', '"', '”', ':', '?']), after),
        };
        let (word, why) = right_or_wrong(bare)?;
        (sign && shown_line(says).split_whitespace().count() >= 3).then(|| {
            let says = says.trim_end_matches([':', ' ']);
            Verdict {
                says: says.to_string(),
                word,
                why,
            }
        })
    });
    places.next_back()
}

/// "F)" is false, and "False, because it can be zero" says why.
fn right_or_wrong(text: &str) -> Option<(String, String)> {
    let text = text.trim_start_matches('*');
    let is_end = |rest: &str| !rest.starts_with(char::is_alphanumeric);
    let two = ["niet waar", "Niet waar"]
        .into_iter()
        .find(|w| text.starts_with(w));
    let two = two.map(str::len).filter(|long| is_end(&text[*long..]));
    let long = two.or_else(|| text.find(|c: char| !c.is_alphabetic()));
    let long = long.unwrap_or(text.len());
    let (word, after) = text.split_at(long);
    let after = after
        .trim_start_matches('*')
        .trim_end_matches(['*', ']', ')', ' ']);
    let lower = word.to_lowercase();
    let is_word = WORDS
        .iter()
        .any(|w| [w.0, w.1].iter().any(|name| name.to_lowercase() == lower));
    let is_letter = ["T", "F", "V", "R"].contains(&word);
    if !is_word && !is_letter {
        return None;
    }
    let ends = after.is_empty() || after == ".";
    let explains = word.len() > 1 && after.starts_with([',', ':', '.', ';', '(', '-', '–', '—'])
        || word.len() > 1
            && [" -", " –", " —", " (", " because"]
                .iter()
                .any(|s| after.starts_with(s));
    match (ends, explains) {
        (true, _) => Some((lower, String::new())),
        (_, true) => Some((lower, after.to_string())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::parts::marked_up;
    use super::*;

    fn found(note: &str) -> Vec<(String, String)> {
        let lines: Vec<(&str, bool)> = marked_up(note).collect();
        let mut all: Vec<_> = all(&lines).into_iter().collect();
        all.sort_by_key(|(at, _)| *at);
        let pairs = all.into_iter().map(|(_, (front, back, _))| (front, back));
        pairs.collect()
    }

    #[test]
    fn a_statement_with_its_verdict_is_a_question() {
        let note = "1. The mean is robust. F\n2. The median is robust. (True)\n\
                    - A p-value is a chance → true\n\
                    - DNA has uracil. **False**, RNA does";
        let found = found(note);
        let found: Vec<_> = found.iter().map(|(a, b)| (&**a, &**b)).collect();
        let wanted = [
            ("True or false? The mean is robust.", "False"),
            ("True or false? The median is robust.", "True"),
            ("True or false? A p-value is a chance", "True"),
            ("True or false? DNA has uracil.", "False, RNA does"),
        ];
        assert_eq!(found, wanted);
    }

    #[test]
    fn they_are_asked_in_their_own_language() {
        for (note, asks, right, wrong) in [
            (
                "1. Die Erde ist rund. (richtig)\n2. Die Sonne ist kalt. (falsch)\n",
                "Richtig oder falsch?",
                "Richtig",
                "Falsch",
            ),
            (
                "1. La Terre est ronde. V\n2. Le Soleil est froid. F\n",
                "Vrai ou faux ?",
                "Vrai",
                "Faux",
            ),
            (
                "- La Tierra es redonda → verdadero\n- El Sol es frío → falso\n",
                "¿Verdadero o falso?",
                "Verdadero",
                "Falso",
            ),
            (
                "- La Terra è rotonda → vero\n- Il Sole è freddo → falso\n",
                "Vero o falso?",
                "Vero",
                "Falso",
            ),
            (
                "1. De aarde is rond. (waar)\n2. De zon is koud. (niet waar)\n",
                "Waar of niet waar?",
                "Waar",
                "Niet waar",
            ),
            (
                "1. De aarde is rond. Juist\n2. De zon is koud. Onjuist\n",
                "Juist of onjuist?",
                "Juist",
                "Onjuist",
            ),
            (
                "1. La Terra è rotonda. (V)\n2. Il Sole è freddo. (falso)\n3. La Luna è piccola. (vero)\n",
                "Vero o falso?",
                "Vero",
                "Falso",
            ),
        ] {
            let found = found(note);
            assert!(found.len() > 1, "{note}");
            assert!(found.iter().all(|f| f.0.starts_with(asks)), "{found:?}");
            assert_eq!((&*found[0].1, &*found[1].1), (right, wrong), "{note}");
        }
        assert!(found("- Hij woont in de kamer. Waar\n- Zij ook in die kamer. Waar\n").is_empty());
    }

    #[test]
    fn other_sentences_stay() {
        for note in [
            "",
            "é",
            "1. The mean is robust. F",
            "The statement is true.\nThe other one is false.\n",
            "Patient is 54 y/o. F\n",
            "Lisa Maria Meyer, A. R\nAnna Lena Lang, B. V\n",
            "- a = True\n- b = False\n",
            "He lives in St. F street\nHe lives in St. T street\n",
            "```\nIt is so. T\nIt is not. F\n```",
            "- [ ] this is done. T\n- [ ] that is done. F\n",
        ] {
            assert!(found(note).is_empty(), "{note}: {:?}", found(note));
        }
    }
}
