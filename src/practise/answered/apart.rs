//! Questions whose answer isn't on the next line of a list: a question in bold with a paragraph below
//! it, the left column of a table, one with choices and "Answer: b", and a list of questions with the
//! answers in a list of their own at the end.

use std::collections::HashMap;

use super::super::parts::marked_up;
use super::super::written::{Written, add, tidy};
use super::super::{ASKS, shown_line};
use super::{Found, answer, asks, exam, has_choices, is_answer_name, is_heading};

/// A longer text below a question in bold is about more than the question.
const LONGEST: usize = 800;
/// The name of a column has no more words.
const LONGEST_HEAD: usize = 4;
/// A line longer than this is a paragraph that ends with a question.
const LONGEST_LINE: usize = 160;

/// A shorter line doesn't go on below.
const SHORT_LINE: usize = 45;

/// "**Is it stable?**" with the answer below it, up to the next line in bold or heading.
pub fn bold(lines: &[(&str, bool)]) -> Option<Found> {
    let front = bold_line(lines[0].0)?;
    if !is_question(front) {
        return None;
    }
    let ends = |line: &str| is_heading(line) || bold_line(line).is_some() || is_rule(line);
    let below = lines[1..].iter().take_while(|(l, code)| *code || !ends(l));
    let mut long = below.count();
    while long > 0 && lines[long].0.trim().is_empty() {
        long -= 1;
    }
    let back: Vec<&str> = lines[1..=long].iter().map(|l| l.0).collect();
    let back = tidy(&back);
    let is_answer = !back.is_empty() && back.chars().count() <= LONGEST && !has_choices(&back);
    is_answer.then(|| (front.to_string(), back, long + 1))
}

