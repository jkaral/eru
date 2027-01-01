//! Questions that already have their answer in a note, the way people write them without any app for
//! flashcards: "Q: …" with "A: …" below it, a question in a list with its answer indented under it,
//! questions on lines of their own with the answers right below them, a toggle as Notion saves it,
//! and Obsidian's `> [!question]`. Questions with choices are left alone, because the choices belong
//! to them, unless "Answer: b" stands below them.

mod apart;
pub use apart::on_pages;
pub mod exam;
pub mod exercise;
pub mod paragraphs;
mod same_line;
pub mod slides;
mod verdicts;

use super::parts::cases::label;
use super::parts::marked_up;
use super::written::{Written, add, indent, tidy};
use super::{ASKS, shown_line};

/// Longer questions are texts of their own.
const LONGEST_QUESTION: usize = 8;

/// The note without the questions that are taken out of it.
pub fn take(body: &str, out: &mut Vec<Written>) -> String {
    let body = exam::without_marks(body);
    let body = apart::at_the_end(&body, out);
    let lines: Vec<(&str, bool)> = marked_up(&body).collect();
    let mut below = apart::below(&lines);
    let mut apart = paragraphs::all(&lines, false);
    let mut beside = same_line::all(&lines);
    beside.extend(verdicts::all(&lines));
    // "Issue: is an ad an offer?" with "Held: …" below it is a line of a case.
    let in_case = |at: usize| {
        let next = lines[at + 1..].iter().find(|l| !l.0.trim().is_empty());
        let next = next.filter(|l| answer(l.0).is_none());
        // "Frage: Hat A gestohlen?" too, when what happened stands above it.
        let above = lines[..at].iter().rfind(|l| !l.0.trim().is_empty());
        let is_below_facts = above.is_some_and(|l| label(l.0).is_some() && answer(l.0).is_none());
        (question(lines[at].0).is_none() || is_below_facts)
            && label(lines[at].0).is_some()
            && next.is_some_and(|l| label(l.0).is_some())
    };
    for found in [&mut below, &mut apart, &mut beside] {
        found.retain(|at, _| !in_case(*at));
    }
    let mut rest = String::with_capacity(body.len());
    // Where the paragraph began that stands right above, in the lines and in the rest.
    let mut above = (0, 0);
    let mut at = 0;
    while let Some((line, code)) = lines.get(at).copied() {
        if code {
            rest += line;
            at += 1;
            continue;
        }
        let from = &lines[at..];
        if let Some((summary, back, long)) = toggle(from) {
            let is_answer = is_answer_name(&summary);
            let question: Vec<&str> = lines[above.0..at].iter().map(|l| l.0).collect();
            let front = if is_answer { tidy(&question) } else { summary };
            if asks(&front) || is_answer && !front.is_empty() {
                let is_new = add(out, &front, &back, false);
                if is_new && is_answer {
                    rest.truncate(above.1);
                }
                if is_new {
                    at += long;
                    above = (at, rest.len());
                    continue;
                }
            }
        }
        if let Some((cards, long)) = apart::table(from) {
            for (front, back) in cards {
                add(out, &front, &back, false);
            }
            at += long;
            above = (at, rest.len());
            continue;
        }
        let found = apart::chosen(from)
            .or_else(|| exercise::exercise(from, false))
            .or_else(|| lettered(from))
            .or_else(|| boxed(from))
            .or_else(|| listed(from))
            .or_else(|| apart::bold(from))
            .or_else(|| below.remove(&at))
            .or_else(|| beside.remove(&at))
            .or_else(|| apart.remove(&at));
        if let Some((front, back, long)) = found
            && add(out, bare(question(&front).unwrap_or(&front)), &back, false)
        {
            at += long;
            above = (at, rest.len());
            continue;
        }
        rest += line;
        at += 1;
        if line.trim().is_empty() && !lines.get(at).is_some_and(|l| starts_toggle(l.0)) {
            above = (at, rest.len());
        }
    }
    rest
}

