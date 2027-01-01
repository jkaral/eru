//! Statements with "True" or "False" behind them: "2. The mean is robust to outliers. F" and
//! "Correlation implies causation. (False: both can have one cause)".

use std::collections::HashMap;

use super::super::shown_line;
use super::super::written::point;
use super::{Found, is_heading};

const LONGEST: usize = 300;

/// Every such line, and where it is. One alone can be a sentence that ends that way.
pub fn all(lines: &[(&str, bool)]) -> HashMap<usize, Found> {
    let found = lines.iter().enumerate().filter(|(_, (_, code))| !code);
    let found = found.filter_map(|(at, (line, _))| {
        let (says, verdict) = verdict(line)?;
        Some((at, (format!("True or false? {says}"), verdict, 1)))
    });
    let mut out: HashMap<usize, Found> = found.collect();
    if out.len() < 2 {
        out.clear();
    }
    out
}

fn verdict(line: &str) -> Option<(String, String)> {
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
        let (right, why) = right_or_wrong(bare)?;
        (sign && shown_line(says).split_whitespace().count() >= 3).then(|| {
            let says = says.trim_end_matches([':', ' ']);
            (says.to_string(), format!("{right}{why}"))
        })
    });
    places.next_back()
}

/// "F)" is false, and "False, because it can be zero" says why.
fn right_or_wrong(text: &str) -> Option<(&'static str, String)> {
    let text = text.trim_start_matches('*');
    let long = text
        .find(|c: char| !c.is_alphabetic())
        .unwrap_or(text.len());
    let (word, after) = text.split_at(long);
    let after = after
        .trim_start_matches('*')
        .trim_end_matches(['*', ']', ')', ' ']);
    let right = match word {
        "T" | "True" | "TRUE" | "true" => "True",
        "F" | "False" | "FALSE" | "false" => "False",
        _ => return None,
    };
    let ends = after.is_empty() || after == ".";
    let explains = word.len() > 1 && after.starts_with([',', ':', '.', ';', '(', '-', '–', '—'])
        || word.len() > 1
            && [" -", " –", " —", " (", " because"]
                .iter()
                .any(|s| after.starts_with(s));
    match (ends, explains) {
        (true, _) => Some((right, String::new())),
        (_, true) => Some((right, after.to_string())),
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
    fn other_sentences_stay() {
        for note in [
            "",
            "é",
            "1. The mean is robust. F",
            "The statement is true.\nThe other one is false.\n",
            "Patient is 54 y/o. F\n",
            "- a = True\n- b = False\n",
            "He lives in St. F street\nHe lives in St. T street\n",
            "```\nIt is so. T\nIt is not. F\n```",
            "- [ ] this is done. T\n- [ ] that is done. F\n",
        ] {
            assert!(found(note).is_empty(), "{note}: {:?}", found(note));
        }
    }
}