/// Every question that is a line of its own at the start of a paragraph, with the answer on the lines
/// right below it, and where it begins. A single one can be a question a text asks its reader.
pub fn below(all: &[(&str, bool)]) -> HashMap<usize, Found> {
    // Word has no empty lines between its paragraphs: there, a title or a whole sentence is enough.
    let is_end = |line: &str| {
        let line = line.trim();
        line.chars().count() <= SHORT_LINE || line.ends_with(['.', '!', '?', ':', '…', '。'])
    };
    let is_free = |line: &str| line.trim().is_empty() || is_heading(line);
    let mut out = HashMap::new();
    let mut at = 0;
    let mut starts = true;
    while at < all.len() {
        let (line, code) = all[at];
        // "And so what" and "now?" are one sentence.
        let before = at.checked_sub(1).map_or("", |at| all[at].0);
        let is_new = || is_end(before) && !line.starts_with(char::is_lowercase);
        if let Some(found) = answered_below(&all[at..]).filter(|_| starts || is_new()) {
            let long = found.2;
            out.insert(at, found);
            at += long;
            continue;
        }
        starts = !code && is_free(line);
        at += 1;
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

fn answered_below(lines: &[(&str, bool)]) -> Option<Found> {
    let front = lone_question(lines[0])?;
    let ends = |l: (&str, bool)| {
        !l.1 && (l.0.trim().is_empty() || is_heading(l.0)) || lone_question(l).is_some()
    };
    let long = lines[1..].iter().take_while(|l| !ends(**l)).count();
    let back: Vec<&str> = lines[1..=long].iter().map(|l| l.0).collect();
    let back = tidy(&back);
    // Questions in a list below it are smaller ones, and "Q:" has rules of its own.
    let asks = back.lines().any(|l| shown_line(l).ends_with(ASKS));
    let is_answer = !back.is_empty()
        && !asks
        && back.chars().count() <= LONGEST
        && !has_choices(&back)
        && answer(&back).is_none();
    is_answer.then(|| (front.to_string(), back, long + 1))
}

/// "What is a gene?" or "2. What is a gene?" on a line that is no point, box or heading.
fn lone_question((line, code): (&str, bool)) -> Option<&str> {
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let front = match digits.len() < line.len() {
        true => digits.strip_prefix(['.', ')'])?.strip_prefix(' ')?,
        false => line,
    };
    let is_text = front.starts_with(|c: char| c.is_alphanumeric() || "*_\"“¿".contains(c));
    let is_long = front.chars().count() > LONGEST_LINE;
    // "2. Name the parts of a neuron." is one on a review sheet.
    let is_order = || {
        let words = front.trim_end();
        digits.len() < line.len() && words.ends_with('.') && !words.contains(". ") && asks(words)
    };
    let is_asked = is_question(front) || is_order();
    (!code && is_text && !is_long && is_asked).then_some(front.trim())
}

/// What is in "**…**" when that's the whole line.
fn bold_line(line: &str) -> Option<&str> {
    let line = line.trim();
    let mark = ["**", "__"].into_iter().find(|m| line.starts_with(m))?;
    let inside = line.strip_prefix(mark)?.strip_suffix(mark)?;
    (!inside.contains(mark)).then_some(inside.trim())
}

/// "Why??" is something the student doesn't know yet.
fn is_question(text: &str) -> bool {
    let plain = shown_line(text);
    plain.ends_with(ASKS) && !plain.ends_with("??")
}

fn is_rule(line: &str) -> bool {
    let line = line.trim();
    line.len() >= 3 && line.chars().all(|c| "-*_ ".contains(c))
}

/// What people write above a column of questions, as in Cornell notes. A word next to its meaning is
/// something else.
const CUES: [&str; 18] = [
    "cue",
    "cues",
    "question",
    "questions",
    "cues/questions",
    "questions/cues",
    "q",
    "frage",
    "fragen",
    "pregunta",
    "preguntas",
    "vraag",
    "سؤال",
    "السؤال",
    "الأسئلة",
    "پرسش",
    "שאלה",
    "שאלות",
];

/// What stands above the other column that matters, when there are more than two.
const ANSWERS: [&str; 17] = [
    "answer",
    "answers",
    "your answer",
    "my answer",
    "model answer",
    "correct answer",
    "response",
    "a",
    "antwort",
    "respuesta",
    "réponse",
    "antwoord",
    "الجواب",
    "الإجابة",
    "پاسخ",
    "תשובה",
    "תשובות",
];

/// Which two columns of a table have the questions and the answers: the first two, behind the number of each
/// row, or those that are called that way.
fn sides(head: &[String], rows: &[Vec<String>]) -> Option<(usize, usize)> {
    let name = |cell: &String| shown_line(cell).to_lowercase();
    let is_number = |cell: &String| {
        let cell = cell.trim_end_matches(['.', ')']);
        !cell.is_empty() && cell.chars().all(|c| c.is_ascii_digit())
    };
    let named = |names: &[&str]| head.iter().position(|c| names.contains(&name(c).as_str()));
    match head.len() {
        2 => Some((0, 1)),
        3 if !rows.is_empty() && rows.iter().all(|row| is_number(&row[0])) => Some((1, 2)),
        3..=6 => Some((named(&CUES)?, named(&ANSWERS)?)),
        _ => None,
    }
}

/// A table with a question at the start of every row, or one that says that they are cues. How many
/// lines it has.
pub fn table(lines: &[(&str, bool)]) -> Option<(Vec<(String, String)>, usize)> {
    let head = cells(lines[0].0)?;
    let rule = lines.get(1).filter(|l| !l.1 && l.0.contains("--"))?.0;
    if !rule.trim().chars().all(|c| "|-: ".contains(c)) {
        return None;
    }
    let rows = lines[2..]
        .iter()
        .take_while(|(l, code)| !code && l.contains('|'));
    let rows = rows.map(|(l, _)| cells(l).filter(|row| row.len() == head.len()));
    let rows = rows.collect::<Option<Vec<Vec<String>>>>()?;
    let (front, back) = sides(&head, &rows)?;
    let only = |row: &[String]| [row[front].clone(), row[back].clone()];
    let head = only(&head);
    let mut out = vec![];
    let long = rows.len() + 2;
    let has_cues = CUES.contains(&shown_line(&head[0]).to_lowercase().as_str());
    // Without names for the columns, the first question stands where they would.
    let is_row = || !has_cues && head[1].split_whitespace().count() > LONGEST_HEAD;
    if (is_question(&head[0]) || is_row()) && !head[0].is_empty() && !head[1].is_empty() {
        out.push((head[0].clone(), head[1].replace("<br>", "\n")));
    }
    for row in rows {
        let row = only(&row);
        let name = shown_line(&row[0]).to_lowercase();
        // The last row of Cornell notes, and a cue that was never written.
        if has_cues && (name.is_empty() || name == "summary" || row[1].is_empty()) {
            continue;
        }
        if !has_cues && !is_question(&row[0]) || row[1].is_empty() {
            return None;
        }
        out.push((row[0].clone(), row[1].replace("<br>", "\n")));
    }
    (long > 2 && !out.is_empty()).then_some((out, long))
}

/// The cells of a row. The line in "[[Cell|the cell]]", "\|" and `a | b` is not between two.
fn cells(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);
    let mut out = vec![String::new()];
    let (mut in_link, mut in_code, mut before) = (false, false, ' ');
    for c in line.chars() {
        match c {
            '`' => in_code = !in_code,
            '[' if before == '[' => in_link = true,
            ']' if before == ']' => in_link = false,
            _ => {}
        }
        if c == '|' && !in_link && !in_code && before != '\\' {
            out.push(String::new());
        } else if let Some(cell) = out.last_mut() {
            cell.push(c);
        }
        before = c;
    }
    let out: Vec<String> = out.iter().map(|cell| cell.trim().to_string()).collect();
    (out.len() > 1).then_some(out)
}

/// A question with choices below it, and "Answer: b" behind them or a sign at the right one.
pub fn chosen(lines: &[(&str, bool)]) -> Option<Found> {
    let first = lines[0].0.trim();
    let first = bold_line(first).unwrap_or(first);
    let front = numbered(first).map_or(first, |(_, text)| text);
    if front.is_empty() || choice(front).is_some() || is_heading(front) || answer(front).is_some() {
        return None;
    }
    let mut choices: Vec<(char, &str)> = vec![];
    let mut signed: Vec<char> = vec![];
    // Behind the last choice.
    let mut last = 1;
    let mut at = 1;
    let right = loop {
        let (line, code) = lines.get(at).copied().unwrap_or_default();
        let is_end = at >= lines.len();
        at += 1;
        if line.trim().is_empty() && !is_end {
            continue;
        }
        let found = choice(line).filter(|(c, _)| !code && is_next(*c, choices.len()));
        if let Some((letter, text)) = found {
            let bare = without_sign(line, text);
            signed.extend(bare.map(|_| letter));
            choices.push((letter, bare.unwrap_or(text)));
            last = at;
        } else if let Some(right) = answer(line).filter(|_| !code) {
            break right.to_string();
        } else {
            // Two signs can mean that there are two right ones, or something else.
            let [only] = signed[..] else { return None };
            at = last;
            break only.to_string();
        }
    };
    if choices.len() < 2 {
        return None;
    }
    let all: Vec<String> = choices.iter().map(|(c, t)| format!("{c}) {t}")).collect();
    let back = named(&right, &choices)?;
    let front = bold_line(front).unwrap_or(front);
    Some((format!("{front}\n{}", all.join("\n")), back, at))
}

/// The words of a choice without the sign that says it is the right one: "variance *", "median ✓" or
/// the whole line in bold.
fn without_sign<'a>(line: &str, text: &'a str) -> Option<&'a str> {
    let line = line.trim().trim_start_matches(['-', '+', ' ']);
    let is_bold = line.starts_with("**") && line.ends_with("**") && line.matches("**").count() == 2;
    if is_bold {
        return text.strip_suffix("**");
    }
    let signs = [
        " *",
        " ✓",
        " ✔",
        " ✔️",
        " ✅",
        " ☑",
        " (correct)",
        " (right)",
    ];
    let bare = signs.iter().find_map(|sign| text.strip_suffix(sign))?;
    Some(bare.trim_end())
}