/// Slides and typed PDFs: only "Q: …" with "A: …" below it, statements that are true or false, and tables
/// with a question in every row, because
/// there a question alone is often a title. Returns what is left.
pub fn only_lettered(text: &str, out: &mut Vec<Written>) -> String {
    let lines: Vec<(&str, bool)> = marked_up(text).collect();
    let mut verdicts = verdicts::all(&lines);
    // A long sentence goes on below, and its end alone says nothing.
    verdicts.retain(|at, _| {
        let begins = lines[*at].0.trim_start();
        let begins = begins.starts_with(|c: char| c.is_ascii_digit() || "-•*".contains(c));
        begins || *at == 0 || lines[*at - 1].0.trim().is_empty()
    });
    let mut rest = String::with_capacity(text.len());
    let mut at = 0;
    while at < lines.len() {
        if let Some((front, back, long)) = verdicts.remove(&at)
            && add(out, &front, &back, false)
        {
            at += long;
            continue;
        }
        // In an exam, points stand next to the numbers of its questions.
        let in_words = |card: &(String, String)| card.1.contains(char::is_alphabetic);
        if !lines[at].1
            && let Some((cards, long)) = apart::table(&lines[at..])
            && cards.iter().any(in_words)
        {
            for (front, back) in cards {
                add(out, &front, &back, false);
            }
            at += long;
            continue;
        }
        if !lines[at].1
            && let Some((front, back, long)) = lettered(&lines[at..])
            && add(out, &front, &back, false)
        {
            at += long;
            continue;
        }
        rest += lines[at].0;
        at += 1;
    }
    rest
}

/// A question that is all in bold, without its stars: it is shown as a heading already.
fn bare(front: &str) -> &str {
    let inside = front.strip_prefix("**").and_then(|f| f.strip_suffix("**"));
    inside.filter(|f| !f.contains("**")).unwrap_or(front)
}

type Found = (String, String, usize);

/// What comes behind "Q:", "**Q1.**", "Question 2:" or "- Q:". The same for an answer.
fn behind<'a>(line: &'a str, names: &[&str]) -> Option<&'a str> {
    let start = line.trim_start_matches(|c: char| !c.is_alphanumeric());
    let front = &line[..line.len() - start.len()];
    if !front
        .chars()
        .all(|c| c.is_whitespace() || "-*+_>•◦▪●○–".contains(c))
    {
        return None;
    }
    let letters = start.find(|c: char| !c.is_alphabetic())?;
    let name = start[..letters].to_lowercase();
    if !names.contains(&name.as_str()) {
        return None;
    }
    let after =
        start[letters..].trim_start_matches(|c: char| c.is_ascii_digit() || " *_".contains(c));
    let sign = after.strip_prefix([':', '：', '.', ')'])?;
    // "Q. and A." is no question, and "q.e.d." neither.
    let is_short = start[letters..].starts_with('.') && !sign.starts_with([' ', '*', '\n']);
    let bold = sign.trim_start_matches(['*', '_']);
    (!is_short).then_some(bold.trim())
}

/// The word for a question, and the one for its answer, in the languages that notes are in.
const QUESTIONS: [&str; 18] = [
    "q",
    "question",
    "frage",
    "pregunta",
    "pergunta",
    "domanda",
    "vraag",
    "вопрос",
    "问",
    "问题",
    "問",
    "問題",
    "질문",
    "سؤال",
    "السؤال",
    "سوال",
    "پرسش",
    "שאלה",
];
const ANSWERS: [&str; 24] = [
    "a",
    "ans",
    "answer",
    "antwort",
    "réponse",
    "reponse",
    "respuesta",
    "resposta",
    "risposta",
    "antwoord",
    "ответ",
    "答",
    "答案",
    "答え",
    "답",
    "답변",
    "r",
    "ج",
    "جواب",
    "الجواب",
    "الإجابة",
    "پاسخ",
    "ת",
    "תשובה",
];
/// Their first letters. "P: pressure" and "V: volume" explain signs, so these need a question mark.
const LETTERS: [&str; 6] = ["f", "p", "d", "v", "س", "ש"];

