//! "14 July 1789", "July 14th, 1789" and "14/07/1789" are one day, and "Sept 1939" is September 1939.

const MONTHS: [(&str, &[&str]); 12] = [
    ("january", &["jan"]),
    ("february", &["feb"]),
    ("march", &["mar"]),
    ("april", &["apr"]),
    ("may", &[]),
    ("june", &["jun"]),
    ("july", &["jul"]),
    ("august", &["aug"]),
    ("september", &["sept", "sep"]),
    ("october", &["oct"]),
    ("november", &["nov"]),
    ("december", &["dec"]),
];

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Date {
    day: Option<u32>,
    month: u32,
    year: Option<u32>,
}

/// Those of a search. "5/6/2026" can be in May and in June.
pub fn asked(query: &str) -> Vec<Date> {
    let mut out: Vec<Date> = vec![];
    for (.., date) in all(query, false) {
        if !out.contains(&date) {
            out.push(date);
        }
    }
    out
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Date) -> Option<(usize, usize)> {
    let number = asked.year.or(asked.day)?.to_string();
    if !text.contains(&number) {
        return None;
    }
    let same = |found: &Date| {
        found.month == asked.month
            && (asked.day.is_none() || found.day == asked.day)
            && (asked.year.is_none() || found.year == asked.year)
    };
    let mut found = all(text, true).into_iter();
    found
        .find(|(.., d)| same(d))
        .map(|(from, to, _)| (from, to))
}

/// A word or a number, and where it is.
#[derive(Clone, Copy)]
struct Token<'a> {
    from: usize,
    to: usize,
    word: &'a str,
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut out = vec![];
    let mut start = None;
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match start {
            None if c.is_alphanumeric() => start = Some(at),
            Some(from) if !c.is_alphanumeric() => {
                let word = &text[from..at];
                out.push(Token { from, to: at, word });
                start = None;
            }
            _ => {}
        }
    }
    out
}

fn all(text: &str, is_page: bool) -> Vec<(usize, usize, Date)> {
    let tokens = tokens(text);
    // What stands between two neighbours, when it can be inside a date.
    let gap = |a: usize| -> Option<&str> {
        let gap = &text[tokens.get(a)?.to..tokens.get(a + 1)?.from];
        (gap.chars().count() <= 2 && !gap.contains('\n')).then_some(gap)
    };
    let is_near = |a: usize| gap(a).is_some_and(|g| g.chars().all(|c| " \u{a0},.-'’".contains(c)));
    let mut out = vec![];
    for (i, token) in tokens.iter().enumerate() {
        if let Some(month) = month_of(token.word, is_page) {
            let of = i > 1 && tokens[i - 1].word.eq_ignore_ascii_case("of") && is_near(i - 1);
            let before = i.checked_sub(if of { 2 } else { 1 });
            let before = before.filter(|b| is_near(*b));
            let day = before.and_then(|b| Some((b, day_of(tokens[b].word)?)));
            // "3.14 July" ends in no day.
            let day = day.filter(|(b, _)| !super::in_number(&text[..tokens[*b].from]));
            let year = |at: usize| is_near(at - 1).then(|| year_of(tokens[at].word)).flatten();
            let (first, last, day, year) = match (day, year(i + 1)) {
                (Some((b, day)), Some(year)) => (b, i + 1, Some(day), Some(year)),
                (None, Some(year)) => (i, i + 1, None, Some(year)),
                (before, None) => {
                    let after = is_near(i).then(|| day_of(tokens[i + 1].word)).flatten();
                    let whole = after.and_then(|day| Some((day, year(i + 2)?)));
                    match (before, after, whole) {
                        (_, _, Some((day, year))) => (i, i + 2, Some(day), Some(year)),
                        (Some((b, day)), ..) => (b, i, Some(day), None),
                        (None, Some(day), _) => (i, i + 1, Some(day), None),
                        _ => continue,
                    }
                }
            };
            let month = month as u32;
            let date = Date { day, month, year };
            out.push((tokens[first].from, tokens[last].to, date));
        }
        // "14/07/1789", "14.7.1789" and "1789-07-14"
        let Some([a, b, c]) = tokens.get(i..i + 3) else {
            continue;
        };
        let sign = gap(i).filter(|g| ["/", ".", "-"].contains(g));
        let goes_on =
            text[..a.from].ends_with(['/', '-', '.']) || text[c.to..].starts_with(['/', '-']);
        if sign.is_none() || sign != gap(i + 1) || goes_on {
            continue;
        }
        let number = |t: &Token| -> Option<u32> {
            let is_number = t.word.len() <= 2 && t.word.bytes().all(|b| b.is_ascii_digit());
            is_number.then(|| t.word.parse().ok()).flatten()
        };
        let mut add = |day: Option<u32>, month: Option<u32>, year: Option<u32>| {
            if let (Some(day @ 1..=31), Some(month @ 1..=12), Some(year)) = (day, month, year) {
                let (day, year) = (Some(day), Some(year));
                out.push((a.from, c.to, Date { day, month, year }));
            }
        };
        add(number(c), number(b), year_of(a.word));
        add(number(a), number(b), year_of(c.word));
        add(number(b), number(a), year_of(c.word));
    }
    out
}