fn is_next(letter: char, before: usize) -> bool {
    letter as usize == 'a' as usize + before
}

/// "b) a dog", "**B.** a dog" or "- (b) a dog", with its letter small.
pub fn choice(line: &str) -> Option<(char, &str)> {
    let line = line.trim_start_matches(|c: char| c.is_whitespace() || "-*+(".contains(c));
    let mut signs = line.chars();
    let letter = signs.next().filter(char::is_ascii_alphabetic)?;
    let text = signs.as_str().strip_prefix([')', '.'])?;
    let text = text.trim_start_matches('*');
    let is_apart = text.starts_with([' ', '\t']) && !text.trim().is_empty();
    is_apart.then(|| (letter.to_ascii_lowercase(), text.trim()))
}

/// The choice that "b", "(b)" or "B, because …" stands for.
fn named(right: &str, choices: &[(char, &str)]) -> Option<String> {
    let text = right.trim_matches(|c: char| c.is_whitespace() || "*_".contains(c));
    let start = text.trim_start_matches('(');
    let letter = start.chars().next()?.to_ascii_lowercase();
    let after = &start[start.chars().next()?.len_utf8()..];
    if after.starts_with(char::is_alphanumeric) {
        // The answer in words.
        return Some(text.to_string());
    }
    let (_, says) = choices.iter().find(|(c, _)| *c == letter)?;
    let after = after.trim_start_matches(|c: char| c.is_whitespace() || ").,:*".contains(c));
    let more = !after.is_empty() && !says.eq_ignore_ascii_case(after);
    let more = if more {
        format!("\n{after}")
    } else {
        String::new()
    };
    Some(format!("{letter}) {says}{more}"))
}