pub fn question(line: &str) -> Option<&str> {
    let asks = |front: &&str| shown_line(front).ends_with(ASKS);
    behind(line, &QUESTIONS).or_else(|| behind(line, &LETTERS).filter(asks))
}

fn answer(line: &str) -> Option<&str> {
    behind(line, &ANSWERS)
}

/// "Q: …" and "A: …", on one line or below each other.
fn lettered(lines: &[(&str, bool)]) -> Option<Found> {
    let first = question(lines[0].0)?;
    let split = [" A: ", " R: ", " Antwort: ", " Respuesta: ", " ج: ", " ת: "];
    if let Some((front, back)) = split.iter().find_map(|sign| first.split_once(sign)) {
        return Some((front.trim().into(), back.trim().into(), 1));
    }
    let mut front = vec![first];
    let mut at = 1;
    let start = loop {
        let (line, code) = *lines.get(at)?;
        if let Some(back) = answer(line).filter(|_| !code) {
            break back;
        }
        if at > LONGEST_QUESTION || !code && (question(line).is_some() || is_heading(line)) {
            return None;
        }
        front.push(line.trim_end());
        at += 1;
    };
    let mut back = vec![start];
    at += 1;
    // "A:" alone has its answer below it.
    while start.is_empty() && lines.get(at).is_some_and(|l| l.0.trim().is_empty()) {
        at += 1;
    }
    let ends = |line: &str| line.trim().is_empty() || is_heading(line) || question(line).is_some();
    while let Some((line, _)) = lines.get(at).filter(|(l, code)| *code || !ends(l)) {
        back.push(line.trim_end_matches(['\n', '\r']));
        at += 1;
    }
    // "A: cat", "B: dog"
    if back
        .iter()
        .skip(1)
        .any(|line| behind(line, &["b"]).is_some())
    {
        return None;
    }
    Some((front.join("\n").trim().into(), tidy_all(&back), at))
}

fn tidy_all(lines: &[&str]) -> String {
    // The first line stood behind "A:", so it says nothing about how far the others are indented.
    let below = tidy(&lines[1..]);
    format!("{}\n{below}", lines[0]).trim().to_string()
}

/// "> [!question] What is ATP?" with the answer in the box below it.
fn boxed(lines: &[(&str, bool)]) -> Option<Found> {
    let inside = |line: &str| -> Option<String> {
        let line = line.trim_start();
        line.starts_with('>').then(|| {
            let bare = line.trim_start_matches(['>', ' ']);
            // Only one space belongs to ">": the others say how deep a point is.
            let all = line.trim_start_matches('>');
            let all = all.strip_prefix(' ').unwrap_or(all);
            if all.starts_with('>') { bare } else { all }
                .trim_end()
                .to_string()
        })
    };
    let first = inside(lines[0].0)?;
    let (kind, title) = first.strip_prefix("[!")?.split_once(']')?;
    if !["question", "faq", "help"].contains(&kind.to_lowercase().as_str()) {
        return None;
    }
    let title = title.trim_start_matches(['-', '+']).trim();
    let all = lines.iter().skip(1).map_while(|l| inside(l.0));
    let all: Vec<String> = all.collect();
    let long = all.len() + 1;
    // The answer can be in a box of its own: "[!success]- Answer".
    let mut back: Vec<&str> = all.iter().map(String::as_str).collect();
    back.retain(|line| !line.starts_with("[!"));
    let front = if title.is_empty() && !back.is_empty() {
        back.remove(0)
    } else {
        title
    };
    let back = tidy(&back);
    (!has_choices(&back)).then(|| (front.to_string(), back, long))
}