/// 1 for January. On a page, "you may 5" is no month.
fn month_of(word: &str, is_page: bool) -> Option<usize> {
    if is_page && word.starts_with(char::is_lowercase) && ["may", "march", "mar"].contains(&word) {
        return None;
    }
    let is_it = |name: &&str| word.eq_ignore_ascii_case(name);
    let mut months = MONTHS.iter();
    let at = months.position(|(long, short)| is_it(long) || short.iter().any(&is_it))?;
    Some(at + 1)
}

/// 14 of "14" and "14th".
fn day_of(word: &str) -> Option<u32> {
    let end = word.trim_start_matches(|c: char| c.is_ascii_digit());
    let ends = ["", "st", "nd", "rd", "th"];
    let day = word[..word.len() - end.len()].parse().ok()?;
    let is_day = word.len() - end.len() <= 2 && ends.iter().any(|e| end.eq_ignore_ascii_case(e));
    (is_day && (1..=31).contains(&day)).then_some(day)
}

fn year_of(word: &str) -> Option<u32> {
    let year = word.parse().ok()?;
    (word.len() == 4 && (1000..2200).contains(&year)).then_some(year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_found_however_it_is_written() {
        for (query, text, yes) in [
            ("14 July 1789", "on 14/07/1789 it fell", true),
            ("14 July 1789", "on July 14th, 1789", true),
            ("14 July 1789", "1789-07-14", true),
            ("14/07/1789", "the 14th of July 1789", true),
            ("14.7.1789", "Jul 14 1789", true),
            ("1789-07-14", "14. July 1789", true),
            ("7/4/1776", "July 4, 1776", true),
            ("4/7/1776", "July 4, 1776", true),
            ("jan 5", "January 5: the lecture", true),
            ("5 january", "Jan 5, 2027", true),
            ("sept 1939", "in September 1939", true),
            ("september 1939", "on Sep 1, 1939", true),
            ("may 5", "May 5: exam", true),
            ("may 5", "you may 5 times", false),
            ("jan 5 2027", "Jan 5, 2026", false),
            ("jan 5", "Jan 15", false),
            ("14 July 1789", "July 1789", false),
            ("14 July 1789", "14 July\n1789", false),
            ("14/07/1789", "14/08/1789", false),
        ] {
            let found = asked(query).iter().any(|d| find(text, d).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in [
            "",
            "may",
            "14/07",
            "13/13/2020",
            "1.2.3",
            "3.14 july",
            "july",
            "é",
            "1/2/3/2020",
        ] {
            assert!(asked(words).is_empty(), "{words}: {:?}", asked(words));
        }
        let text = "é on July 14th, 1789 é";
        let (from, to) = find(text, &asked("14 july 1789")[0]).unwrap();
        assert_eq!(&text[from..to], "July 14th, 1789");
    }
}