/// "12. What is ATP?" and "12) …".
fn numbered(line: &str) -> Option<(u32, &str)> {
    let line = line.trim_start_matches("**");
    let text = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let number = line[..line.len() - text.len()].parse().ok()?;
    let text = text.strip_prefix(['.', ')'])?;
    text.starts_with([' ', '\t', '*'])
        .then(|| (number, text.trim()))
}

struct Numbered {
    number: u32,
    from: usize,
    to: usize,
}

/// The numbered points between two lines, each with what is below it. None if a number is there twice.
fn points(lines: &[(&str, bool)], from: usize, to: usize) -> Option<Vec<Numbered>> {
    let mut out: Vec<Numbered> = vec![];
    for (at, (line, code)) in lines.iter().enumerate().take(to).skip(from) {
        let is_point = !code && !line.starts_with([' ', '\t']);
        if is_point && let Some((number, _)) = numbered(line) {
            if out.iter().any(|p| p.number == number) {
                return None;
            }
            out.push(Numbered {
                number,
                from: at,
                to: at + 1,
            });
        } else if let Some(last) = out.last_mut()
            && !line.trim().is_empty()
            && (*code || last.to == at || line.starts_with([' ', '\t']) || choice(line).is_some())
        {
            last.to = at + 1;
        }
    }
    Some(out)
}

fn text_of(lines: &[(&str, bool)], p: &Numbered) -> String {
    let first = numbered(lines[p.from].0).map_or("", |(_, text)| text);
    let more: Vec<&str> = lines[p.from + 1..p.to].iter().map(|l| l.0).collect();
    format!("{first}\n{}", tidy(&more)).trim().to_string()
}

fn choices_of<'a>(lines: &[(&'a str, bool)], q: &Numbered) -> Vec<(char, &'a str)> {
    let below = lines[q.from + 1..q.to].iter();
    below.filter_map(|l| choice(l.0)).collect()
}

/// Takes out numbered questions that have an answer with the same number under "Answers".
pub fn at_the_end(body: &str, out: &mut Vec<Written>) -> String {
    let lines: Vec<(&str, bool)> = marked_up(body).collect();
    let (found, gone) = with_key(&lines, |_| true);
    out.extend(found.into_iter().map(|(_, card)| card));
    let left = lines.iter().zip(gone).filter(|(_, gone)| !gone);
    left.map(|((line, _), _)| *line).collect()
}

/// The same for the pages of a typed PDF, where the key can stand on the last one: the questions of each
/// page, and what is left of it. Nothing marks a heading there, so "Solutions" above a list can be what a
/// chapter is about: most of what is asked has to be a question.
pub fn on_pages(pages: &[&str]) -> Vec<(Vec<Written>, String)> {
    let mut lines: Vec<(&str, bool)> = vec![];
    let mut of_page = vec![];
    for (i, page) in pages.iter().enumerate() {
        // Without the empty line, the top of the next page would go on with the last question.
        let all = page.split_inclusive('\n').chain(["\n"]);
        lines.extend(all.map(|l| (l, false)));
        of_page.resize(lines.len(), i);
    }
    let (found, gone) = with_key(&lines, |questions| {
        let is_asked = |q: &&String| has_choices_below(q) || q.lines().any(super::asks);
        questions.iter().filter(is_asked).count() * 2 > questions.len()
    });
    let mut out: Vec<(Vec<Written>, String)> = vec![];
    out.resize_with(pages.len(), Default::default);
    if found.is_empty() {
        let same = pages.iter().map(|page| (vec![], page.to_string()));
        return same.collect();
    }
    for (at, card) in found {
        out[of_page[at]].0.push(card);
    }
    for (i, (line, _)) in lines.iter().enumerate().filter(|(i, _)| !gone[*i]) {
        out[of_page[i]].1 += line;
    }
    out
}

fn has_choices_below(question: &str) -> bool {
    question.lines().filter(|l| choice(l).is_some()).count() > 1
}