/// "1. What is ATP?" with the answer indented below it.
fn listed(lines: &[(&str, bool)]) -> Option<Found> {
    let line = lines[0].0;
    let start = line.trim_start();
    let digits = start.trim_start_matches(|c: char| c.is_ascii_digit());
    let front = match digits.len() < start.len() {
        true => digits.strip_prefix(['.', ')'])?.strip_prefix(' ')?,
        false => super::written::point(line)?,
    };
    let plain = shown_line(front);
    // "Why??" is something the student doesn't know yet.
    if !plain.ends_with(ASKS) || plain.ends_with("??") || front.starts_with('[') {
        return None;
    }
    let deep = indent(line);
    let is_below =
        |(line, code): &&(&str, bool)| *code || line.trim().is_empty() || indent(line) > deep;
    let mut long = lines[1..].iter().take_while(is_below).count();
    while long > 0 && lines[long].0.trim().is_empty() {
        long -= 1;
    }
    let back: Vec<&str> = lines[1..=long].iter().map(|l| l.0).collect();
    let back = tidy(&back);
    // Below a question there can also be smaller questions.
    let asks = back.lines().any(|l| shown_line(l).ends_with(ASKS));
    (!back.is_empty() && !asks && !has_choices(&back))
        .then(|| (front.trim().into(), back, long + 1))
}

/// "a) a cat" as the first line.
fn has_choices(back: &str) -> bool {
    let first = back.trim_start_matches(|c: char| " -*+([".contains(c));
    let mut letters = first.chars();
    let is_a = matches!(letters.next(), Some('a' | 'A'));
    is_a && matches!(letters.next(), Some(')' | '.' | ']' | ':'))
        || first.starts_with("x]")
        || back.trim_start().starts_with("- [ ]")
}

fn starts_toggle(line: &str) -> bool {
    line.trim_start()
        .to_ascii_lowercase()
        .starts_with("<details")
}

/// A toggle that starts on this line: its title and what is hidden in it.
fn toggle(lines: &[(&str, bool)]) -> Option<Found> {
    if !starts_toggle(lines[0].0) {
        return None;
    }
    let is_end = |line: &str| line.to_ascii_lowercase().contains("</details>");
    let long = lines.iter().position(|(l, code)| !code && is_end(l))? + 1;
    let all: String = lines[..long].iter().map(|l| l.0).collect();
    let lower = all.to_ascii_lowercase();
    let from = lower.find("<summary>")? + "<summary>".len();
    let to = from + lower[from..].find("</summary>")?;
    let end = lower.find("</details>")?;
    let hidden = all.get(to + "</summary>".len()..end)?;
    // One toggle in another, or something behind it on the same line.
    let is_simple =
        lower.matches("<details").count() == 1 && all[end + "</details>".len()..].trim().is_empty();
    let hidden: Vec<&str> = hidden.split_inclusive('\n').collect();
    is_simple.then(|| (all[from..to].trim().to_string(), tidy(&hidden), long))
}

/// "What is Km?" and "Define Km", as in an exam. "State of matter" asks nothing.
fn asks(title: &str) -> bool {
    const ORDERS: [&str; 38] = [
        "define",
        "explain",
        "describe",
        "compare",
        "contrast",
        "distinguish",
        "outline",
        "prove",
        "derive",
        "state",
        "list",
        "name",
        "definiere",
        "erkläre",
        "beschreibe",
        "nenne",
        "définir",
        "expliquer",
        "explica",
        "nennen",
        "erklären",
        "beschreiben",
        "definieren",
        "vergleichen",
        "vergleiche",
        "berechnen",
        "berechne",
        "begründen",
        "begründe",
        "définissez",
        "expliquez",
        "décrire",
        "décrivez",
        "calculer",
        "calculez",
        "calcula",
        "calcule",
        "calculate",
    ];
    let title = shown_line(title);
    let mut words = title.split_whitespace();
    let first = words.next().unwrap_or_default().to_lowercase();
    let is_order = ORDERS.contains(&first.as_str());
    title.ends_with(ASKS) || is_order && words.next().is_some_and(|next| next != "of")
}

fn is_answer_name(title: &str) -> bool {
    let title = shown_line(title).to_lowercase();
    let title = title.trim_matches(|c: char| !c.is_alphanumeric());
    [
        "answer",
        "answers",
        "answer key",
        "solution",
        "solutions",
        "show answer",
        "show solution",
        "click for answer",
        "reveal",
        "lösung",
        "lösungen",
        "antworten",
        "musterlösung",
        "musterlösungen",
        "lösungsschlüssel",
        "corrigé",
        "corrigés",
        "réponses",
        "solución",
        "soluciones",
        "respuestas",
        "soluzioni",
        "risposte",
        "respostas",
        "oplossingen",
        "antwoorden",
    ]
    .contains(&title)
}