/// The letters in "Answers: 1B 2A 3C" and "**Key:** 1. B, 2. A"
fn key_beside(line: &str) -> Option<Vec<(u32, char)>> {
    let (name, key) = line.split_once(':')?;
    let name = name.trim_matches(['#', '*', '_', ' ']);
    let is_name = is_answer_name(name) || name.eq_ignore_ascii_case("key");
    let key = key.trim_matches(['*', '_', ' ', '\t', '\n', '\r']);
    exam::key(&[(key, false)]).filter(|_| is_name)
}

/// The questions with their answers and the line each begins on, and which lines are gone with them.
fn with_key(
    lines: &[(&str, bool)],
    are_asked: impl Fn(&[String]) -> bool,
) -> (Vec<(usize, Written)>, Vec<bool>) {
    let mut out: Vec<(usize, Written)> = vec![];
    let mut add = |from: usize, front: &str, back: &str| {
        let mut card = vec![];
        let is_new = add(&mut card, front, back, false);
        out.extend(card.into_iter().map(|card| (from, card)));
        is_new
    };
    let mut gone = vec![false; lines.len()];
    let mut start = 0;
    for at in 0..lines.len() {
        let (line, code) = lines[at];
        let name = bold_line(line).unwrap_or(line.trim().trim_start_matches('#'));
        // "Answers: 1B 2A 3C" says it all on one line.
        let beside = key_beside(line).filter(|_| !code);
        if code || beside.is_none() && !is_answer_name(name.trim().trim_end_matches(':')) {
            continue;
        }
        let rest = lines[at + 1..].iter();
        let below = rest.take_while(|(l, code)| *code || !is_heading(l)).count();
        let end = at + 1 + if beside.is_some() { 0 } else { below };
        // The last list above it: an earlier part can have a list from 1 too.
        // An exam in sections goes on counting, and then the key belongs to all of them.
        let key = beside.or_else(|| exam::key(&lines[at + 1..end]));
        let numbers: Vec<u32> = match (&key, points(lines, at + 1, end)) {
            (Some(key), _) => key.iter().map(|k| k.0).collect(),
            (_, Some(answers)) => answers.iter().map(|a| a.number).collect(),
            _ => vec![],
        };
        let mut from = at;
        let questions = loop {
            from = from.saturating_sub(1).max(start);
            while from > start && (lines[from - 1].1 || !is_heading(lines[from - 1].0)) {
                from -= 1;
            }
            let Some(questions) = points(lines, from, at) else {
                break None;
            };
            let is_there = |n: &u32| questions.iter().any(|q| q.number == *n);
            if numbers.iter().all(is_there) {
                break Some(questions);
            }
            if from == start {
                break None;
            }
        };
        start = end;
        let Some(questions) = questions.filter(|_| numbers.len() >= 2) else {
            continue;
        };
        let asked = questions.iter().filter(|q| numbers.contains(&q.number));
        let asked: Vec<String> = asked.map(|q| text_of(lines, q)).collect();
        if !are_asked(&asked) {
            continue;
        }
        if let Some(key) = key {
            let mut is_done = true;
            for (number, letter) in key {
                let q = questions.iter().find(|q| q.number == number);
                let Some(q) = q else { continue };
                let choices = choices_of(lines, q);
                let back = match (choices.len(), letter) {
                    (0 | 1, 't') => Some("True".to_string()),
                    (0 | 1, 'f') => Some("False".to_string()),
                    (0 | 1, _) => None,
                    _ => named(&letter.to_string(), &choices),
                };
                if back.is_some_and(|back| add(q.from, &text_of(lines, q), &back)) {
                    gone[q.from..q.to].fill(true);
                } else {
                    is_done = false;
                }
            }
            if is_done {
                gone[at..end].fill(true);
            }
            continue;
        }
        let Some(answers) = points(lines, at + 1, end) else {
            continue;
        };
        for a in &answers {
            let Some(q) = questions.iter().find(|q| q.number == a.number) else {
                continue;
            };
            let choices = choices_of(lines, q);
            let back = text_of(lines, a);
            let back = match choices.len() {
                0 | 1 => back,
                _ => named(&back, &choices).unwrap_or(back),
            };
            if add(q.from, &text_of(lines, q), &back) {
                gone[q.from..q.to].fill(true);
                gone[a.from..a.to].fill(true);
            }
        }
    }
    (out, gone)
}

#[cfg(test)]
mod tests {
    use super::super::take;

    fn pairs(note: &str) -> (Vec<(String, String)>, String) {
        let mut out = vec![];
        let rest = take(note, &mut out);
        (out.into_iter().map(|c| (c.front, c.back)).collect(), rest)
    }

    fn both(note: &str, left: &str) {
        let (found, rest) = pairs(note);
        let found: Vec<_> = found
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let wanted = [
            ("What is ATP?", "Energy."),
            ("Where is DNA?", "In the nucleus."),
        ];
        assert_eq!(found, wanted, "{note}");
        assert_eq!(rest.trim(), left, "{note}");
    }

    #[test]
    fn a_key_can_stand_on_one_line_with_its_name() {
        for name in [
            "Answers:",
            "**Key:**",
            "Antwoorden:",
            "Risposte:",
            "Lösungen:",
        ] {
            let note = format!(
                "1. What makes ATP?\nA. Nucleus\nB. Mitochondrion\n2. Where is DNA?\nA. Nucleus\nB. Membrane\n\n{name} 1B 2A\n"
            );
            let (found, left) = pairs(&note);
            let answers: Vec<&str> = found.iter().map(|(_, b)| &**b).collect();
            assert_eq!(answers, ["b) Mitochondrion", "a) Nucleus"], "{note}");
            assert_eq!(left.trim(), "", "{note}");
        }
        for line in [
            "Answers: see page 3",
            "Answers: 1B",
            "Groups: 1B 2A",
            "1B 2A",
        ] {
            assert!(super::key_beside(line).is_none(), "{line}");
        }
    }

    #[test]
    fn a_table_can_have_more_columns_than_two() {
        let wanted = [
            ("What is ATP?", "Energy."),
            ("Where is DNA?", "In the nucleus."),
        ];
        for note in [
            "| # | Question | Your answer |\n| --- | --- | --- |\n| 1 | What is ATP? | Energy. |\n| 2. | Where is DNA? | In the nucleus. |\n| 3 | Why? | |\n",
            "| Question | Page | Answer |\n| --- | --- | --- |\n| What is ATP? | 12 | Energy. |\n| Where is DNA? | 14 | In the nucleus. |\n",
        ] {
            let (found, left) = pairs(note);
            let found: Vec<_> = found.iter().map(|(a, b)| (&**a, &**b)).collect();
            assert_eq!(found, wanted, "{note}");
            assert_eq!(left.trim(), "");
        }
        for note in [
            "| # | Cell | Job |\n| --- | --- | --- |\n| 1 | Red | carries oxygen |\n| 2 | White | fights infection |\n",
            "| What is it? | Passive | Active |\n| --- | --- | --- |\n| Is it fast? | no | yes |\n",
        ] {
            assert!(pairs(note).0.is_empty(), "{note}");
        }
        // The first row of a table without names stands where they would.
        let note = "| Demand | How much people want to buy. |\n| --- | --- |\n| What shifts it? | Income and taste. |\n";
        assert_eq!(pairs(note).0.len(), 2);
    }

    #[test]
    fn a_key_can_be_in_another_language() {
        for name in ["Lösungen", "Corrigé", "Soluciones:", "**Antworten**"] {
            let name = if name.starts_with('*') {
                name.to_string()
            } else {
                format!("## {name}")
            };
            let note = format!(
                "# Quiz\n1. What is ATP? (3 P.)\n2. Where is DNA? (2 P.)\n\n{name}\n1. Energy.\n2. In the nucleus.\n"
            );
            let mut out = vec![];
            crate::practise::answered::take(&note, &mut out);
            assert_eq!(out.len(), 2, "{note}");
        }
    }

    #[test]
    fn a_review_sheet_can_say_what_to_do() {
        let note = "# Review\n1. Name the parts of a neuron.\nDendrites, soma, axon.\n2. Where is serotonin made?\nIn the gut.\n3. Define GABA.\nIt calms neurons down.\n";
        let mut out = vec![];
        crate::practise::answered::take(note, &mut out);
        assert_eq!(out.len(), 3);
        for note in [
            "1. Name the parts of a neuron.\n2. Define GABA.\n3. List two acids.\n",
            "1. Peel the onion.\nUse a knife.\n2. Stain it.\nWith iodine.\n",
            "Name the file after you.\nIt is due soon.\n\nList all sources.\nAt the end.\n",
        ] {
            let mut out = vec![];
            crate::practise::answered::take(note, &mut out);
            assert!(out.is_empty(), "{note}");
        }
    }