fn is_heading(line: &str) -> bool {
    let name = line.trim_start_matches('#');
    name.len() < line.len() && name.starts_with(' ')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(note: &str) -> Vec<(String, String)> {
        let mut out = vec![];
        take(note, &mut out);
        out.into_iter().map(|c| (c.front, c.back)).collect()
    }

    /// The two questions that every way to write them below has.
    fn both(note: &str) {
        let wanted = [
            ("What is ATP?", "Energy."),
            ("Where is DNA?", "In the nucleus."),
        ];
        let found = pairs(note);
        let found: Vec<_> = found
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        assert_eq!(found, wanted, "{note}");
    }

    #[test]
    fn questions_with_their_answers_are_found() {
        both("# Cells\n\nQ: What is ATP?\nA: Energy.\n\nQ: Where is DNA?\nA: In the nucleus.\n");
        both(
            "**Q:** What is ATP?\n**A:** Energy.\n**Question 2:** Where is DNA?\n**Answer:** In the nucleus.",
        );
        both("- Q1. What is ATP?\n- A1. Energy.\n\nQ: Where is DNA? A: In the nucleus.");
        both(
            "1. What is ATP?\n   Energy.\n2. **Where is DNA?**\n   - In the nucleus.\n\nMore."
                .replace("**", "")
                .as_str(),
        );
        both("- What is ATP?\n\t- Energy.\n- Where is DNA?\n\t- In the nucleus.");
        both(
            "> [!question]- What is ATP?\n> Energy.\n\n> [!FAQ] Where is DNA?\n>> [!success]- Answer\n>> In the nucleus.",
        );
        both(
            "<details>\n<summary>What is ATP?</summary>\n\nEnergy.\n\n</details>\n<details><summary>Where is DNA?</summary>In the nucleus.</details>",
        );
        both(
            "What is ATP?\n\n<details><summary>Answer</summary>Energy.</details>\n\nWhere is DNA?\n<details>\n<summary>Show answer</summary>\nIn the nucleus.\n</details>",
        );
    }

    #[test]
    fn questions_in_other_languages_are_found() {
        both("Frage: What is ATP?\nAntwort: Energy.\n\nF: Where is DNA?\nA: In the nucleus.");
        both(
            "Question : What is ATP?\nRéponse : Energy.\n\nQ : Where is DNA?\nR : In the nucleus.",
        );
        both(
            "P: What is ATP?\nR: Energy.\n\n**Pregunta 2:** Where is DNA?\n**Respuesta:** In the nucleus.",
        );
        both("D: What is ATP?\nR: Energy.\n\nV: Where is DNA?\nA: In the nucleus.");
        // From right to left.
        for (q, a) in [("س", "ج"), ("السؤال 1", "الجواب"), ("שאלה", "תשובה")]
        {
            both(&format!(
                "{q}: What is ATP?\n{a}: Energy.\n\n{q}: Where is DNA?\n{a}: In the nucleus."
            ));
        }
        let found = pairs("**ما هو الإنزيم؟**\nبروتين.\n**أين المادة الوراثية؟**\nفي النواة.\n");
        assert_eq!(found.len(), 2, "{found:?}");
        both("问：What is ATP?\n答：Energy.\n\n問題：Where is DNA?\n答え：In the nucleus.");
        // What the signs in an equation stand for.
        let signs = "P: pressure\nV: volume\nR: gas constant\nF: force\nA: area";
        assert!(pairs(signs).is_empty(), "{:?}", pairs(signs));
    }

    #[test]
    fn the_question_of_a_case_stays_with_what_happened() {
        let case = |name: &str, theft: &str| {
            format!(
                "**{name}**\n**Sachverhalt:** {theft}\n**Frage:** Hat A gestohlen?\n**Lösung:** Ja.\n"
            )
        };
        let note = case("Fall 1", "A nimmt einen Apfel.") + &case("Fall 2", "A leiht ein Rad.");
        assert!(pairs(&note).is_empty(), "{:?}", pairs(&note));
        both(
            "Thema: Zellen\nFrage: What is ATP?\nAntwort: Energy.\nFrage: Where is DNA?\nAntwort: In the nucleus.",
        );
    }

    #[test]
    fn a_page_can_say_what_is_true_and_what_is_false() {
        let page = "True or false\n1. The Earth is round. (true)\n\n2. The Sun is cold. (false)\n\n\
                    Water can be found in all of the cells\nof a plant and it is blue. F\n";
        let mut out = vec![];
        let rest = only_lettered(page, &mut out);
        assert_eq!(out.len(), 2);
        assert!(rest.contains("it is blue. F"), "{rest}");
    }

    #[test]
    fn a_question_in_bold_has_no_stars() {
        both("**What is ATP?** Energy.\n\n**Where is DNA?** In the nucleus.");
    }

    #[test]
    fn answers_right_below_their_questions_are_found() {
        both("What is ATP?\nEnergy.\n\nWhere is DNA?\nIn the nucleus.\n");
        both(
            "# Cells\n## Now\nWhat is ATP?\nEnergy.\nWhere is DNA?\nIn the nucleus.\n## More\nText",
        );
        both("1. What is ATP?\nEnergy.\n\n2. Where is DNA?\nIn the nucleus.");
        for note in [
            // A text that asks its reader something.
            "Why did it fall?\nHistorians disagree about that.\n\nRome was large.",
            "It fell. But\nwhy?\nNobody knows.\n\nAnd so what\nnow?\nWe wait.",
            "What is ATP?\nWhere is DNA?\n\nWho was Darwin?\n",
            "Which one?\na) a cat\nb) a dog\n\nWhich now?\na) a cow\nb) a pig",
            "Why??\nno idea\n\nHow??\nno idea",
        ] {
            assert!(pairs(note).is_empty(), "{note}: {:?}", pairs(note));
        }
    }

    #[test]
    fn a_toggle_can_ask_like_an_exam() {
        let toggle = |title: &str| format!("<details><summary>{title}</summary>Hidden.</details>");
        for title in ["Define Km", "<b>Explain osmosis.</b>", "Erkläre Osmose"] {
            assert_eq!(pairs(&toggle(title)).len(), 1, "{title}");
        }
        for title in ["State of matter", "Define", "Names", "Definition of Km", ""] {
            assert!(pairs(&toggle(title)).is_empty(), "{title}");
        }
    }

    #[test]
    fn an_answer_can_have_several_lines() {
        let found = pairs("Q: Name two.\nA:\n\n- one\n- two\n\nMore text.");
        assert_eq!(found, [("Name two.".into(), "- one\n- two".into())]);
        let mut out = vec![];
        let rest = take("Before.\n\nQ: Why?\nA: So.\n\nAfter.", &mut out);
        assert_eq!(rest, "Before.\n\n\nAfter.");
    }

    #[test]
    fn what_has_no_answer_stays_in_the_note() {
        for note in [
            "",
            "Q: What is ATP?",
            "Q: Which?\nA: a cat\nB: a dog",
            "1. Which one?\n   a) a cat\n   b) a dog",
            "- Which one?\n\t- [ ] a cat\n\t- [x] a dog",
            "- Why??\n\t- no idea",
            "1. What is ATP?\n2. Where is DNA?",
            "- What to learn?\n\t- What is ATP?",
            "```\nQ: What?\nA: That.\n```",
            "Q and A session\nA: hello",
            "<details><summary>More</summary>Long text.</details>",
            "<details><summary>What?</summary>",
            "> [!note] What?\n> That.",
            "é. Q\nq.e.d.\nA: é",
        ] {
            let mut out = vec![];
            let rest = take(note, &mut out);
            assert!(out.is_empty(), "{note}: {out:?}");
            assert_eq!(rest, note);
        }
    }
}