    #[test]
    fn an_exam_in_sections_has_one_key() {
        let exam = "## Section A\n1. Which one makes ATP? (1 mark)\nA. Nucleus\nB. Mitochondrion\n\n\
                    2. Plants breathe.\n\n## Section B\n3. Explain osmosis. (4 marks)\n____________________\n\n";
        let choices = "Which one makes ATP?\nA. Nucleus\nB. Mitochondrion";
        let key = "## Answer key\n1. B\n2. They do.\n3. Water moves.\n";
        let (found, _) = pairs(&format!("{exam}{key}"));
        let found: Vec<_> = found.iter().map(|(a, b)| (&**a, &**b)).collect();
        let wanted = [
            (choices, "b) Mitochondrion"),
            ("Plants breathe.", "They do."),
            ("Explain osmosis.", "Water moves."),
        ];
        assert_eq!(found, wanted);
        let (found, rest) = pairs(&format!("{exam}**Answers**\n1. B  2. T\n"));
        let found: Vec<_> = found.iter().map(|(a, b)| (&**a, &**b)).collect();
        assert_eq!(
            found,
            [(choices, "b) Mitochondrion"), ("Plants breathe.", "True")]
        );
        assert!(
            rest.contains("Explain osmosis.") && !rest.contains("Answers"),
            "{rest}"
        );
        // The stars of a question in bold don't stay behind.
        let note = "**1. Which one makes ATP?**\nA. Nucleus\n**B. Mitochondrion**\n";
        assert_eq!(
            pairs(note).0,
            [(
                choices.replace("A.", "a)").replace("B.", "b)"),
                "b) Mitochondrion".into()
            )]
        );
    }

    #[test]
    fn a_key_can_stand_on_another_page() {
        let first =
            "Quiz\n1. Which one makes ATP?\na) Nucleus\nb) Mitochondrion\n2. Explain osmosis.\n";
        let found = super::on_pages(&[first, "Answers\n1. b\n2. Water moves.\n"]);
        let cards: Vec<_> = found[0].0.iter().map(|c| (&*c.front, &*c.back)).collect();
        let wanted = [
            (
                "Which one makes ATP?\na) Nucleus\nb) Mitochondrion",
                "b) Mitochondrion",
            ),
            ("Explain osmosis.", "Water moves."),
        ];
        assert_eq!(cards, wanted);
        assert_eq!((found[0].1.trim(), found[1].1.trim()), ("Quiz", "Answers"));
        // A chapter about solutions.
        let pages = [
            "1. Solids\n2. Liquids\n",
            "Solutions\n1. Salt in water\n2. Air\n",
        ];
        for ((cards, left), page) in super::on_pages(&pages).iter().zip(pages) {
            assert!(cards.is_empty() && left == page);
        }
    }

    #[test]
    fn cues_are_asked_also_without_a_question_mark() {
        let note = "| Cues | Notes |\n| --- | --- |\n| Where it happens | In the chloroplasts |\n\
            | | Green |\n| Why? | Sugar |\n| Summary | Light becomes sugar |\n";
        let wanted = [
            ("Where it happens", "In the chloroplasts"),
            ("Why?", "Sugar"),
        ];
        let wanted = wanted.map(|(front, back)| (front.to_string(), back.to_string()));
        assert_eq!(pairs(note).0, wanted);
        // Practising words and their meanings is another thing.
        let words = note.replace("Cues", "Term");
        assert!(pairs(&words).0.is_empty());
    }

    #[test]
    fn the_first_question_of_a_table_can_stand_above_its_line() {
        let note = "| Why? | Sugar |\n| --- | --- |\n| Where is DNA? | In the nucleus |\n";
        let wanted = [("Why?", "Sugar"), ("Where is DNA?", "In the nucleus")];
        let wanted = wanted.map(|(front, back)| (front.to_string(), back.to_string()));
        assert_eq!(pairs(note).0, wanted);
        // In a typed PDF too, but not the points of an exam.
        let in_pdf = |text: &str| {
            let mut out = vec![];
            super::super::only_lettered(text, &mut out);
            out.len()
        };
        assert_eq!(in_pdf(note), 2);
        let exam = "| Question | Points |\n| --- | --- |\n| 1 | 5 |\n| 2 | 10 |\n";
        assert_eq!(in_pdf(exam), 0);
    }

    #[test]
    fn a_guide_from_word_has_no_empty_lines() {
        let found = |note: &str| {
            let lines: Vec<(&str, bool)> = super::marked_up(note).collect();
            super::below(&lines).len()
        };
        let guide =
            "Genetics\nWhat is an allele?\nA form of a gene.\n1. What shows?\nThe phenotype.\n";
        assert_eq!(found(guide), 2);
        let text =
            "Nobody knew for a long time what to say when someone asked\nWhat is a gene?\nIt was\n";
        assert_eq!(found(&text.repeat(2)), 0);
    }

    #[test]
    fn a_sign_says_which_choice_is_right() {
        for right in [
            "b) a dog ✓",
            "b) a dog *",
            "**b) a dog**",
            "- b) a dog ✅",
            "b) a dog (correct)",
        ] {
            let note = format!("1. Which one?\na) a cat\n{right}\nc) a cow\n\nMore");
            let (found, rest) = pairs(&note);
            let front = "Which one?\na) a cat\nb) a dog\nc) a cow";
            assert_eq!(
                found,
                [(front.to_string(), "b) a dog".to_string())],
                "{right}"
            );
            assert_eq!(rest, "\nMore");
        }
        for note in [
            "Which?\na) One ✓\nb) Two ✓",
            "Which?\na) One\nb) Two",
            "Which?\na) One ✓",
            "Which?\n**a)** One\n**b)** Two",
        ] {
            assert!(pairs(note).0.is_empty(), "{note}");
        }
    }

    #[test]
    fn answers_that_stand_apart_are_found() {
        both(
            "**What is ATP?**\nEnergy.\n\n**Where is DNA?**\n\nIn the nucleus.\n\n## More\ntext",
            "## More\ntext",
        );
        both(
            "Cues | Notes\n--- | ---\nWhat is ATP? | Energy.\nWhere is DNA? | In the nucleus.\n\nSummary",
            "Summary",
        );
        both(
            "| **Q** | A |\n|:--|--|\n| What is ATP? | Energy. |\n| Where is DNA? | In the nucleus. |",
            "",
        );
        both(
            "# Quiz\n1. What is ATP?\n2. Where is DNA?\n\n## Answers\n1. Energy.\n2. In the nucleus.\n",
            "# Quiz\n\n## Answers",
        );
        both(
            "1) What is ATP?\n\n2) Where is DNA?\n\n**Answer key:**\n\n1) Energy.\n2) In the nucleus.",
            "**Answer key:**",
        );
    }

    #[test]
    fn a_choice_is_shown_with_its_words() {
        let wanted = [(
            "Which is passive?\na) Osmosis\nb) A pump".to_string(),
            "a) Osmosis".to_string(),
        )];
        for note in [
            "1. Which is passive?\na) Osmosis\nb) A pump\nAnswer: a",
            "**Which is passive?**\nA. Osmosis\nB. A pump\n\n**Answer:** A",
            "Which is passive?\n- (a) Osmosis\n- (b) A pump\nAns: (a) Osmosis",
        ] {
            let (found, rest) = pairs(note);
            assert_eq!(found, wanted, "{note}");
            assert_eq!(rest.trim(), "", "{note}");
        }
        let (found, _) = pairs(
            "1. Which?\na) One\nb) Two\n2. Who?\na) Ann\nb) Ben\n\n# Answers\n1. b\n2. a, she was first",
        );
        assert_eq!(found[0].1, "b) Two");
        assert_eq!(found[1].1, "a) Ann\nshe was first");
    }

    #[test]
    fn what_is_no_question_with_an_answer_stays() {
        let long = format!("**Why does it matter?**\n{}", "Many words. ".repeat(90));
        for note in [
            "",
            "é",
            "**Why??**\nno idea",
            "**Mitosis**\nCells divide.",
            "**What is ATP?**\n\n**Where is DNA?**\n",
            "**Which?** I don't know\nEnergy.",
            &long,
            "| dog | el perro |\n|--|--|\n| cat | el gato |",
            "| What? | That |\n|--|--|\n| ATP | energy |",
            "| a | b |\n|--|--|",
            "```\n**What?**\nThat.\n```",
            "1. One\n2. Two\n\n## Answers\nSee the book.",
            "1. One\n2. Two\n\n## Answers\n1. A\n2. B\n3. C",
            "## Answers\n1. A\n2. B",
            "Which?\na) One\nb) Two",
            "Which?\na) One\nAnswer: a",
            "Which?\na) One\nb) Two\nAnswer: e",
        ] {
            let (found, rest) = pairs(note);
            assert!(found.is_empty(), "{note}: {found:?}");
            assert_eq!(rest, note);
        }
    }
}
