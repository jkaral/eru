//! Practising in eru's own window: a page from the student's notes with its writing covered. They
//! say what they remember, uncover it, and say how it went. A long typed note is asked about in parts. That is saved like the scores AI apps
//! give, so it decides what comes back sooner. AI apps can leave questions here, which are asked
//! without them later.

pub mod about;
mod abroad;
mod answered;
mod apps;
pub mod around;
mod contents;
mod front;
mod general;
mod handout;
mod kinds;
mod midway;
pub mod parts;
mod prompts;
pub mod shown;
mod spoken;
mod templates;
mod worth;
mod wrapped;
mod written;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::db::{Db, PageText, Recall};
use crate::ingest::is_flagged;
use crate::lessons;
use crate::office;
use crate::review::{SHAKY, SOLID};
use crate::typed::without_properties;
use parts::Part;
use written::Written;

/// The signs behind a question, in Chinese and in Arabic too.
const ASKS: [char; 3] = ['?', '？', '؟'];
/// How many pages one round has. Short enough to finish.
const ROUND: usize = 5;
/// And in a practice test.
const TEST: usize = 10;
/// Pages with fewer letters than this say too little to ask about.
const ALMOST_EMPTY: usize = 25;
const LONGEST_HEADING: usize = 80;
/// Fewer letters than this below a title are no answer.
const NO_ANSWER: usize = 3;

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS questions (
    id       INTEGER PRIMARY KEY,
    notebook TEXT NOT NULL,
    page     INTEGER NOT NULL,
    question TEXT NOT NULL,
    answer   TEXT NOT NULL,
    at       TEXT NOT NULL,
    UNIQUE (notebook, page, question)
);
"#;

#[derive(Debug, Serialize)]
pub struct Card {
    pub notebook: String,
    pub page: i64,
    /// What is shown before the page is uncovered: a question, or the page's first line.
    pub heading: String,
    /// What it is about, when the heading is "Results" or "Definition".
    pub subject: Option<String>,
    /// What the score is saved under. No two pages or questions have the same.
    pub topic: String,
    /// The rest of a typed page. A handwritten one has its picture.
    pub text: String,
    pub image: Option<String>,
    #[serde(skip)]
    pub in_pdf: bool,
    /// A question an AI app wrote or the student has in their note, with its answer.
    pub question: Option<Question>,
}

/// A question about one page, kept to be asked again.
#[derive(Debug, Clone, Serialize)]
pub struct Question {
    /// 0 for a flashcard that is in the note itself.
    pub id: i64,
    #[serde(skip)]
    pub page: i64,
    #[serde(skip)]
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Knew,
    Partly,
    Not,
}

impl Answer {
    fn confidence(self) -> i64 {
        match self {
            Answer::Knew => 90,
            Answer::Partly => 55,
            Answer::Not => 15,
        }
    }
}

/// What to practise in a notebook now.
pub fn round(db: &Db, notebook: &str) -> Result<Vec<Card>> {
    let cards = deck(db, notebook)?.into_iter().take(ROUND);
    Ok(cards.map(|(.., card)| card).collect())
}

/// A practice test over several notebooks. Each one gives a page before any gives its second, so
/// that the subjects are mixed and none is left out while there is room.
pub fn test(db: &Db, notebooks: &[String]) -> Result<Vec<Card>> {
    let mut cards = vec![];
    for notebook in notebooks {
        cards.extend(deck(db, notebook)?.into_iter().take(TEST).enumerate());
    }
    cards.sort_by_key(|(turn, (order, when, _))| (*turn, *order, *when));
    let cards = cards.into_iter().take(TEST);
    Ok(cards.map(|(_, (.., card))| card).collect())
}

/// Everything in a notebook that can be practised, with how soon it should be: first what the
/// student marked or was shaky on, then what they never practised, then what they practised longest
/// ago. A page with questions is asked about with one of them. A long typed note is asked about
/// part by part, and with each of its questions. Flashcards in a typed note are asked one by one, and
/// only what is left of the note is a part.
fn deck(db: &Db, notebook: &str) -> Result<Vec<Turn>> {
    let mut by_topic: HashMap<(i64, String), (DateTime<Utc>, i64)> = HashMap::new();
    for r in db.recalls()? {
        if let (true, Some(page)) = (r.notebook == notebook, r.page) {
            by_topic.insert((page, r.topic.to_lowercase()), (r.at, r.confidence));
        }
    }
    // The last score of a page, whatever it was about.
    let mut by_page: HashMap<i64, (DateTime<Utc>, i64)> = HashMap::new();
    for ((page, _), seen) in &by_topic {
        let last = by_page.entry(*page).or_insert(*seen);
        *last = (*last).max(*seen);
    }
    let order = |seen: Option<&(DateTime<Utc>, i64)>, marked: bool| match seen {
        Some((_, sure)) if *sure < SHAKY || (*sure < SOLID && marked) => 0,
        None if marked => 0,
        None => 1,
        Some(_) => 2,
    };
    let seen_of = |page: i64, topic: &str| by_topic.get(&(page, topic.to_lowercase()));
    let mut questions: HashMap<i64, Vec<Question>> = HashMap::new();
    for q in db.questions(notebook)? {
        questions.entry(q.page).or_default().push(q);
    }
    let mut pages = db.read_pages(notebook, 1, i64::MAX)?;
    if office::is_office(Path::new(notebook)) {
        for p in &mut pages {
            p.text = office::without_top(&p.text).to_string();
            if !has_slides(notebook) && !questions.contains_key(&p.page) {
                p.text = front::without_writer(&p.text);
            }
        }
    }
    // The first slide isn't asked, but says what the others are about.
    let opening = pages
        .first()
        .filter(|p| p.page == 1 && has_slides(notebook));
    let opening = opening.map(|p| heading(&p.text));
    // A question on a slide, and its answer on the next one.
    let mut quiz: HashMap<i64, (String, String)> = HashMap::new();
    let typed = |p: &PageText| {
        (p.in_pdf || has_slides(notebook))
            && p.image_path.is_none()
            && !questions.contains_key(&p.page)
    };
    for two in pages.windows(2) {
        let (one, next) = (&two[0], &two[1]);
        let is_pair = one.page + 1 == next.page && !quiz.contains_key(&(one.page - 1));
        if is_pair
            && typed(one)
            && typed(next)
            && let Some(found) = answered::slides::question(&one.text, &next.text)
        {
            quiz.insert(one.page, found);
        }
    }
    pages.retain(|p| !quiz.contains_key(&(p.page - 1)));
    if pages.iter().all(|p| p.in_pdf && typed(p))
        && spoken::is_lecture(pages.iter().map(|p| p.text.as_str()))
    {
        for p in &mut pages {
            p.text = spoken::said(&p.text);
        }
    }
    for p in pages.iter_mut().filter(|p| p.in_pdf && typed(p)) {
        if p.text.contains("__") {
            p.text = p
                .text
                .split_inclusive('\n')
                .filter(|l| !worth::is_form(l))
                .collect();
        }
        if p.page == 1 {
            p.text = front::of_pdf(&p.text);
        }
        if let Some(left) = contents::without_contents(&p.text) {
            p.text = left;
        }
    }
    // The slides of each page of a handout.
    let mut on_handout: HashMap<i64, Vec<String>> = HashMap::new();
    for p in &mut pages {
        if (p.in_pdf || has_slides(notebook)) && !questions.contains_key(&p.page) {
            p.text = around::without_sources(&p.text);
            if p.in_pdf
                && p.image_path.is_none()
                && let Some(mut slides) = handout::slides(&p.text)
            {
                let mut is_first = p.page == 1;
                let mut about = vec![];
                for slide in &slides {
                    let is_beside = around::is_around(slide, std::mem::take(&mut is_first));
                    about.push(is_flagged(slide) || !is_beside);
                }
                if about.contains(&true) {
                    let mut about = about.into_iter();
                    slides.retain(|_| about.next() == Some(true));
                }
                p.text = slides.join("\n\n");
                on_handout.insert(p.page, slides);
            }
        }
    }
    for p in pages.iter().filter(|p| typed(p)) {
        if let Some(found) = answered::slides::on_one(&p.text) {
            quiz.entry(p.page).or_insert(found);
        }
    }
    // An exam in a PDF, and its key at the end.
    let mut exam: HashMap<i64, Vec<Written>> = HashMap::new();
    if pages.iter().all(|p| p.in_pdf && typed(p)) {
        let texts: Vec<_> = pages
            .iter()
            .map(|p| answered::exam::without_marks(&p.text))
            .collect();
        let found = answered::on_pages(&texts.iter().map(|t| &**t).collect::<Vec<_>>());
        if found.iter().any(|(cards, _)| !cards.is_empty()) {
            for (p, (cards, left)) in pages.iter_mut().zip(found) {
                p.text = worth::without_forms(&left);
                if !cards.is_empty() {
                    exam.insert(p.page, cards);
                }
            }
        }
    }
    // A document from Word is a note like any other, but slides aren't.
    let is_note = |p: &PageText| is_note(p) && !has_slides(notebook);
    let has_cards = |p: &PageText| is_note(p) && !written::cards(&p.text).0.is_empty();
    pages.retain(|p| {
        questions.contains_key(&p.page)
            || exam.contains_key(&p.page)
            || letters(&p.text, char::is_alphanumeric) >= ALMOST_EMPTY
            || has_cards(p)
    });
    // "Lecture 5.md" and "Lecture 5.pdf" are one notebook, with a first page each.
    let mut on_page: HashMap<i64, Vec<String>> = HashMap::new();
    for p in &pages {
        on_page.entry(p.page).or_default().push(p.text.clone());
    }
    let first = pages.first().map_or(1, |p| p.page);
    let steps = built_up(&pages, has_slides(notebook));
    pages.retain(|p| !steps.contains(&p.page) || questions.contains_key(&p.page));
    let printed = on_every_page(&pages);
    // Nobody has to know a table of contents or a list of sources by heart. A number or the name of the
    // course can stand above its title.
    let is_slide = |p: &PageText| {
        let is_typed = p.image_path.is_none() || office::has_pictures(&p.text);
        is_typed && (p.in_pdf || office::is_slides(Path::new(notebook)))
    };
    let is_worth = |p: &PageText| {
        let is_around = || {
            let is_it = |text: &str| around::is_around(text, p.page == first);
            is_slide(p) && (is_it(&p.text) || p.in_pdf && is_it(&bare(p, &printed)))
        };
        questions.contains_key(&p.page)
            || is_flagged(&p.text)
            || !(is_index(&p.text) || is_around())
    };
    if pages.iter().any(is_worth) {
        pages.retain(is_worth);
    }
    // A page of a PDF with nothing but those lines on it had a picture.
    let has_own = |p: &PageText| {
        !p.in_pdf
            || p.image_path.is_some()
            || is_flagged(&p.text)
            || questions.contains_key(&p.page)
            || letters(&without_header(p, &printed), char::is_alphabetic) >= 3
    };
    if pages.iter().any(has_own) {
        pages.retain(has_own);
    }
    // "1770 Map" was the title of a picture, and there is nothing to look at after it was asked.
    let has_answer = |p: &PageText| {
        let long = |text: &str| letters(text, char::is_alphanumeric);
        let own = || without_header(p, &printed);
        !p.in_pdf
            || p.image_path.is_some()
            || is_flagged(&p.text)
            || questions.contains_key(&p.page)
            || exam.contains_key(&p.page)
            || quiz.contains_key(&p.page)
            || long(&bare(p, &printed)) >= long(&heading(&own())) + NO_ANSWER
    };
    if pages.iter().any(has_answer) {
        pages.retain(has_answer);
    }
    // The parts of each page. Most have one: the whole page.
    let mut split: Vec<(PageText, Vec<Part>, Vec<Written>)> = vec![];
    // Several pages aren't one note.
    let file = title_of_file(notebook).filter(|_| on_page.len() == 1);
    // The last title in a typed PDF: the text after it can go on for pages.
    let mut above: Option<String> = None;
    for mut p in pages {
        let mut own = vec![];
        if is_note(&p) {
            p.text = apps::without_fields_of_page(&p.text);
        }
        if let Some((front, back)) = quiz.remove(&p.page) {
            written::add(&mut own, &front, &back, false);
            p.text.clear();
        } else if has_cards(&p) {
            (own, p.text) = written::cards(&p.text);
        } else if p.in_pdf && p.image_path.is_none() {
            let rest =
                answered::exercise::in_pdf(&answered::exam::without_marks(&p.text), &mut own);
            let rest = answered::paragraphs::in_pdf(&rest, &mut own);
            let rest = answered::only_lettered(&rest, &mut own);
            if !own.is_empty() {
                p.text = rest;
            }
            own.extend(exam.remove(&p.page).unwrap_or_default());
        } else if is_slide(&p) {
            p.text = answered::only_lettered(&p.text, &mut own);
        }
        // Handwriting has its picture, and that shows the whole page.
        let mut parts = if p.image_path.is_some() {
            vec![]
        } else if p.in_pdf {
            let slides = on_handout.get(&p.page).filter(|_| own.is_empty());
            let parts = match slides {
                Some(slides) => slides.iter().flat_map(|s| midway::slide(s)).collect(),
                None => {
                    let own = bare(&p, &printed);
                    midway::parts(around::below_course(&own), &mut above)
                }
            };
            let whole = || parts::parts(&bare(&p, &printed), None);
            let mut parts = if parts.is_empty() { whole() } else { parts };
            // The sources at the end of an article.
            let is_text = |part: &Part| {
                let name = part.name.rsplit(": ").next().unwrap_or("");
                part.marked || !is_index(&format!("{name}\n{}", part.text))
            };
            if parts.iter().any(is_text) {
                parts.retain(is_text);
            }
            // Of a handout with several slides on a page, those around the subject.
            let mut at_top = p.page == first;
            let about: Vec<bool> = parts
                .iter()
                .map(|part| {
                    let is_first = std::mem::take(&mut at_top);
                    part.marked || !around::is_slide_beside(&part.name, &part.text, is_first)
                })
                .collect();
            if about.contains(&true) {
                let mut about = about.into_iter();
                parts.retain(|_| about.next() == Some(true));
            }
            parts
        } else {
            parts::parts(&p.text, file.filter(|_| is_note(&p)))
        };
        // In a PDF, nothing marks the title as one.
        let title = if p.in_pdf {
            heading(&p.text)
        } else {
            String::new()
        };
        let left = || p.text.replacen(&title, "", 1);
        if parts.is_empty() && (own.is_empty() || says_more(&left())) {
            let mut first = own_heading(&p, &printed);
            // The page begins in the middle of a sentence. The next one that is whole can be asked.
            if p.in_pdf
                && p.image_path.is_none()
                && let Some(next) = midway::next_paragraph(&bare(&p, &printed))
            {
                first = heading(next);
            }
            if p.in_pdf
                && p.image_path.is_none()
                && midway::says_little(&first)
                && let Some(last) = &above
            {
                first.clone_from(last);
            } else if p.in_pdf && above.is_none() && midway::is_numbered(&first) {
                above = Some(first.clone());
            }
            let filled = is_note(&p).then(|| parts::only_filled(&p.text, &first));
            let file = file.filter(|_| is_note(&p) && parts::begins_with_text(&p.text, &first));
            let name = filled.flatten().or(file.map(str::to_string));
            parts.push(Part {
                name: name.unwrap_or(first),
                marked: is_flagged(&p.text),
                text: String::new(),
            });
        }
        // Tasks, links and office hours are nothing to know by heart. Slides have their own list.
        if is_note(&p) {
            let kind = kinds::kind(notebook, without_properties(&p.text));
            parts.retain(|part| {
                let whole = part.text.is_empty();
                let text = if whole { &p.text } else { &part.text };
                let last = part.name.rsplit(": ").next().unwrap_or("");
                // The sources at the end of a note.
                let is_sources = || !whole && is_index(&format!("{last}\n{text}"));
                part.marked
                    || whole && questions.contains_key(&p.page)
                    || worth::is_worth(kind, &part.name, without_properties(text)) && !is_sources()
            });
            if parts.len() > 1 {
                let prompts = prompts::prompts(db, notebook, &parts)?;
                parts.retain(|part| !prompts.contains(&part.name));
            }
            // Unless the note has nothing else, homework and learning goals aren't asked either.
            let has_text = |part: &Part| {
                let last = part.name.rsplit(": ").next().unwrap_or("");
                let is_beside = || around::is_beside(last, &part.text);
                part.marked || !(general::is_only_questions(&part.text) || is_beside())
            };
            if parts.iter().any(has_text) {
                parts.retain(has_text);
            }
        }
        split.push((p, parts, own));
    }
    let mut named: HashMap<String, usize> = HashMap::new();
    for part in split.iter().flat_map(|(_, parts, _)| parts) {
        *named.entry(part.name.clone()).or_default() += 1;
    }
    let mut cards = vec![];
    // Asked after the others, or they would give each other's answer away.
    let mut later = vec![];
    let mut done: HashSet<(i64, String)> = HashSet::new();
    // The last heading that said something, for slides called "Example" after it.
    let mut before_it: Option<String> = None;
    let says = |name: &&str| {
        !name.is_empty() && !general::is_general(name) && !only_words_of(name, &[LABELS, PLACES])
    };
    for (p, parts, own) in split {
        let title = heading(&p.text);
        let is_part = parts.iter().any(|part| part.name == title);
        let title = (is_note(&p) && !is_part).then_some(title.as_str());
        let title = title.filter(says);
        let of_file = title_of_file(notebook).filter(says);
        let files = &on_page[&p.page];
        let only = files.len() == 1;
        let mut asked = vec![];
        for q in questions.remove(&p.page).unwrap_or_default() {
            let best = files.iter().map(|text| shared(text, &q)).max();
            if only || best == Some(shared(&p.text, &q)) {
                asked.push(q);
            } else {
                questions.entry(p.page).or_default().push(q);
            }
        }
        let mut add = |seen: Option<&(DateTime<Utc>, i64)>, marked: bool, card: Card| {
            cards.push((order(seen, marked), seen.map(|s| s.0), card));
        };
        let card = |heading: String, topic: String, text: String, question| Card {
            notebook: notebook.into(),
            page: p.page,
            heading,
            subject: None,
            topic,
            text,
            image: p.image_path.clone(),
            in_pdf: p.in_pdf,
            question,
        };
        let has_own = !own.is_empty();
        for one in own {
            let topic = short(&one.topic());
            // The same card can be in the note twice.
            if topic.is_empty() || !done.insert((p.page, topic.to_lowercase())) {
                continue;
            }
            let question = Question {
                id: 0,
                page: p.page,
                question: topic.clone(),
                answer: one.back,
            };
            let seen = seen_of(p.page, &topic);
            let front = one.front.lines().map(str::trim).collect::<Vec<_>>();
            let new = card(front.join(" "), topic, String::new(), Some(question));
            if one.later {
                later.push((order(seen, false), seen.map(|s| s.0), new));
            } else {
                add(seen, false, new);
            }
        }
        // One part that is left of several has a text of its own.
        let whole = parts.len() == 1 && parts[0].text.is_empty();
        // The picture of a slide has only what isn't in its text.
        let text = if p.image_path.is_some() && !office::has_pictures(&p.text) {
            ""
        } else {
            p.text.as_str()
        };
        let bare = (p.in_pdf && p.image_path.is_none()).then(|| bare(&p, &printed));
        let text = bare.as_deref().unwrap_or(text);
        // The questions below some headings are cards of their own now.
        let left = (has_own && is_note(&p)).then(|| without_empty_headings(text));
        let text = left.as_deref().unwrap_or(text);
        if whole {
            // The question whose turn it is.
            asked.sort_by_key(|q| {
                let seen = seen_of(p.page, &short(&q.question));
                (order(seen, false), seen.map(|s| s.0), q.id)
            });
            asked.truncate(1);
        }
        let has_question = !asked.is_empty();
        for q in asked {
            let topic = short(&q.question);
            let text = match closest(&parts, &q) {
                Some(part) if !whole => format!("{}\n\n{}", part.name, part.text),
                _ => text.to_string(),
            };
            let seen = seen_of(p.page, &topic);
            let marked = whole && parts[0].marked;
            add(seen, marked, card(q.question.clone(), topic, text, Some(q)));
        }
        if whole && has_question {
            continue;
        }
        let mut before: HashMap<&str, usize> = HashMap::new();
        for part in &parts {
            let turn = before.entry(&part.name).or_default();
            *turn += 1;
            let topic = match part.name.as_str() {
                "" => format!("Page {}", p.page),
                name if *turn > 1 => format!("{name}, page {}, part {turn}", p.page),
                name if named[name] > 1 => format!("{name}, page {}", p.page),
                name => name.to_string(),
            };
            let topic = short(&topic);
            // The PDF can be made from the note, with the same headings.
            if !only && !done.insert((p.page, topic.to_lowercase())) {
                continue;
            }
            let (seen, text) = if whole && only && !has_own {
                (by_page.get(&p.page), text)
            } else if whole {
                (seen_of(p.page, &topic), text)
            } else {
                (seen_of(p.page, &topic), part.text.as_str())
            };
            let last = before_it.as_deref();
            let subject = match is_note(&p) {
                true => {
                    let tells = |name: &&str| !is_numbered_work(name);
                    let told = title.filter(tells).or(of_file.filter(tells));
                    told.or(last).or(title).or(of_file)
                }
                false => last.or(opening.as_deref().filter(says)).or(of_file),
            };
            let subject = subject.filter(|_| general::is_general(&part.name));
            let subject = subject.map(|s| without_continued(s.trim_end_matches(':')).to_string());
            if p.image_path.is_none() && says(&part.name.as_str()) {
                before_it = Some(part.name.clone());
            }
            let card = Card {
                subject,
                ..card(part.name.clone(), topic, text.to_string(), None)
            };
            add(seen, part.marked, card);
        }
    }
    cards.sort_by_key(|(order, when, card)| (*order, *when, card.page));
    later.sort_by_key(|(order, when, card): &Turn| (*order, *when, card.page));
    let now = cards.len();
    cards.extend(later);
    let cards = apart(cards, now);
    Ok(cards)
}

/// Slides often have one title for many pages: "Feedback and Control". Each title is asked once before
/// any comes again, or a round would be one question five times. What is left for a round keeps the order
/// of the lecture, and the cards from `later` on stay last.
fn apart(cards: Vec<Turn>, later: usize) -> Vec<Turn> {
    let mut cards: Vec<(usize, Turn)> = cards.into_iter().enumerate().collect();
    cards.sort_by_key(|(at, (order, when, _))| (*order, *when, *at));
    let mut before: HashMap<(u8, String, Option<String>), usize> = HashMap::new();
    let mut apart: Vec<(u8, usize, usize, Turn)> = vec![];
    for (place, (at, turn)) in cards.into_iter().enumerate() {
        let (order, _, card) = &turn;
        let order = *order;
        let words: Vec<&str> = card.heading.split_whitespace().collect();
        let title = words.join(" ").to_lowercase();
        // A page without a title is asked by its number.
        let count = match title.as_str() {
            "" => 0,
            _ => {
                let seen = before.entry((order, title, card.subject.clone()));
                let seen = seen.or_default();
                *seen += 1;
                *seen - 1
            }
        };
        let is_later = at >= later && turn.1.is_none();
        let count = if is_later { usize::MAX } else { count };
        apart.push((order, count, place, turn));
    }
    apart.sort_by_key(|(order, count, place, _)| (*order, *count, *place));
    let first = ROUND.min(apart.len());
    apart[..first].sort_by_key(|(_, _, place, _)| *place);
    apart.into_iter().map(|(.., turn)| turn).collect()
}

/// How sure the student is of what they marked in a typed note, from its scores, oldest first. The
/// score of another part says nothing about that. Something marked without a score isn't known yet.
pub fn sure_of_marked(notebook: &str, note: &str, scores: &[(&str, i64)]) -> Option<i64> {
    let (cards, text) = if has_slides(notebook) {
        (vec![], note.to_string())
    } else {
        written::cards(note)
    };
    let file = title_of_file(notebook).filter(|_| !has_slides(notebook));
    let parts = parts::parts(&text, file);
    let last = scores.last().map(|(_, sure)| *sure);
    let cards: HashSet<String> = cards
        .iter()
        .map(|c| short(&c.topic()).to_lowercase())
        .collect();
    let names: Vec<(String, bool)> = parts
        .iter()
        .map(|p| (p.name.to_lowercase(), p.marked))
        .collect();
    let mut marked: HashMap<&str, Option<i64>> = names
        .iter()
        .filter(|(_, marked)| *marked)
        .map(|(name, _)| (name.as_str(), None))
        .collect();
    if marked.is_empty() {
        return last;
    }
    for (topic, sure) in scores {
        let topic = topic.to_lowercase();
        // "Steps, page 1" when more than one part has that name.
        let is_name = |name: &str| {
            let rest = topic.strip_prefix(name);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(", page "))
        };
        if let Some((_, last)) = marked.iter_mut().find(|(name, _)| is_name(name)) {
            *last = Some(*sure);
        } else if !cards.contains(&topic) && !names.iter().any(|(name, _)| is_name(name)) {
            marked.values_mut().for_each(|last| *last = Some(*sure));
        }
    }
    let least = marked.values().flatten().min().copied();
    let is_open = marked.values().any(Option::is_none);
    least.filter(|sure| !is_open || *sure < SOLID)
}

/// The name of a note's file, when it says what the note is about: not "Lecture 5" or a date.
fn title_of_file(notebook: &str) -> Option<&str> {
    let name = lessons::without_id(notebook.rsplit('/').next()?);
    let name = match name.rsplit_once('.') {
        Some((title, _)) if office::is_office(Path::new(name)) => title,
        _ => name,
    };
    let words = letters(name, char::is_alphabetic) >= 2;
    (words && !only_words_of(name, &[LABELS, PLACES, NO_NAMES])).then_some(name)
}

fn has_slides(notebook: &str) -> bool {
    let end = Path::new(notebook).extension();
    end.is_some_and(|end| end.eq_ignore_ascii_case("pptx") || end.eq_ignore_ascii_case("odp"))
}

/// Did the student type this page?
fn is_note(p: &PageText) -> bool {
    !p.in_pdf && p.image_path.is_none()
}

/// A typed note with nothing in it to look at again: tasks, links, a page that shows other notes, or
/// a template.
pub fn is_only_tasks(notebook: &str, note: &str) -> bool {
    let body = without_properties(note);
    !is_flagged(note)
        && (worth::is_only_tasks(kinds::kind(notebook, body), body)
            || templates::is_template(notebook, note))
        && written::cards(note).0.is_empty()
}

/// Is there more in what is left of a note with flashcards than titles and tags?
fn says_more(text: &str) -> bool {
    let is_title = |l: &str| l.trim_start().starts_with('#') || only_markup(l);
    let lines = without_properties(text).lines().filter(|l| !is_title(l));
    let left: usize = lines.map(|l| letters(l, char::is_alphanumeric)).sum();
    left >= ALMOST_EMPTY
}

/// How many lines at the top of a page can belong to its header.
const HEADER: usize = 3;
/// With fewer pages, a line that is on all of them can be a title that goes on.
const FEWEST_PAGES: usize = 3;
/// "Enzymes 1" and "Enzymes 2" are two slides. "AIDS and the immune system 1" is the name of a text.
const FEWEST_WORDS: usize = 3;

/// The lines at the top of a page, with the number of the page as how far it is from ours: a book
/// can begin at 235. And as it is: "Biology, Fall 2026" has the same number on every page.
///
/// The lines that are `known` to be on every page don't count, so that a longer header is found too.
fn top_lines<'a>(
    p: &'a PageText,
    known: &HashSet<String>,
) -> impl Iterator<Item = (&'a str, Vec<String>)> {
    let mut left = HEADER;
    let mut lines = vec![];
    for line in p.text.lines() {
        let long = line.chars().filter(|c| c.is_alphanumeric()).count();
        // Large signs of formulas can be in front of everything else.
        if long == 0 || long < 3 && line.trim().parse::<i64>().is_err() {
            continue;
        }
        let ways = or_number(line, p.page);
        if !ways.iter().any(|way| known.contains(way)) {
            left -= 1;
        }
        lines.push((line, ways));
        if left == 0 {
            break;
        }
    }
    lines.into_iter()
}

/// The same for the last lines, with where they are. Slides have the course and their number there.
fn last_lines(p: &PageText) -> impl Iterator<Item = (usize, Vec<String>)> {
    let lines: Vec<&str> = p.text.lines().collect();
    let lines = lines.into_iter().enumerate().rev();
    let lines = lines.filter(|(_, l)| !l.trim().is_empty()).take(HEADER);
    lines.map(|(at, line)| (at, or_number(line, p.page)))
}

fn or_number(line: &str, page: i64) -> Vec<String> {
    match line.trim().parse::<i64>() {
        // A number alone is the one of the page, or nothing that stands on others too.
        Ok(n) => vec![format!("#{}", n - page)],
        Err(_) => ways(line, page),
    }
}

fn ways(line: &str, page: i64) -> Vec<String> {
    let without_number = move |line: &str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let last = words.len().saturating_sub(1);
        // In "Page 3 of 9" it's the first one.
        let is_ours = words.iter().any(|w| w.parse() == Ok(page));
        let words = words
            .iter()
            .enumerate()
            .map(|(i, w)| match w.parse::<i64>() {
                Ok(n) if n == page => "#0".to_string(),
                Ok(n) if !is_ours && last > 0 && (i == 0 || i == last) => format!("#{}", n - page),
                // "17-3" is page 3 of lecture 17, and "3/40" one of 40.
                _ if !is_ours && (i == 0 || i == last) => in_two(w, page),
                _ => w.to_string(),
            });
        words.collect::<Vec<_>>().join(" ").to_lowercase()
    };
    let mut ways = vec![without_number(line), line.trim().to_lowercase()];
    ways.extend(counted(line, page));
    ways
}

/// Stands for the number of a page that is anywhere in a line.
const COUNTED: char = '\u{1}';
/// Lines with more numbers than this are no headers.
const MOST_NUMBERS: usize = 4;

/// "4 Modes 53" has the number of the chapter and of the page, and "page 285 — #291" has two of the
/// page. Nobody knows which is which, so these are all the ways to take them.
fn counted(line: &str, page: i64) -> Vec<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |word: &str| word.trim_start_matches('#').parse::<i64>().ok();
    let numbers: Vec<usize> = (0..words.len())
        .filter(|i| number(words[*i]).is_some())
        .collect();
    let has_name = words.iter().any(|w| w.chars().all(char::is_alphabetic));
    if !has_name || numbers.len() > MOST_NUMBERS {
        return vec![];
    }
    let taken = (1..1_usize << numbers.len()).map(|these| {
        let word = |(i, w): (usize, &&str)| {
            let at = numbers.iter().position(|n| *n == i);
            match number(w).filter(|_| at.is_some_and(|at| these >> at & 1 == 1)) {
                Some(n) => format!("{COUNTED}{}", n - page),
                None => w.to_lowercase(),
            }
        };
        let words: Vec<String> = words.iter().enumerate().map(word).collect();
        words.join(" ")
    });
    taken.collect()
}

/// "17-#0" for "17-3", and "#0/40" for "3/40", on page 3.
fn in_two(word: &str, page: i64) -> String {
    let (one, sign, two) = match (word.split_once('/'), word.split_once('-')) {
        (Some((one, two)), _) => (one, '/', two),
        (_, Some((one, two))) => (one, '-', two),
        _ => return word.to_string(),
    };
    match (one.parse::<i64>(), two.parse::<i64>()) {
        (Ok(n), Ok(all)) if sign == '/' && n == page && all >= n => format!("#0/{two}"),
        (Ok(_), Ok(n)) if sign == '-' && n == page => format!("{one}-#0"),
        _ => word.to_string(),
    }
}

/// Slides that come line by line are a page for every step in the PDF, and some teachers copy a slide and
/// add a line. These are the pages that the next one has everything of.
fn built_up(pages: &[PageText], are_slides: bool) -> HashSet<i64> {
    let typed =
        |p: &PageText| (p.in_pdf || are_slides) && p.image_path.is_none() && !is_flagged(&p.text);
    let lines = |p: &PageText| -> Vec<String> {
        let lines = p.text.lines().map(|l| l.trim().to_string());
        lines.filter(|l| !l.is_empty()).collect()
    };
    let steps = pages.windows(2).filter(|two| {
        let (one, next) = (&two[0], &two[1]);
        if one.page + 1 != next.page || !typed(one) || !typed(next) {
            return false;
        }
        let (one, all) = (lines(one), lines(next));
        // Each line of the one, with the number of the page in it changed.
        let mut left = all.iter();
        let is_in = one.iter().all(|line| left.any(|l| same_line(line, l)));
        is_in && (all.len() > one.len() || one.len() >= 3)
    });
    steps.map(|two| two[0].page).collect()
}

/// Are these the same, or the same with the next number ("5 / 20" and "6 / 20")?
fn same_line(one: &str, next: &str) -> bool {
    let number = |word: &str| word.parse::<u32>().ok();
    let follows =
        |(a, b): (&str, &str)| a == b || number(a).is_some_and(|a| number(b) == a.checked_add(1));
    let words = |line: &str| line.split_whitespace().count();
    one == next
        || words(one) == words(next)
            && one
                .split_whitespace()
                .zip(next.split_whitespace())
                .all(follows)
}

/// What is printed at the top and at the bottom of nearly every page.
struct Printed {
    above: HashSet<String>,
    below: HashSet<String>,
    /// How far the numbers in a book are from ours. It begins at 51, or somewhere else in the middle.
    from: Option<i64>,
}

/// Is this a header that isn't the same on many pages? "54 4.1 Growth of the series" is only on two.
/// Of others, a part is missing: "MIT - 16.20" without "Fall 2002" on one of the pages.
fn is_header(line: &str, page: i64, printed: &Printed) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |word: Option<&&str>| word.and_then(|w| w.parse::<i64>().ok());
    let has_number = printed.from.is_some_and(|from| {
        let is_it = |word| number(word) == Some(page + from);
        words.len() > 1 && (is_it(words.first()) || is_it(words.last()))
    });
    let start = format!("{} ", words.join(" ").to_lowercase());
    has_number
        || words.len() >= FEWEST_WORDS && printed.above.iter().any(|all| all.starts_with(&start))
}

/// Is the first number that isn't ours the same way from it on most pages?
fn numbers_from(pages: &[PageText]) -> Option<i64> {
    let mut times: HashMap<i64, usize> = HashMap::new();
    for p in pages {
        let Some((line, _)) = top_lines(p, &HashSet::new()).next() else {
            continue;
        };
        let words: Vec<&str> = line.split_whitespace().collect();
        let of = |word: Option<&&str>| word.and_then(|w| w.parse::<i64>().ok());
        let from: HashSet<i64> = [of(words.first()), of(words.last())]
            .into_iter()
            .flatten()
            .map(|n| n - p.page)
            .collect();
        for far in from.into_iter().filter(|far| *far >= FAR) {
            *times.entry(far).or_default() += 1;
        }
    }
    let least = (FEWEST_PAGES + 1).max(pages.len() * 2 / 3);
    let most = times.into_iter().max_by_key(|(_, times)| *times);
    most.filter(|(_, times)| *times >= least)
        .map(|(far, _)| far)
}
/// Less far, "1 Cells" and "2 Plants" can be the titles of slides.
const FAR: i64 = 10;

fn lines_above(p: &PageText, known: &HashSet<String>) -> HashSet<String> {
    top_lines(p, known).flat_map(|(_, line)| line).collect()
}

fn on_every_page(pages: &[PageText]) -> Printed {
    let first = on_most(pages, |p| lines_above(p, &HashSet::new()));
    // Some headers are longer than that.
    let mut above = on_most(pages, |p| lines_above(p, &first));
    above.extend(first);
    let below = |p: &PageText| last_lines(p).flat_map(|(_, line)| line).collect();
    Printed {
        above,
        below: on_most(pages, below),
        from: numbers_from(pages),
    }
}

/// The lines of nearly every page, such as the course and the teacher, or of nearly every other one:
/// books have their title on the left and the chapter on the right.
fn on_most(pages: &[PageText], lines: impl Fn(&PageText) -> HashSet<String>) -> HashSet<String> {
    let mut all = HashSet::new();
    let sides = [|_: i64| true, |page| page % 2 == 0, |page| page % 2 == 1];
    for is_side in sides {
        let mut times: HashMap<String, usize> = HashMap::new();
        let side = || pages.iter().filter(|p| is_side(p.page));
        for p in side() {
            for line in lines(p).into_iter().filter(|l| !l.is_empty()) {
                *times.entry(line).or_default() += 1;
            }
        }
        let count = side().count();
        let least = FEWEST_PAGES.max(count * 2 / 3);
        let is_printed = |(line, times): &(String, usize)| {
            // The name of a chapter with the number of the page: it changes with the chapter.
            let is_numbered = line.starts_with('#') || line.contains(" #");
            let words = line.split(' ').count();
            let is_name = is_numbered && (words > FEWEST_WORDS || words == 1);
            // Its number moves with the page, so it is no title that comes twice.
            let is_counted = line.contains(COUNTED) && words >= 5 && *times > FEWEST_PAGES;
            *times >= least
                || is_counted
                || is_name && (*times > FEWEST_PAGES || words > 1 && *times == 2 && count == 2)
        };
        all.extend(times.into_iter().filter(is_printed).map(|t| t.0));
    }
    all
}

/// A page without the lines at its top and its bottom that are on every other page too.
fn without_header(p: &PageText, printed: &Printed) -> String {
    let header: Vec<&str> = top_lines(p, &printed.above)
        .enumerate()
        .filter(|(i, (line, ways))| {
            ways.iter().any(|line| printed.above.contains(line))
                || *i == 0 && is_header(line, p.page, printed)
        })
        .map(|(_, (line, _))| line)
        .collect();
    let footer: Vec<usize> = last_lines(p)
        .filter(|(_, ways)| ways.iter().any(|line| printed.below.contains(line)))
        .map(|(at, _)| at)
        .collect();
    let lines = p.text.lines().enumerate();
    let is_sign = |l: &str| p.in_pdf && !l.contains(|c: char| c.is_alphanumeric() && !is_mark(c));
    // Nor what can't be read at all.
    let lines = lines
        .skip_while(|(_, l)| is_sign(l))
        .filter(|(_, l)| l.trim() != "\u{fffd}" && !(p.in_pdf && is_unreadable(l)));
    // Some PDFs print the line at the bottom before the rest of the page, and on a first page the one
    // at the top can stand below the school and the course.
    let is_footer = |line: &str| {
        let ways = ways(line, p.page);
        let counts = |way: &&String| way.contains([COUNTED, '#']) && way.contains(' ');
        ways.iter()
            .filter(counts)
            .any(|way| printed.below.contains(way) || printed.above.contains(way))
    };
    let own = lines.filter(|(at, l)| {
        !header.contains(l) && !footer.contains(at) && !(p.in_pdf && is_footer(l))
    });
    own.map(|(_, l)| l).collect::<Vec<_>>().join("\n")
}

/// The signs of an accent without its letter.
fn is_mark(c: char) -> bool {
    ('\u{2c6}'..='\u{2df}').contains(&c)
}

/// "˘ˇˆ˙ˆ": some PDFs don't say which letters their signs stand for.
fn is_unreadable(line: &str) -> bool {
    line.chars().filter(|c| is_mark(*c)).count() >= 2
        && line
            .chars()
            .all(|c| is_mark(c) || c.is_whitespace() || c.is_ascii_punctuation() || c == '˜')
}

/// A note without the headings that have nothing below them.
fn without_empty_headings(text: &str) -> String {
    let level = |line: &str| {
        let line = parts::of_point(line);
        let signs = line.len() - line.trim_start_matches('#').len();
        ((1..=6).contains(&signs) && line[signs..].starts_with(' ')).then_some(signs)
    };
    let mut kept: Vec<&str> = vec![];
    // How deep the heading is that comes next. The end of the note is like the highest one.
    let mut next = Some(0);
    let mut in_code = false;
    for line in text.lines().rev() {
        in_code ^= line.trim_start().starts_with("```");
        if line.trim().is_empty() {
            kept.push(line);
            continue;
        }
        let own = level(line).filter(|_| !in_code);
        if own.is_some_and(|own| next.is_some_and(|next| next <= own)) {
            continue;
        }
        next = own;
        kept.push(line);
    }
    kept.reverse();
    kept.join("\n").trim().to_string()
}

/// A page of a PDF without the lines at its top and its bottom that are on every page, and without its number.
fn bare(p: &PageText, printed: &Printed) -> String {
    let text = without_header(p, printed);
    let text = text.trim();
    let (before, last) = text.rsplit_once('\n').unwrap_or(("", text));
    let words = last.split(|c: char| c.is_whitespace() || "/–—-|.".contains(c));
    let words: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
    let is_word = |w: &str| ["page", "of"].contains(&w.to_lowercase().as_str());
    let is_number = words.len() <= 4
        && words.iter().any(|w| w.parse() == Ok(p.page))
        && words
            .iter()
            .all(|w| is_word(w) || w.bytes().all(|b| b.is_ascii_digit()))
        // "2" can also be the end of a sum: then it stands right below the rest.
        && (before.ends_with('\n') || words.iter().any(|w| is_word(w)));
    // The one of this page is gone already when it was on all others.
    let is_gone = printed.below.iter().any(|line| line.contains('#'));
    let own = if is_number && !is_gone {
        before.trim_end()
    } else {
        text
    };
    // PowerPoint prints the date on every handout.
    let own = match own.rsplit_once("\n\n") {
        Some((before, last)) if is_print_date(last) => before.trim_end(),
        _ => own,
    };
    let own = if own.is_empty() { &p.text } else { own };
    wrapped::title_in_one(own)
}

/// "1/1/2027", "January 1, 2027" and "01.01.27, 3:45 PM" are the day something was printed.
fn is_print_date(line: &str) -> bool {
    let small = line.trim().to_lowercase();
    let day = small.trim_end_matches([' ', 'a', 'p', 'm']);
    let in_numbers = |word: &str| {
        let word = word.trim_end_matches(',');
        let parts: Vec<&str> = word.split(['/', '.', '-']).collect();
        let is_part =
            |p: &&str| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
        parts.len() == 3 && parts.iter().all(is_part)
    };
    let mut words = day.split_whitespace();
    let has_year = words.clone().any(|w| {
        let w = w.trim_end_matches(',');
        w.len() == 4 && w.starts_with("20") && w.bytes().all(|b| b.is_ascii_digit())
    });
    let has_month = day.contains(char::is_alphabetic) && has_year;
    (words.next().is_some_and(in_numbers) || has_month)
        && day.chars().count() <= 40
        && only_words_of(day, &[LABELS])
}

/// The first line of a page that isn't on every other page too.
fn own_heading(p: &PageText, printed: &Printed) -> String {
    let own = without_header(p, printed);
    // What stands above the title of a page, unless there is nothing else.
    let own = match around::below_course(&own) {
        below if p.in_pdf && !heading(below).is_empty() => below.to_string(),
        _ => own,
    };
    let own = match p.in_pdf && p.image_path.is_none() {
        true => heading(&wrapped::title_in_one(&own)),
        false => heading(&own),
    };
    if own.is_empty() {
        heading(&p.text)
    } else {
        own
    }
}

/// The part of a note a question is about: the one that shares most words with it and its answer.
fn closest<'a>(parts: &'a [Part], q: &Question) -> Option<&'a Part> {
    let shared = |p: &Part| shared(&format!("{} {}", p.name, p.text), q);
    // The first one wins when several share as many.
    let best = parts.iter().rev().max_by_key(|p| shared(p))?;
    (shared(best) > 0).then_some(best)
}

/// How many words of a question and its answer are in this text.
fn shared(text: &str, q: &Question) -> usize {
    let words = |text: &str| -> HashSet<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() > 3)
            .map(str::to_lowercase)
            .collect()
    };
    let wanted = words(&format!("{} {}", q.question, q.answer));
    wanted.intersection(&words(text)).count()
}

/// The names of a page that only says where something stands.
const CONTENTS: [&str; 9] = [
    "contents",
    "table of contents",
    "inhaltsverzeichnis",
    "table des matières",
    "índice",
    "indice",
    "sommaire",
    "sumário",
    "inhoudsopgave",
];
const SOURCES: [&str; 22] = [
    "references",
    "bibliography",
    "works cited",
    "literaturverzeichnis",
    "bibliographie",
    "bibliografía",
    "bibliografia",
    "quellen",
    "quellenverzeichnis",
    "sources",
    "références",
    "referencias",
    "fuentes",
    "fonti",
    "referências",
    "bronnen",
    "literatur",
    "literaturhinweise",
    "literaturempfehlungen",
    "further reading",
    "références bibliographiques",
    "referencias bibliográficas",
];

/// Is this page a table of contents, or the sources at the end?
fn is_index(text: &str) -> bool {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let Some((title, rest)) = lines.split_first() else {
        return false;
    };
    let title = title.trim_matches(|c: char| !c.is_alphabetic());
    let title = title.to_lowercase();
    // "Osmosis ........ 12"
    let leads_on = |l: &&&str| {
        let before = l.trim_end_matches(|c: char| c.is_ascii_digit());
        before.len() < l.len() && before.trim_end().ends_with(['.', '…', '·'])
    };
    // "Smith, J. (2020)". A lecture about references in a program has none.
    let has_year = |l: &&&str| {
        let mut numbers = l.split(|c: char| !c.is_ascii_digit());
        numbers.any(|n| n.len() == 4 && (n.starts_with("19") || n.starts_with("20")))
            || ["http", " ed.", " edition", "et al", "ISBN", "doi", "pp. "]
                .iter()
                .any(|sign| l.contains(sign))
    };
    // "2.1 The Axiomatic Method 23", without dots between the name and the page.
    let chapter = |l: &&str| {
        let mut words = l.split_whitespace();
        let (number, page) = (words.next()?, words.next_back()?.parse::<u32>().ok()?);
        let is_number = number.contains('.') && number.split('.').all(|n| n.parse::<u32>().is_ok());
        (is_number && words.any(|w| w.contains(char::is_alphabetic))).then_some(page)
    };
    let chapters: Vec<u32> = lines.iter().filter_map(chapter).collect();
    let dotted = lines.iter().filter(leads_on).count();
    let dated = rest.iter().filter(has_year).count();
    CONTENTS.contains(&title.as_str())
        || (SOURCES.contains(&title.as_str())
            && (dated * 3 >= rest.len().max(1) || dated >= 4 && dated * 6 >= rest.len()))
        || (dotted >= 4 && dotted * 2 > lines.len())
        || (chapters.len() >= 5 && chapters.len() * 2 > lines.len() && chapters.is_sorted())
}

/// How many letters a text has. One sign of Chinese, Japanese or Korean says as much as a few:
/// "细胞" and "세포" are whole words.
pub fn letters(text: &str, is_letter: fn(char) -> bool) -> usize {
    let signs = [
        '\u{3041}'..='\u{30ff}',
        '\u{3400}'..='\u{9fff}',
        '\u{ac00}'..='\u{d7a3}',
    ];
    let weight = |c| {
        if signs.iter().any(|s| s.contains(&c)) {
            2
        } else {
            1
        }
    };
    text.chars().filter(|c| is_letter(*c)).map(weight).sum()
}

/// How soon a page should be practised, when it last was, and the page.
type Turn = (u8, Option<DateTime<Utc>>, Card);

/// What a score is saved under is never longer than this.
fn short(topic: &str) -> String {
    let short: String = topic.trim().chars().take(120).collect();
    // The cut can be right behind a word, and a score is saved without the space.
    short.trim_end().to_string()
}

/// The most questions an AI app can save in one go, and the longest question and answer.
pub const MOST_QUESTIONS: usize = 20;
const LONGEST_QUESTION: usize = 300;
const LONGEST_ANSWER: usize = 1_500;

impl Db {
    fn questions(&self, notebook: &str) -> Result<Vec<Question>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, page, question, answer FROM questions WHERE notebook = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([notebook], |r| {
            Ok(Question {
                id: r.get(0)?,
                page: r.get(1)?,
                question: r.get(2)?,
                answer: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Keep a question about a page. The same question again gets the new answer. `Err` says what
    /// is wrong with it.
    pub fn save_question(
        &self,
        notebook: &str,
        page: i64,
        question: &str,
        answer: &str,
    ) -> Result<Result<(), String>> {
        let (question, answer) = (question.trim(), answer.trim());
        if question.is_empty() || answer.is_empty() {
            return Ok(Err("A question needs its text and an answer.".into()));
        }
        if question.chars().count() > LONGEST_QUESTION || answer.chars().count() > LONGEST_ANSWER {
            return Ok(Err(format!(
                "Keep questions under {LONGEST_QUESTION} letters and answers under {LONGEST_ANSWER}."
            )));
        }
        if self.read_pages(notebook, page, page)?.is_empty() {
            return Ok(Err(self.no_page(notebook, page)?));
        }
        self.conn.execute(
            "INSERT INTO questions (notebook, page, question, answer, at) VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT (notebook, page, question) DO UPDATE SET answer = excluded.answer",
            rusqlite::params![notebook, page, question, answer, Utc::now().to_rfc3339()],
        )?;
        Ok(Ok(()))
    }

    /// A page is scored under its first line, which changes when its handwriting is read better or
    /// the student rewrites it. Its earlier scores move along, or they would stay shaky forever.
    /// The other parts of a long note keep theirs.
    fn rename_page_scores(&self, notebook: &str, page: i64, topic: &str) -> Result<()> {
        let asked: Vec<String> = self
            .questions(notebook)?
            .iter()
            .filter(|q| q.page == page)
            .map(|q| short(&q.question).to_lowercase())
            .collect();
        let now: HashSet<String> = deck(self, notebook)?
            .into_iter()
            .filter(|(.., card)| card.page == page)
            .map(|(.., card)| card.topic.to_lowercase())
            .collect();
        if asked.contains(&topic.to_lowercase()) {
            return Ok(());
        }
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT topic FROM recalls WHERE app = 'eru' AND notebook = ?1 AND page = ?2",
        )?;
        let before: Vec<String> = stmt
            .query_map(rusqlite::params![notebook, page], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for old in before.iter().filter(|t| {
            let t = t.to_lowercase();
            !asked.contains(&t) && !now.contains(&t)
        }) {
            self.conn.execute(
                "UPDATE recalls SET topic = ?4
                 WHERE app = 'eru' AND notebook = ?1 AND page = ?2 AND topic = ?3",
                rusqlite::params![notebook, page, old, topic],
            )?;
        }
        Ok(())
    }

    pub fn delete_question(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM questions WHERE id = ?1", [id])?;
        Ok(())
    }
}

/// Save how a round went. It also counts as a review of the notebook.
pub fn save(db: &Db, notebook: &str, page: i64, topic: &str, answer: Answer) -> Result<()> {
    score(db, notebook, page, topic, answer)?;
    db.mark_reviewed(notebook, Utc::now())
}

/// Save how one page went. A test asks too little about a notebook to count as reviewing it.
pub fn score(db: &Db, notebook: &str, page: i64, topic: &str, answer: Answer) -> Result<()> {
    let topic = topic.trim();
    if topic.is_empty() || db.read_pages(notebook, page, page)?.is_empty() {
        bail!("This page isn't in your notes any more.");
    }
    db.rename_page_scores(notebook, page, &short(topic))?;
    db.save_recall(&Recall {
        at: Utc::now(),
        app: "eru".into(),
        notebook: notebook.into(),
        page: Some(page),
        topic: short(topic),
        confidence: answer.confidence(),
        note: String::new(),
    })
}

/// Is this what a score is saved under for a heading that many notes have, like "Results, page 3"?
pub fn is_general(topic: &str) -> bool {
    let heading = topic.split(", page ").next().unwrap_or(topic);
    general::is_general(heading)
}

/// A page without the title it begins with, which the card shows already.
pub fn below_title<'a>(page: &'a str, title: &str) -> &'a str {
    let words = |line: &str| -> String {
        let letters = line.chars().filter(|c| c.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    let start = page.trim_start();
    let (first, rest) = start.split_once('\n').unwrap_or((start, ""));
    let title = words(title);
    if !title.is_empty() && words(first) == title && letters(rest, char::is_alphanumeric) > 0 {
        rest.trim_start_matches(['\r', '\n'])
    } else {
        page
    }
}

/// The title of a page, unless these words of it have that too.
pub fn title_beside(page: &str, words: &str) -> Option<String> {
    let title = heading(page);
    let letters = lessons::only_letters(&title);
    let says = !letters.is_empty()
        && !general::is_general(&title)
        && !only_words_of(&title, &[LABELS, PLACES]);
    (says && !lessons::only_letters(words).contains(&letters)).then_some(title)
}

/// What a page says it is about.
pub fn title_of(page: &str) -> String {
    heading(page)
}

/// The first line that says something, without Markdown, HTML and LaTeX around it.
fn heading(text: &str) -> String {
    // The reader's doubts, and where a cell of its tables ends.
    let text = apps::without_app_marks(without_properties(text)).replace("[?]", "");
    let text = text.replace("</td><td>", " · ").replace("</th><th>", " · ");
    let text = shown::named_signs(&text);
    let says = |raw: &str| {
        let raw = explained(raw).unwrap_or(raw);
        // The rest of a cell in a table would run into its first line.
        let first = raw.split_once("<br>").filter(|_| raw.starts_with('|'));
        let first = first.map(|(first, _)| format!("{first} |"));
        let raw = first.as_deref().unwrap_or(raw);
        let line = shown_line(&raw.replace("&=", "="));
        // A title can be "pH".
        let least = if raw.starts_with('#') { 2 } else { 3 };
        let long = letters(&line, char::is_alphabetic) >= least;
        let is_mark = raw.starts_with("```")
            || ["\\begin{", "\\end{"]
                .iter()
                .any(|m| raw.trim().starts_with(m));
        (long && !is_mark && !only_words_of(&line, &[LABELS])).then_some(line)
    };
    let written = || {
        parts::marked_up(&text)
            .filter(|(raw, code)| !code && !only_markup(raw) && drawing(raw).is_none())
            .filter_map(|(raw, _)| says(raw))
    };
    // "Lecture 5" is no topic, if there is anything else.
    // Nor are the sheets someone got there: "Handouts: practice exams".
    let hands_out = |line: &str| line.starts_with("Handouts: ") || line.starts_with("Handout: ");
    let line = written()
        .find(|line| !only_words_of(line, &[LABELS, PLACES]) && !hands_out(line))
        .or_else(|| written().next())
        .or_else(|| text.lines().filter_map(drawing).find_map(says))
        .or_else(|| text.lines().find_map(says))
        .unwrap_or_default();
    cut(&line)
}

/// Words in front of a line that aren't what it is about.
const LABEL_WORDS: [&str; 10] = [
    "note",
    "nb",
    "important",
    "remember",
    "tip",
    "warning",
    "key point",
    "key idea",
    "definition",
    "def",
];

/// What a line explains: of "- **Osmosis**: water moves to the salt" only "Osmosis". The rest is what
/// the student has to remember.
fn explained(line: &str) -> Option<&str> {
    let line = line.trim();
    let start = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let start = start.trim_start_matches(['-', '+', '.', ')', '•', ' ']);
    let start = start.strip_prefix("* ").unwrap_or(start).trim_start();
    ["**", "=="].iter().find_map(|mark| {
        let (name, rest) = start.strip_prefix(mark)?.split_once(mark)?;
        let whole = name.trim_end().len();
        let colon = name.trim_end().strip_suffix(':');
        let rest = rest.trim_start();
        let signs = [":", "- ", "– ", "— ", "= "];
        let explains = signs.iter().any(|sign| rest.starts_with(sign));
        let has_more = rest.chars().filter(|c| c.is_alphabetic()).count() > 2;
        let name = colon.unwrap_or(name);
        // "**Note:** see the book"
        let says = !general::is_general(name) && !LABEL_WORDS.contains(&&*name.to_lowercase());
        (has_more && says && (explains || name.len() < whole)).then_some(name)
    })
}

/// What the reader says about a drawing: "![A cell]" or "[Diagram: a cell]". The student drew it,
/// but didn't write that.
fn drawing(line: &str) -> Option<&str> {
    let line = line.trim();
    let inside = line.strip_prefix("![").filter(|l| !l.starts_with('['));
    let named = || line.strip_prefix('[').filter(|l| l.starts_with("Diagram"));
    let inside = inside.or_else(named)?;
    let inside = inside.strip_suffix(']').unwrap_or(inside);
    // A picture with a file is one of a typed note.
    (!inside.contains("](")).then_some(inside)
}

/// A line of only tags, `[toc]`, or one comment. A title that merely contains one of those stays.
fn only_markup(line: &str) -> bool {
    let line = line.trim();
    if line.eq_ignore_ascii_case("[toc]") {
        return true;
    }
    if line.starts_with("<!--") && line.ends_with("-->") {
        return true;
    }
    if line.starts_with("%%") && line.ends_with("%%") && line.len() > 4 {
        return true;
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    !words.is_empty()
        && words.iter().all(|word| {
            let mut letters = word.chars();
            letters.next() == Some('#') && letters.next().is_some_and(char::is_alphabetic)
        })
}

/// One line, without the marks around it.
fn shown_line(raw: &str) -> String {
    let row = raw.trim().strip_prefix("| ");
    let row = row.and_then(|r| r.strip_suffix('|'));
    let cells = row.map(|r| r.split(" | ").map(str::trim).filter(|c| !c.is_empty()));
    let cells = cells.map(|c| c.collect::<Vec<_>>().join(" · "));
    let raw = without_id(cells.as_deref().unwrap_or(raw));
    let l = marks_off(&plain(&plain_line(raw.trim_end_matches(['\n', '\r']))));
    let l = slanted_off(&l);
    let around = |c: char| c.is_whitespace() || "#*_>-•=".contains(c);
    let line = l.trim_matches(around);
    // One formula is a heading without its "$". In "Energy $E$" they belong to a part.
    let inside = line.trim_matches('$');
    let whole = !inside.contains('$') && (line.starts_with('$') || !line.ends_with('$'));
    let line = if whole || line.matches('$').count() % 2 == 1 {
        inside
    } else {
        line
    };
    line.trim_matches(around).to_string()
}

/// A line without the name Obsidian gives a paragraph for links to it: "The cell cycle ^a1b2c3".
fn without_id(line: &str) -> &str {
    let is_id = |id: &str| {
        id.len() > 2
            && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    // Below a table or a list it stands on a line of its own.
    if line.trim().strip_prefix('^').is_some_and(is_id) {
        return "";
    }
    match line.trim_end().rsplit_once(" ^") {
        Some((before, id)) if is_id(id) => before,
        _ => line,
    }
}

/// A line without the stars or underscores around *words* that lean over, the lines through
/// ~~words~~, and the numbers of footnotes. In a formula they mean something else.
fn slanted_off(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for (i, text) in line.split('$').enumerate() {
        if i > 0 {
            out.push('$');
        }
        if i % 2 == 1 {
            out += text;
            continue;
        }
        let mut rest = text;
        while let Some(at) = rest.find(['*', '_', '~', '[']) {
            out += &rest[..at];
            rest = &rest[at..];
            let note = rest.strip_prefix("[^").and_then(|r| r.split_once(']'));
            if let Some((_, after)) = note.filter(|(name, _)| {
                !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '-')
            }) {
                rest = after;
                continue;
            }
            let mark = ["~~", "*", "_"].into_iter().find(|m| rest.starts_with(m));
            // "∫_0^1 x and lim_(x→0)" are formulas.
            let sum = rest.starts_with('_') && out.ends_with(['∫', '∮', '∑', '∏']);
            let starts = !out.ends_with(char::is_alphanumeric) && !sum;
            let found = mark.filter(|_| starts).and_then(|mark| {
                let (inside, after) = rest[mark.len()..].split_once(mark)?;
                let index = mark == "_" && after.starts_with('(');
                let ends = !after.starts_with(char::is_alphanumeric) && !index;
                let fits = !inside.is_empty() && inside.trim() == inside;
                (ends && fits).then_some((inside, after))
            });
            if let Some((inside, after)) = found {
                out += inside;
                rest = after;
            } else if let Some(after) = rest.strip_prefix("__") {
                // `__init__` in Python.
                out += "__";
                rest = after;
            } else {
                out += &rest[..1];
                rest = &rest[1..];
            }
        }
        out += rest;
    }
    out
}

/// The words of a date, a page number or a blank name.
const LABELS: &[&str] = &[
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "mon",
    "tue",
    "tues",
    "wed",
    "thu",
    "thur",
    "thurs",
    "fri",
    "sat",
    "sun",
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sep",
    "sept",
    "oct",
    "nov",
    "dec",
    "date",
    "name",
    "page",
    "of",
];
/// The words that say where in a course something is.
const PLACES: &[&str] = &[
    "lecture", "lec", "lesson", "week", "day", "class", "chapter", "unit", "module", "part",
    "section", "session", "seminar", "tutorial", "notes", "slides",
];
/// Names a note has before anyone gives it one.
const NO_NAMES: &[&str] = &[
    "untitled", "note", "new", "document", "notebook", "daily", "pdf", "docx", "pptx", "odt",
    "odp", "copy", "journal",
];

/// What students hand in, which often has only a number for a name.
const WORK: &[&str] = &[
    "report",
    "lab",
    "experiment",
    "practical",
    "assignment",
    "homework",
    "hw",
    "worksheet",
    "exercise",
    "exercises",
    "sheet",
    "problem",
    "set",
    "project",
    "quiz",
];

/// "Lab report 1" and "Homework 3" don't say what they are about.
fn is_numbered_work(name: &str) -> bool {
    name.contains(|c: char| c.is_ascii_digit()) && only_words_of(name, &[LABELS, PLACES, WORK])
}

/// Is a line only made of these words, numbers and signs?
fn only_words_of(line: &str, lists: &[&[&str]]) -> bool {
    if lists.contains(&LABELS) && abroad::is_date(line)
        || lists.contains(&PLACES) && abroad::is_place(line)
    {
        return true;
    }
    line.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty() && !word.chars().all(|c| c.is_ascii_digit()))
        .all(|word| {
            let word = word.to_lowercase();
            lists.iter().any(|words| words.contains(&word.as_str()))
        })
}

/// A line of a note as it reads: "**[[Krebs cycle|The cycle]]**" is "The cycle".
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find(['[', '!', '<', '*', '`']) {
        out += &rest[..at];
        rest = &rest[at..];
        // Pictures have a name, but it's not what the student wrote.
        let picture = rest.starts_with("![");
        let link = if picture { &rest[1..] } else { rest };
        if let Some((name, after)) = wiki_link(link).or_else(|| web_link(link)) {
            out += if picture { "" } else { name };
            rest = after;
        } else if let Some(after) = tag(rest) {
            rest = after;
        } else if let Some(after) = ["**", "`"].iter().find_map(|m| rest.strip_prefix(m)) {
            rest = after;
        } else {
            out += &rest[..1];
            rest = &rest[1..];
        }
    }
    out + rest
}

/// "[[note|name]]" or "[[note]]", and what comes behind it.
fn wiki_link(text: &str) -> Option<(&str, &str)> {
    let (link, after) = text.strip_prefix("[[")?.split_once("]]")?;
    Some((link.rsplit_once('|').map_or(link, |(_, name)| name), after))
}

/// "[name](https://…)". In maths, "f[x](y)" isn't one.
fn web_link(text: &str) -> Option<(&str, &str)> {
    let (name, after) = text.strip_prefix('[')?.split_once("](")?;
    let (to, after) = after.split_once(')')?;
    (to.contains(['.', '/', '#']) && !name.contains('[')).then_some((name, after))
}

/// What comes behind an HTML tag. "a < b" has none.
fn tag(text: &str) -> Option<&str> {
    const TAGS: &[&str] = &[
        "b",
        "i",
        "u",
        "em",
        "strong",
        "mark",
        "span",
        "font",
        "br",
        "p",
        "div",
        "img",
        "details",
        "summary",
        "sub",
        "sup",
        "aside",
        "center",
        "table",
        "thead",
        "tbody",
        "tr",
        "td",
        "th",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "ul",
        "ol",
        "li",
        "hr",
        "s",
        "del",
        "ins",
        "small",
        "big",
        "kbd",
        "code",
        "pre",
        "blockquote",
        "iframe",
        "video",
        "audio",
        "source",
        "input",
        "figure",
        "figcaption",
        "caption",
        "colgroup",
        "col",
        "tfoot",
        "section",
        "label",
        "style",
    ];
    let (inside, after) = text.strip_prefix('<')?.split_once('>')?;
    let name = inside.trim_start_matches('/');
    let name = name.split([' ', '/']).next()?;
    let link = name == "a" && (inside.starts_with('/') || inside.contains("href"));
    (link || TAGS.contains(&name)).then_some(after)
}

/// A name no longer than a heading can be.
/// "Transport" for "Transport (cont.)", which several slides can be called.
fn without_continued(title: &str) -> &str {
    let (before, last) = title.rsplit_once('(').unwrap_or((title, ""));
    let last = last.trim_end_matches([')', '.', ' ']).to_lowercase();
    let is_it = ["cont", "cont'd", "cont’d", "contd", "continued"].contains(&last.as_str());
    if is_it { before.trim_end() } else { title }
}

/// Where the question at the start of a line ends, with "Why or why not?" behind it.
fn end_of_question(line: &str) -> Option<usize> {
    let mut end = None;
    for (at, sign) in line.char_indices().take(wrapped::LONGEST_QUESTION) {
        if ASKS.contains(&sign) {
            let between = &line[end.unwrap_or(0)..at];
            if end.is_some() && between.contains(". ") {
                break;
            }
            end = Some(at + sign.len_utf8());
        }
    }
    end
}

fn cut(line: &str) -> String {
    let mut short: String = line.chars().take(LONGEST_HEADING).collect();
    if let Some(end) = end_of_question(line).filter(|end| *end > short.len()) {
        return line[..end].to_string();
    }
    if short.len() < line.len() {
        // Not in the middle of a word.
        if let Some(end) = short.rfind(' ') {
            short.truncate(end);
        }
        short.push('…');
    }
    short
}

/// Remove list markers and skip lines that are only pictures.
fn plain_line(line: &str) -> String {
    let mut s = line.trim().to_string();
    loop {
        let t = s.trim_start();
        if let Some(rest) = t.strip_prefix('#') {
            s = rest.to_string();
            continue;
        }
        if let Some(rest) = t
            .strip_prefix('>')
            .or_else(|| t.strip_prefix("- "))
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| t.strip_prefix("• "))
        {
            s = rest.to_string();
            continue;
        }
        if let Some(rest) = t
            .strip_prefix("[ ]")
            .or_else(|| t.strip_prefix("[x]"))
            .or_else(|| t.strip_prefix("[X]"))
            .or_else(|| t.strip_prefix("[-] "))
        {
            s = rest.to_string();
            continue;
        }
        if let Some(rest) = t.strip_prefix("[!")
            && let Some(end) = rest.find(']')
        {
            let tag = &rest[..end];
            if !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                // "[!note]+" is a box that can be folded.
                s = rest[end + 1..].trim_start_matches(['+', '-']).to_string();
                continue;
            }
        }
        break;
    }
    if picture_line(s.trim()) {
        return String::new();
    }
    s.trim().to_string()
}

/// A line that is only an embedded picture, not a sentence that mentions one.
fn picture_line(s: &str) -> bool {
    let s = s.strip_prefix('!').unwrap_or(s);
    if let Some(inner) = s.strip_prefix("[[").and_then(|r| r.strip_suffix("]]")) {
        return !inner.contains('|') && !inner.contains('[');
    }
    let Some(split) = s.find("](") else {
        return false;
    };
    if !s.starts_with('[') || !s.ends_with(')') || s[1..split].contains('[') {
        return false;
    }
    let url = &s[split + 2..s.len() - 1];
    let file = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .unwrap_or(url);
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg"]
        .iter()
        .any(|end| file.to_ascii_lowercase().ends_with(end))
}

/// Wikilinks, links, bold and highlight. `2 * 3` and `x_1` are left alone.
fn marks_off(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(next) = paired(&chars, i, '[', '[', ']', ']') {
            let inner: String = chars[i + 2..next].iter().collect();
            if !inner.contains('[') {
                out.push_str(inner.split('|').next_back().unwrap_or(&inner));
                i = next + 2;
                continue;
            }
        }
        if chars[i] == '['
            && let Some(end) = chars[i + 1..].iter().position(|c| *c == ']')
        {
            let text: String = chars[i + 1..i + 1 + end].iter().collect();
            let open = i + 1 + end + 1;
            if chars.get(open) == Some(&'(')
                && let Some(close) = chars[open + 1..].iter().position(|c| *c == ')')
            {
                let url: String = chars[open + 1..open + 1 + close].iter().collect();
                if !text.contains('[') && !url.contains('(') && url.contains(['.', '/', '#']) {
                    out.push_str(&text);
                    i = open + 1 + close + 1;
                    continue;
                }
            }
        }
        if let Some(next) = paired(&chars, i, '*', '*', '*', '*') {
            out.extend(chars[i + 2..next].iter());
            i = next + 2;
            continue;
        }
        if let Some(next) = paired(&chars, i, '=', '=', '=', '=') {
            out.extend(chars[i + 2..next].iter());
            i = next + 2;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Where a pair such as `[[` … `]]` closes, if `at` is its start.
fn paired(chars: &[char], at: usize, a: char, b: char, c: char, d: char) -> Option<usize> {
    if chars.get(at) != Some(&a) || chars.get(at + 1) != Some(&b) {
        return None;
    }
    chars[at + 2..]
        .windows(2)
        .position(|w| w == [c, d])
        .map(|n| at + 2 + n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Plan;
    use crate::db::PageInput;
    use crate::{lessons, review};
    use chrono::Duration;

    fn add(db: &Db, page: i64, text: &str, days_ago: i64) -> Result<()> {
        let page = PageInput {
            notebook: "Bio",
            source_path: "/n/Bio.md",
            page,
            text,
            image_path: None,
            flagged: is_flagged(text),
            handwritten: false,
            fingerprint: "",
        };
        db.upsert_page(&page, Utc::now() - Duration::days(days_ago))?;
        Ok(())
    }

    #[test]
    fn the_day_a_page_was_printed_is_known() {
        for day in [
            "1/1/2027",
            "January 1, 2027",
            "Friday, January 1, 2027",
            "01.01.27, 3:45 PM",
            "2027-01-01",
        ] {
            assert!(is_print_date(day), "{day}");
        }
        for line in [
            "",
            "1/2",
            "January",
            "10 - 5 - 3",
            "1789",
            "1.1.27 The war ends",
            "March 2",
            "1/2 + 1/3",
        ] {
            assert!(!is_print_date(line), "{line}");
        }
    }

    #[test]
    fn questions_with_answers_on_a_slide_are_asked_one_by_one() -> Result<()> {
        let text = "# Check your understanding\n\nQ: What does a competitive inhibitor do to Vmax?\n\
                    A: Nothing\nQ: Where does a cofactor bind?\nA: To the enzyme\n";
        let drawn = "Check your understanding\n\n• Q: What does a competitive inhibitor do to\nVmax?\n\
                     • A: Nothing\n• Q: Where does a cofactor bind?\n• A: To the enzyme\n";
        for (notebook, text) in [("Enzymes.pptx", text), ("Enzymes", drawn)] {
            let db = Db::open_in_memory()?;
            let source = match notebook {
                "Enzymes" => "/n/Enzymes.pdf",
                _ => "/n/Enzymes.pptx",
            };
            let page = PageInput {
                notebook,
                source_path: source,
                page: 1,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now())?;
            let asked: Vec<(String, String)> = round(&db, notebook)?
                .into_iter()
                .map(|c| (c.heading, c.question.map(|q| q.answer).unwrap_or_default()))
                .collect();
            let pair = |q: &str, a: &str| (q.to_string(), a.to_string());
            let wanted = [
                pair("What does a competitive inhibitor do to Vmax?", "Nothing"),
                pair("Where does a cofactor bind?", "To the enzyme"),
            ];
            assert_eq!(asked, wanted, "{notebook}");
        }
        Ok(())
    }

    #[test]
    fn a_worksheet_in_a_pdf_is_asked_question_by_question() -> Result<()> {
        let db = Db::open_in_memory()?;
        let text = "Worksheet 3: Stoichiometry\n\nName: ____ Date: ____\n1. What is a mole?\n\
                    Answer: 6.02 × 10²³ of something\n2. Define limiting reagent.\n\
                    Answer: the one that runs out first\n";
        let page = PageInput {
            notebook: "Worksheet",
            source_path: "/n/Worksheet.pdf",
            page: 1,
            text,
            image_path: None,
            flagged: false,
            handwritten: false,
            fingerprint: "",
        };
        db.upsert_page(&page, Utc::now())?;
        let asked: Vec<String> = round(&db, "Worksheet")?
            .into_iter()
            .map(|c| c.heading)
            .collect();
        assert_eq!(asked, ["What is a mole?", "Define limiting reagent."]);
        Ok(())
    }

    #[test]
    fn a_title_on_the_card_is_not_shown_twice() {
        let below = |page| below_title(page, "Key terms");
        assert_eq!(below("# Key terms\n\nSubstrate: it\n"), "Substrate: it\n");
        assert_eq!(below("Key terms\n  - Substrate\n"), "  - Substrate\n");
        // More than the title, or nothing else.
        for page in ["**Key terms**: a list\n", "Key terms\n\n", "Terms\n"] {
            assert_eq!(below(page), page);
        }
    }

    #[test]
    fn a_marked_line_gets_the_title_of_its_page() {
        let page = "Lecture 5\nOsmosis in plant cells\nwater moves in\nreview: this step\n";
        let title = |words: &str| title_beside(page, words);
        assert_eq!(
            title("review: this step").as_deref(),
            Some("Osmosis in plant cells")
        );
        assert_eq!(title("Osmosis in plant cells: why??"), None);
        assert_eq!(title_beside("Lecture 5\nwhy??", "why??"), None);
        assert_eq!(
            title_beside("## Why does it stop??", "## Why does it stop??"),
            None
        );
        assert_eq!(title_beside("Lab report\nwhy??", "why??"), None);
        assert_eq!(title_beside("", ""), None);
    }

    #[test]
    fn a_heading_that_says_nothing_is_asked_with_its_subject() -> Result<()> {
        let db = Db::open_in_memory()?;
        let add = |notebook: &str, page, text: &str, ending: &str| {
            let source = format!("/n/{notebook}.{ending}");
            let page = crate::db::PageInput {
                notebook,
                source_path: &source,
                page,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now())
        };
        let lab = "# Lab 3: Titration\n\n## Aim\nFind out how much acid there is.\n\n\
                   ## Results\nThe average volume was 21.4 mL.\n\n\
                   ## Questions\n- Where did it go wrong?\n- Why pink?\n";
        add("Chem/Lab 3", 1, lab, "md")?;
        let loose = "## Definition\nA catalyst that is not used up.\n\n\
                     ## Amylase\nBreaks starch into maltose.\n";
        add("Bio/Enzymes", 1, loose, "md")?;
        for (page, text) in [
            (
                1,
                "Newton's second law\nA force makes a mass go faster and faster.",
            ),
            (
                2,
                "Example\nA cart of two kilograms is pulled with four newtons.",
            ),
            (
                3,
                "Friction\nIt works against the direction something moves in.",
            ),
            (
                4,
                "Example 2\nA box on a rough floor stops after three metres.",
            ),
        ] {
            add("Physics/Forces", page, text, "pdf")?;
        }
        let asked = |notebook: &str| -> Result<Vec<(String, Option<String>)>> {
            let deck = deck(&db, notebook)?.into_iter();
            let mut all: Vec<_> = deck
                .map(|(_, _, c)| (c.page, c.heading, c.subject))
                .collect();
            all.sort_by_key(|(page, ..)| *page);
            Ok(all.into_iter().map(|(_, h, t)| (h, t)).collect())
        };
        let pair = |a: &str, b: &str| (a.to_string(), Some(b.to_string()));
        assert_eq!(
            asked("Chem/Lab 3")?,
            [
                pair("Aim", "Lab 3: Titration"),
                pair("Results", "Lab 3: Titration")
            ]
        );
        assert_eq!(
            asked("Bio/Enzymes")?,
            [pair("Definition", "Enzymes"), ("Amylase".to_string(), None)]
        );
        let report = "# Report 1\n\n## Aim\nFind out how much acid there is.\n\n\
                      ## Titration curve\nIt is steep near the end.\n\n\
                      ## Results\nThe average volume was 21.4 mL.\n";
        add("Chem/Report 1", 1, report, "md")?;
        assert_eq!(
            asked("Chem/Report 1")?,
            [
                pair("Aim", "Report 1"),
                ("Titration curve".to_string(), None),
                pair("Results", "Titration curve")
            ]
        );
        let slides = asked("Physics/Forces")?.into_iter().map(|(_, s)| s);
        let of = |s: &str| Some(s.to_string());
        assert_eq!(
            slides.collect::<Vec<_>>(),
            [None, of("Newton's second law"), None, of("Friction")]
        );
        Ok(())
    }

    #[test]
    fn a_round_leaves_out_what_is_nothing_to_know() -> Result<()> {
        let db = Db::open_in_memory()?;
        let note = "# Week 3\n\n## Tasks\n- [ ] email Sam\n\n## Office hours\nTuesday, room 204\n\n\
            ## Mitosis\nProphase, metaphase, anaphase\n";
        add(&db, 1, note, 1)?;
        let cards = round(&db, "Bio")?;
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].heading, "Mitosis");
        assert_eq!(cards[0].text, "Prophase, metaphase, anaphase");
        // What the student marked is asked anyway.
        add(&db, 1, &note.replace("email Sam", "email Sam ??"), 1)?;
        assert_eq!(round(&db, "Bio")?.len(), 2);
        add(&db, 1, "# Biology\n\n- [[Mitosis]]\n- [[Meiosis]]\n", 1)?;
        assert!(round(&db, "Bio")?.is_empty());
        let note = "# 2026-12-07\n\n## Meals\noats and pasta\n\n## Weather\nvery cold\n\n\
            ## Osmosis\nWater moves to the salt\n\n## References\n- Campbell (2020), chapter 7\n";
        add(&db, 1, note, 1)?;
        let cards = round(&db, "Bio")?;
        let headings: Vec<&str> = cards.iter().map(|c| c.heading.as_str()).collect();
        assert_eq!(headings, ["Osmosis"]);
        Ok(())
    }

    #[test]
    fn a_note_without_a_title_is_asked_about_by_the_name_of_its_file() -> Result<()> {
        let fact = "Osmosis is the movement of water through a membrane.\nIt needs no energy.\n";
        let parts = format!("{fact}\n## Tonicity\nA hypertonic solution pulls water out\n");
        let title = "Krebs cycle\nMakes ATP out of what is left of sugar\n";
        let sentence = "Osmosis is the movement of water through a membrane.";
        for (notebook, text, asked) in [
            ("Bio/Osmosis", fact, vec!["Osmosis"]),
            ("Bio/Osmosis.docx", fact, vec!["Osmosis"]),
            ("Bio/Osmosis", &parts, vec!["Osmosis", "Tonicity"]),
            ("Bio/Osmosis", title, vec!["Krebs cycle"]),
            (
                "Bio/Osmosis",
                "# Water\nIt moves to the salt, always\n",
                vec!["Water"],
            ),
            // These names say nothing, so the first line is all there is.
            ("Bio/Lecture 3", fact, vec![sentence]),
            ("Daily/2026-12-07", fact, vec![sentence]),
        ] {
            let db = Db::open_in_memory()?;
            let page = PageInput {
                notebook,
                source_path: "/n/note.md",
                page: 1,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now())?;
            let cards = round(&db, notebook)?;
            let headings: Vec<&str> = cards.iter().map(|c| c.heading.as_str()).collect();
            assert_eq!(headings, asked, "{notebook}: {text}");
        }
        Ok(())
    }

    #[test]
    fn a_half_filled_template_asks_about_what_was_filled_in() -> Result<()> {
        let db = Db::open_in_memory()?;
        let text = "Water moves through a membrane toward the salt";
        for (note, asked) in [
            (
                format!("# Friday\n\n## Tasks\n- [ ] \n\n## Osmosis\n{text}\n\n## Journal\n"),
                "Osmosis",
            ),
            (
                format!("# Lecture 4\n\n## Key terms\n\n## Summary\n{text}\n\n## Questions\n"),
                "Summary",
            ),
            // The name of the note says what it is about.
            (
                format!("# Osmosis\n\n## Summary\n{text}\n\n## Questions\n"),
                "Osmosis",
            ),
        ] {
            add(&db, 1, &note, 1)?;
            let cards = round(&db, "Bio")?;
            let headings: Vec<&str> = cards.iter().map(|c| c.heading.as_str()).collect();
            assert_eq!(headings, [asked], "{note}");
        }
        Ok(())
    }

    #[test]
    fn what_a_template_says_in_every_note_is_not_asked() -> Result<()> {
        let db = Db::open_in_memory()?;
        let prompt = "Write 2-3 sentences in your own words.";
        let note = |subject: &str, summary: &str| {
            format!(
                "# {subject}\n\n## Key ideas\n{subject} is about how much of it there is\n\n\
                 ## Details\nWhoever knows {subject} can tell what comes next\n\n## Summary\n{summary}\n"
            )
        };
        let add = |notebook: &str, text: &str| {
            let source_path = &format!("/n/{notebook}.md");
            let page = PageInput {
                source_path,
                notebook,
                page: 1,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now())
        };
        let asked = |notebook: &str| -> Result<Vec<String>> {
            Ok(round(&db, notebook)?
                .into_iter()
                .map(|c| c.heading)
                .collect())
        };
        let all = ["Key ideas", "Details", "Summary"];
        add("Bio/Osmosis", &note("Osmosis", prompt))?;
        add("Bio/Mitosis", &note("Mitosis", prompt))?;
        // Versions of one note, and one with the prompt under another heading.
        add("Bio/Osmosis old", &note("Osmosis", prompt))?;
        add(
            "Bio/Writing",
            &format!("# Writing\n\n## Advice\n{prompt}\n"),
        )?;
        assert_eq!(asked("Bio/Osmosis")?, all);
        add(
            "Bio/Enzymes",
            &note("Enzymes", "They make reactions faster"),
        )?;
        add("Bio/Cells", &note("Cells", &format!("{prompt}\r\n")))?;
        assert_eq!(asked("Bio/Osmosis")?, all[..2]);
        assert_eq!(asked("Bio/Enzymes")?, all);
        // The student marked it.
        add("Bio/Mitosis", &note("Mitosis", &format!("{prompt} ??")))?;
        assert_eq!(asked("Bio/Mitosis")?, ["Summary", "Key ideas", "Details"]);
        Ok(())
    }

    #[test]
    fn a_round_begins_with_what_a_lecture_teaches() -> Result<()> {
        let db = Db::open_in_memory()?;
        let slides = [
            "Cell Division\n\nBIO 101\nProf. Anna Smith\nJanuary 5",
            "Agenda\n\n• Recap of last week\n• Mitosis",
            "Mitosis\n\n• Prophase\n• Metaphase\n• Anaphase",
            "Learning objectives\n\n• Explain mitosis ??",
            "Meiosis\n\n• Makes four different cells",
        ];
        for (notebook, source_path) in [
            ("Bio", "/n/Bio.pdf"),
            ("Bio.pptx", "/n/Bio.pptx"),
            ("Bio.odp", "/n/Bio.odp"),
        ] {
            for (page, text) in (1..).zip(slides) {
                let page = PageInput {
                    source_path,
                    notebook,
                    page,
                    text,
                    image_path: None,
                    flagged: false,
                    handwritten: false,
                    fingerprint: "",
                };
                db.upsert_page(&page, Utc::now())?;
            }
            // What the student marked is asked, wherever it stands.
            let asked = round(&db, notebook)?;
            let asked: Vec<i64> = asked.iter().map(|c| c.page).collect();
            assert_eq!(asked, [4, 3, 5], "{notebook}");
        }
        Ok(())
    }

    #[test]
    fn a_word_document_is_asked_about_like_a_note() -> Result<()> {
        let db = Db::open_in_memory()?;
        let text = "# The French Revolution\n\n## Causes\n\nTaxes and the price of bread\n\n\
            ## To do\n\nFinish the reading\n\n## Questions\n\nQ: Who led the Terror?\nA: Robespierre\n\n\
            ## Works Cited\n\nDoyle, William. The French Revolution. 1989.\n";
        for (notebook, count) in [("Essay.docx", 2), ("Essay.odt", 2), ("Essay.pptx", 4)] {
            let page = PageInput {
                notebook,
                source_path: &format!("/n/{notebook}"),
                page: 1,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now())?;
            let cards = round(&db, notebook)?;
            assert_eq!(cards.len(), count, "{notebook}");
        }
        let cards = round(&db, "Essay.docx")?;
        assert_eq!(cards[0].heading, "Who led the Terror?");
        assert_eq!(cards[0].question.as_ref().unwrap().answer, "Robespierre");
        assert_eq!(cards[1].heading, "Causes");
        Ok(())
    }

    #[test]
    fn a_note_and_a_pdf_with_one_name_are_both_practised() -> Result<()> {
        let db = Db::open_in_memory()?;
        let file = |path: &str, text: &str| {
            let page = PageInput {
                notebook: "Bio",
                source_path: path,
                page: 1,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now())
        };
        file(
            "/n/Bio.md",
            "# My own words\nMitochondria make most of the ATP",
        )?;
        file("/n/Bio.pdf", "Osmosis\nWater moves to where the salt is")?;
        let headings = || -> Result<Vec<String>> {
            Ok(round(&db, "Bio")?.into_iter().map(|c| c.heading).collect())
        };
        assert_eq!(headings()?, ["My own words", "Osmosis"]);
        // What was known in one says nothing about the other.
        let cards = round(&db, "Bio")?;
        save(&db, "Bio", 1, &cards[0].topic, Answer::Knew)?;
        assert_eq!(headings()?, ["Osmosis", "My own words"]);
        db.save_question("Bio", 1, "Where does water go?", "To the salt")?
            .unwrap();
        let cards = round(&db, "Bio")?;
        let asked = cards.iter().find(|c| c.question.is_some()).unwrap();
        assert!(asked.text.contains("Osmosis"), "{}", asked.text);
        db.conn.execute("DELETE FROM questions", [])?;
        // The PDF was made from the note.
        file(
            "/n/Bio.pdf",
            "My own words\nMitochondria make most of the ATP",
        )?;
        assert_eq!(headings()?, ["My own words"]);
        Ok(())
    }

    fn pages(db: &Db) -> Vec<i64> {
        round(db, "Bio").unwrap().iter().map(|c| c.page).collect()
    }

    fn due_in(db: &Db) -> i64 {
        let now = Utc::now();
        let courses = lessons::courses(db, now.date_naive()).unwrap();
        let o = review::overview(db, &Plan::default(), &courses, now, &Utc).unwrap();
        -o.items[0].overdue
    }

    #[test]
    fn asks_what_is_shaky_first_and_does_not_repeat() -> Result<()> {
        let db = Db::open_in_memory()?;
        for page in 1..=7 {
            let text = format!(
                "# Topic {}\nSomething about living cells",
                ["a", "b"][page % 2]
            );
            add(&db, page as i64, &text, 9)?;
        }
        add(&db, 6, "# Osmosis\nWhy does water move here ??", 9)?;
        add(&db, 8, "2", 9)?;
        assert_eq!(pages(&db), [6, 1, 2, 3, 4]);
        let cards = round(&db, "Bio")?;
        assert_eq!(
            (cards[0].heading.as_str(), cards[0].topic.as_str()),
            ("Osmosis", "Osmosis")
        );
        assert_eq!(cards[1].topic, "Topic b, page 1");

        save(&db, "Bio", 6, "Osmosis", Answer::Knew)?;
        save(&db, "Bio", 2, &cards[2].topic, Answer::Not)?;
        assert_eq!(pages(&db), [2, 1, 3, 4, 5]);
        assert!(save(&db, "Bio", 99, "Osmosis", Answer::Knew).is_err());
        assert!(round(&db, "No such notebook")?.is_empty());
        Ok(())
    }

    #[test]
    fn a_table_of_contents_is_not_practised() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(
            &db,
            1,
            "Biology 110, everything in one script\nOsmosis ...... 2\nCells . . . . 3\nPumps …… 4\nATP ......... 5",
            9,
        )?;
        add(
            &db,
            2,
            "Table of Contents\nOsmosis 3\nCells and their walls 4",
            9,
        )?;
        add(
            &db,
            3,
            "Osmosis\nWater moves to where there is more salt",
            9,
        )?;
        add(&db, 4, "References\nSmith, J. (2020). Cells. Wiley.", 9)?;
        assert_eq!(pages(&db), [3]);
        // The student marked it, or there is nothing else.
        add(
            &db,
            4,
            "References\nSmith, J. (2020). Which one is right??",
            9,
        )?;
        assert_eq!(pages(&db), [4, 3]);
        let db = Db::open_in_memory()?;
        add(&db, 1, "References\nSmith, J. (2020). Cells. Wiley.", 9)?;
        assert_eq!(pages(&db), [1]);
        assert!(!is_index("References\nThey point to a place in memory"));
        assert!(is_index("References\n- Campbell Biology, 12th ed."));
        assert!(!is_index("The pH is 7.\nIn 1.\nIt boils at 100"));
        let book = "iii\nI Proofs\n1 Propositions 5\n1.1 Truth 6\n1.2 Logic in Programs 10\n1.3 Validity 19\n2.1 The Axiomatic Method 23\n2.2 Proof by Cases 26";
        assert!(is_index(book));
        let table = "1.1 mol of salt 23\n1.2 mol of salt 26\n1.3 mol of salt 21\n1.4 mol of salt 20\n1.5 mol of salt 29";
        assert!(!is_index(table));
        Ok(())
    }

    #[test]
    fn slides_with_one_title_are_not_a_whole_round() -> Result<()> {
        let db = Db::open_in_memory()?;
        let titles = ["Cells", "Cells", "Cells", "Walls", "Water", "Light", "Soil"];
        for (at, title) in titles.iter().enumerate() {
            let says = [
                "Salt goes in",
                "Sugar goes out",
                "Iron stays",
                "They are hard",
            ];
            let more = ["Roots drink it", "It moves up", "Leaves catch it"];
            let says = says.iter().chain(&more).nth(at).unwrap();
            let page = PageInput {
                notebook: "Maths",
                source_path: "/n/Maths.pdf",
                page: at as i64 + 1,
                text: &format!("{title}\n\n{says} in every plant"),
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now() - Duration::days(9))?;
        }
        let asked = |db: &Db| -> Result<Vec<i64>> {
            let cards = round(db, "Maths")?;
            Ok(cards.iter().map(|c| c.page).collect())
        };
        assert_eq!(asked(&db)?, [1, 4, 5, 6, 7]);
        // And the others get their turn.
        for card in round(&db, "Maths")? {
            save(&db, "Maths", card.page, &card.topic, Answer::Knew)?;
        }
        assert_eq!(asked(&db)?[..2], [2, 3]);
        Ok(())
    }

    #[test]
    fn the_first_slide_says_what_the_others_are_about() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (page, text) in [
            (1, "# Chest pain\n\nDr. Ann Lee\nHill University"),
            (2, "# Management\n\nAspirin, and oxygen if it is needed"),
            (3, "# Warm Up\n\nWhat would you ask the patient first?"),
            (4, "# Discussion\n\nWhat went well?\nWhat did not go well?"),
        ] {
            let page = PageInput {
                notebook: "talk7.pptx",
                source_path: "/n/talk7.pptx",
                page,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now() - Duration::days(9))?;
        }
        let cards = round(&db, "talk7.pptx")?;
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].heading, "Management");
        assert_eq!(cards[0].subject.as_deref(), Some("Chest pain"));
        Ok(())
    }

    #[test]
    fn a_formula_at_the_top_is_asked_by_the_title_before() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (page, text) in [
            (
                1,
                "Diffusion\n\nSalt spreads out in water until there is as much of it in every corner of the glass.",
            ),
            (
                2,
                "∂c/∂t = D ∂2c\n\nc is how much salt there is\n\nD is how fast it goes",
            ),
            (
                3,
                "Figure 5. Salt in a glass\n\nafter one hour\n\nafter two hours",
            ),
        ] {
            let page = PageInput {
                notebook: "Physics",
                source_path: "/n/Physics.pdf",
                page,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now() - Duration::days(9))?;
        }
        let cards = round(&db, "Physics")?;
        let asked: Vec<&str> = cards.iter().map(|c| c.heading.as_str()).collect();
        assert_eq!(asked, ["Diffusion"; 3]);
        assert!(cards[1].text.contains("how fast it goes"));
        Ok(())
    }

    #[test]
    fn a_slide_that_comes_line_by_line_is_asked_about_once() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (page, text) in [
            (1, "Osmosis\nWater moves to the salt\n1 / 9"),
            (
                2,
                "Osmosis\nWater moves to the salt\nThe cell swells\n2 / 9",
            ),
            (
                3,
                "Osmosis\nWater moves to the salt\nThe cell swells\n3 / 9",
            ),
            (4, "Osmosis\nWater moves slowly without a pore\n4 / 9"),
            (5, "Diffusion\nParticles spread out over the room\n5 / 9"),
        ] {
            let page = PageInput {
                notebook: "Bio",
                source_path: "/n/Bio.pdf",
                page,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now() - Duration::days(9))?;
        }
        assert_eq!(pages(&db), [3, 4, 5]);
        Ok(())
    }

    #[test]
    fn a_question_on_a_slide_has_its_answer_on_the_next_one() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (page, text) in [
            (1, "# Osmosis\n\nWater moves to the salt"),
            (2, "# Which base is only in RNA?\n\nThink about it"),
            (3, "# Answer\n\nUracil"),
            (4, "# Diffusion\n\nParticles spread out over the room"),
        ] {
            let page = PageInput {
                notebook: "Bio.pptx",
                source_path: "/n/Bio.pptx",
                page,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, Utc::now() - Duration::days(9))?;
        }
        let cards = round(&db, "Bio.pptx")?;
        let found: Vec<(i64, Option<&str>)> = cards
            .iter()
            .map(|c| (c.page, c.question.as_ref().map(|q| q.answer.as_str())))
            .collect();
        assert_eq!(found, [(1, None), (2, Some("Uracil")), (4, None)]);
        Ok(())
    }

    #[test]
    fn what_is_on_every_page_is_not_the_topic() -> Result<()> {
        let headings = |pages: &[&str]| -> Result<Vec<String>> {
            let db = Db::open_in_memory()?;
            for (page, text) in (1..).zip(pages) {
                add(&db, page, &text.replace('#', &page.to_string()), 9)?;
            }
            Ok(round(&db, "Bio")?.into_iter().map(|c| c.heading).collect())
        };
        let slides = [
            "BIO 110, Prof. Smith\nSlide # of 4\n\nOsmosis\nWater moves to the salt",
            "BIO 110, Prof. Smith\nSlide # of 4\n\nDiffusion\nParticles spread out",
            "BIO 110, Prof. Smith\nSlide # of 4\n\nPumps\nThey need ATP for it",
            "Thanks for listening, any questions left",
        ];
        assert_eq!(
            headings(&slides)?,
            [
                "Osmosis",
                "Diffusion",
                "Pumps",
                "Thanks for listening, any questions left"
            ]
        );
        // A book: its author on the left, the chapter on the right.
        let book = [
            "101 Cells\nWalls\nPlants have walls around their cells",
            "102 A. Smith\nPores\nWater goes through the pores",
            "103 Cells\nPumps\nThey need ATP for it",
            "104 A. Smith\nOsmosis\nWater moves to the salt",
            "105 Cells\nSalt\nIt draws water out of the cell",
            "106 A. Smith\nSugar\nThe cell makes it from light",
        ];
        let found = headings(&book)?;
        assert_eq!(found, ["Walls", "Pores", "Pumps", "Osmosis", "Salt"]);
        // The number at its end isn't the one of the page.
        let dated = [
            "Biology, Fall 2026\nWalls\nPlants have walls around their cells",
            "Biology, Fall 2026\nPores\nWater goes through the pores",
            "Biology, Fall 2026\nPumps\nThey need ATP for it",
        ];
        assert_eq!(headings(&dated)?, ["Walls", "Pores", "Pumps"]);
        // A header that is long, below a title or with the number of the lecture at its page.
        let cited = [
            "Walls\nCite as: A. Smith, Biology\nDownloaded from a website\nBiology Fall 2026 Lecture 9\nPlants have walls",
            "r\nCite as: A. Smith, Biology\nDownloaded from a website\nBiology Fall 2026 Lecture 9\nPores\nWater goes through",
            "Cite as: A. Smith, Biology\nDownloaded from a website\nBiology Fall 2026 Lecture 9\nPumps\nThey need ATP for it",
        ];
        assert_eq!(headings(&cited)?, ["Walls", "Pores", "Pumps"]);
        let in_two = [
            "Biology - Lecture 17-1\nWalls\nPlants have walls around their cells",
            "Biology - Lecture 17-2\nPores\nWater goes through the pores",
            "Biology - Lecture 17-3\nPumps\nThey need ATP for it",
        ];
        assert_eq!(headings(&in_two)?, ["Walls", "Pores", "Pumps"]);
        // The numbers of a book and of its file in one line, and on one page the line is cut.
        let twice = [
            "cells.tex — page 51 — 57\nWalls\nPlants have walls around their cells",
            "cells.tex — page 52 — 58\nPores\nWater goes through the pores",
            "cells.tex — page 53 — 59\nPumps\nThey need ATP for it",
            "cells.tex — page\nOsmosis\nWater moves to the salt",
        ];
        let four = ["Walls", "Pores", "Pumps", "Osmosis"];
        assert_eq!(headings(&twice)?, four);
        // On the first page the line at the top is below the school and the course.
        let deep = [
            "Hill School of Health\nBIO 151: Cells\nInstructor: Dr. A. Lee\nLee / BIO-151 1\nWalls\nPlants have walls around their cells",
            "Lee / BIO-151 2\nPores\nWater goes through the pores",
            "Lee / BIO-151 3\nPumps\nThey need energy for their work",
            "Lee / BIO-151 4\nOsmosis\nWater moves to the salt",
        ];
        assert_eq!(headings(&deep)?[1..], four[1..]);
        // A chapter that begins at page 52, with names of its parts that are on one page only.
        let chapter = [
            "4 Cells 52\nWalls\nPlants have walls around their cells",
            "53 4.1 Holes\nPores\nWater goes through the pores",
            "4 Cells 54\nPumps\nThey need ATP for it",
            "55 4.2 Salt\nOsmosis\nWater moves to the salt",
        ];
        assert_eq!(headings(&chapter)?, four);
        // These numbers are the ones of what the slides are about.
        let numbered = [
            "1 Walls\nPlants have walls around their cells",
            "2 Pores\nWater goes through the pores",
            "3 Pumps\nThey need energy for what they do",
        ];
        assert_eq!(headings(&numbered)?, ["1 Walls", "2 Pores", "3 Pumps"]);
        let of_all = [
            "1/3 Biology\nWalls\nPlants have walls around their cells",
            "2/3 Biology\nPores\nWater goes through the pores",
            "3/3 Biology\nPumps\nThey need ATP for it",
        ];
        assert_eq!(headings(&of_all)?, ["Walls", "Pores", "Pumps"]);
        // A title that goes on over two pages, and pages with nothing else on them.
        assert_eq!(
            headings(&[
                "Osmosis\nWater moves to the salt",
                "Osmosis\nThe cell swells in fresh water"
            ])?,
            ["Osmosis", "Osmosis"]
        );
        // The second slide had a picture, and its text says nothing.
        let pictures = [
            "Cells\nAll living things have them\nBIO 110, lecture 4",
            "BIO 110, lecture 4",
            "Pores\nWater goes through the pores\nBIO 110, lecture 4",
            "Pumps\nThey need ATP for it\nBIO 110, lecture 4",
        ];
        assert_eq!(headings(&pictures)?, ["Cells", "Pores", "Pumps"]);
        // The name of a chapter with the number of the page, next to other chapters.
        let chapters = [
            "The life of a cell 1\nWalls\nPlants have walls around their cells",
            "2\nPores\nWater goes through the pores",
            "The life of a cell 3\nPumps\nThey need ATP for it",
            "4\nOsmosis\nWater moves to the salt",
            "The life of a cell 5\nSalt\nIt draws water out of the cell",
            "6\nSugar\nThe cell makes it from light",
            "The life of a cell 7\nLight\nIt falls on the leaves of the plant",
            "8\nLeaves\nMost of them are green and flat",
            "9\nRoots\nThey hold the plant in the ground",
            "10\nStems\nThey carry water up to the leaves",
        ];
        let found = headings(&chapters)?;
        assert_eq!(found, ["Walls", "Pores", "Pumps", "Osmosis", "Salt"]);
        // Two pages that only have their name and number in common, and slides in two parts.
        let found = headings(&[
            "Water and the living cell 1\nOsmosis\nIt moves to the salt",
            "Water and the living cell 2\nPumps\nThey need ATP for it",
        ])?;
        assert_eq!(found, ["Osmosis", "Pumps"]);
        let parts = [
            "Osmosis 1\nWater moves to the salty side of it",
            "Osmosis 2\nThe cell swells in fresh water",
        ];
        assert_eq!(headings(&parts)?, ["Osmosis 1", "Osmosis 2"]);
        let same = ["The same long line is on every page of it"; 3];
        assert_eq!(headings(&same)?, same);
        Ok(())
    }

    #[test]
    fn what_stands_below_every_slide_is_no_part_of_the_answer() -> Result<()> {
        let asked = |pages: &[&str]| -> Result<Vec<String>> {
            let db = Db::open_in_memory()?;
            for (page, text) in (1..).zip(pages) {
                let page = PageInput {
                    notebook: "Bio",
                    source_path: "/n/Bio.pdf",
                    page,
                    text,
                    image_path: None,
                    flagged: false,
                    handwritten: false,
                    fingerprint: "",
                };
                db.upsert_page(&page, Utc::now())?;
            }
            Ok(round(&db, "Bio")?.into_iter().map(|c| c.text).collect())
        };
        let slides = [
            "Osmosis\n\n• Water moves to the salt\n\n2\nBIO 101, Dr. Smith",
            "Diffusion\n\n• Particles spread out\n\n3\nBIO 101, Dr. Smith",
            "Pumps\n\n• They need ATP for it\n\n4\nBIO 101, Dr. Smith",
            "Sums\n\n• Two and two are\n\n4\n5\nBIO 101, Dr. Smith",
        ];
        for (text, wanted) in asked(&slides)?.iter().zip(["salt", "out", "it", "4"]) {
            assert!(text.trim_end().ends_with(wanted), "{text}");
        }
        // The title of a picture has no answer, unless there is nothing else.
        let pictures = [
            "Map of the whole island in 1770",
            "Sugar\n\n• It was grown on the whole island",
        ];
        assert_eq!(asked(&pictures)?.len(), 1);
        assert_eq!(asked(&pictures[..1])?.len(), 1);
        let deep = [
            "Hill School of Health\nBIO 151: Cells\nInstructor: Dr. A. Lee\nLee / BIO-151 1\nWalls\nPlants have walls around their cells, and they hold them in their shape",
            "Lee / BIO-151 2\nPores\nWater goes through the pores",
            "Lee / BIO-151 3\nPumps\nThey need energy for their work",
        ];
        assert!(asked(&deep)?.iter().all(|text| !text.contains("Lee /")));
        Ok(())
    }

    #[test]
    fn headings_with_nothing_below_them_are_left_out() {
        let note =
            "# Review\n\n# Words\nSolute\n\n## More\n\n## Sums\n### Hard\n2 + 2\n\n# Choice\n";
        assert_eq!(
            without_empty_headings(note),
            "# Words\nSolute\n\n\n## Sums\n### Hard\n2 + 2"
        );
        let code = "```\n# only code\n```";
        assert_eq!(without_empty_headings(code), code);
    }

    #[test]
    fn how_it_went_decides_when_it_comes_back() -> Result<()> {
        let mut waits = vec![];
        for answer in [Answer::Not, Answer::Knew] {
            let db = Db::open_in_memory()?;
            add(
                &db,
                1,
                "# Osmosis\nWater moves to where there is more salt",
                9,
            )?;
            db.mark_reviewed("Bio", Utc::now() - Duration::days(5))?;
            assert!(due_in(&db) <= 0);
            save(&db, "Bio", 1, "Osmosis", answer)?;
            waits.push(due_in(&db));
        }
        assert!(waits[0] < waits[1] && waits[0] > 0, "{waits:?}");
        Ok(())
    }

    #[test]
    fn asks_the_questions_an_app_saved_and_takes_turns() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(
            &db,
            1,
            "# Osmosis\nWater moves to where there is more salt",
            9,
        )?;
        add(&db, 2, "# Cells\nMitochondria make most of the ATP", 9)?;
        let ask = |page, q: &str, a: &str| db.save_question("Bio", page, q, a);
        assert!(ask(9, "Why?", "Because")?.is_err());
        assert!(ask(1, " ", "Because")?.is_err());
        ask(1, "Where does water go?", "To the salt")?.unwrap();
        ask(1, "What is osmosis?", "Old")?.unwrap();
        ask(1, "What is osmosis?", "Water moving")?.unwrap();
        let cards = round(&db, "Bio")?;
        assert_eq!(cards[0].heading, "Where does water go?");
        assert_eq!(cards[0].question.as_ref().unwrap().answer, "To the salt");
        assert!(cards[1].question.is_none() && cards.len() == 2);

        // One that went well makes room for the other. One that didn't comes back.
        save(&db, "Bio", 1, &cards[0].topic, Answer::Knew)?;
        let next = &round(&db, "Bio")?[0];
        assert_eq!(next.heading, "What is osmosis?");
        assert_eq!(next.question.as_ref().unwrap().answer, "Water moving");
        save(&db, "Bio", 1, &next.topic, Answer::Not)?;
        assert_eq!(round(&db, "Bio")?[0].heading, "What is osmosis?");
        db.delete_question(next.question.as_ref().unwrap().id)?;
        assert_eq!(round(&db, "Bio")?[1].heading, "Where does water go?");
        Ok(())
    }

    #[test]
    fn asks_the_flashcards_in_a_note_one_by_one() -> Result<()> {
        let db = Db::open_in_memory()?;
        let note =
            "#flashcards\n# Energy\nWhat is **ATP**::Energy currency\nNADH:::Carries electrons\n";
        add(&db, 1, note, 9)?;
        let asked = || -> Vec<(String, String)> {
            let cards = round(&db, "Bio").unwrap().into_iter();
            cards
                .map(|c| (c.topic, c.question.map(|q| q.answer).unwrap_or_default()))
                .collect()
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        let atp = pair("What is ATP", "Energy currency");
        let nadh = pair("NADH", "Carries electrons");
        let turned = pair("Carries electrons", "NADH");
        assert_eq!(asked(), [atp.clone(), nadh.clone(), turned.clone()]);

        // Each has its own score, and one that didn't go well comes back first.
        save(&db, "Bio", 1, &atp.0, Answer::Knew)?;
        save(&db, "Bio", 1, &turned.0, Answer::Not)?;
        assert_eq!(asked(), [turned, nadh, atp]);

        // What else is in the note is asked about too.
        add(
            &db,
            1,
            &format!("{note}\nCells keep only a little of it in store."),
            1,
        )?;
        let all = round(&db, "Bio")?;
        assert_eq!(all.len(), 4);
        let rest = all.iter().find(|c| c.question.is_none()).unwrap();
        assert!(rest.text.contains("Cells keep") && !rest.text.contains("NADH"));
        Ok(())
    }

    #[test]
    fn asks_for_the_words_in_the_gaps_of_a_sentence() -> Result<()> {
        let db = Db::open_in_memory()?;
        let note = "The {{c1::cell}} makes {{c2::ATP}}\nIts {{c1::wall}} is thick\n";
        add(&db, 1, note, 9)?;
        let asked: Vec<_> = round(&db, "Bio")?.into_iter().map(|c| c.topic).collect();
        // The second gap of a sentence comes last: the first one's question has its answer in it.
        let all = [
            "The […] makes ATP",
            "Its […] is thick",
            "The cell makes […]",
        ];
        assert_eq!(asked, all);
        Ok(())
    }

    #[test]
    fn scores_follow_a_page_that_is_read_better() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, 1, "Osmasis woter moves to where the solt is", 9)?;
        db.save_question("Bio", 1, "Where does water go?", "To the salt")?
            .unwrap();
        save(&db, "Bio", 1, "Where does water go?", Answer::Partly)?;
        save(&db, "Bio", 1, "Osmasis woter moves", Answer::Not)?;
        save(&db, "Bio", 1, "Osmosis", Answer::Knew)?;
        let topics: Vec<_> = db.recalls()?.into_iter().map(|r| r.topic).collect();
        assert_eq!(topics, ["Where does water go?", "Osmosis", "Osmosis"]);
        Ok(())
    }

    const LECTURE: &str = "# Cell biology\nWhat every cell has, and what only plants have.\n\
        ## Membranes\nTwo layers of lipids keep the water out.\n\
        ## Mitochondria\nThey make most of the ATP a cell uses.\n\
        ## Ribosomes ??\nThey build proteins from mRNA.\n";

    #[test]
    fn a_long_question_is_known_after_it_was_answered() -> Result<()> {
        let db = Db::open_in_memory()?;
        // The 120th letter of the first question is a space.
        let long = |start: &str| format!("{start}{} the cell?", "why does water ".repeat(9));
        let (first, second) = (long(""), long("So "));
        assert_eq!(first.chars().nth(119), Some(' '));
        let note = format!("Q: {first}\nA: Osmosis\n\nQ: {second}\nA: Pumps\n");
        add(&db, 1, &note, 1)?;
        let card = &round(&db, "Bio")?[0];
        assert!(card.heading.starts_with("why"));
        save(&db, "Bio", 1, &card.topic, Answer::Knew)?;
        assert!(round(&db, "Bio")?[0].heading.starts_with("So"));
        Ok(())
    }

    #[test]
    fn a_long_note_is_asked_about_in_parts() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, 1, LECTURE, 9)?;
        let asked = || -> Vec<String> {
            let cards = round(&db, "Bio").unwrap().into_iter();
            cards.map(|c| c.heading).collect()
        };
        let all = ["Ribosomes ??", "Cell biology", "Membranes", "Mitochondria"];
        assert_eq!(asked(), all);
        let first = &round(&db, "Bio")?[0];
        assert_eq!(first.text, "They build proteins from mRNA.");

        // Each part has its own score, and comes back by it.
        save(&db, "Bio", 1, "Ribosomes ??", Answer::Knew)?;
        save(&db, "Bio", 1, "Membranes", Answer::Not)?;
        let next = ["Membranes", "Cell biology", "Mitochondria", "Ribosomes ??"];
        assert_eq!(asked(), next);

        // A part with a new name takes the score of the old one along. The others keep theirs.
        add(&db, 1, &LECTURE.replace("Membranes", "The membrane"), 1)?;
        save(&db, "Bio", 1, "The membrane", Answer::Knew)?;
        let topics: Vec<_> = db.recalls()?.into_iter().map(|r| r.topic).collect();
        assert_eq!(topics, ["Ribosomes ??", "The membrane", "The membrane"]);
        Ok(())
    }

    #[test]
    fn a_long_note_asks_all_its_questions_and_shows_the_part_they_are_about() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, 1, LECTURE, 9)?;
        for (q, a) in [
            ("Where is most ATP made?", "In the mitochondria"),
            ("What are membranes made of?", "Lipids, in two layers"),
        ] {
            db.save_question("Bio", 1, q, a)?.unwrap();
        }
        let cards = round(&db, "Bio")?;
        let shown: Vec<_> = cards.iter().map(|c| (&*c.heading, &*c.text)).collect();
        assert_eq!(shown[0], ("Ribosomes ??", "They build proteins from mRNA."));
        let atp = "Mitochondria\n\nThey make most of the ATP a cell uses.";
        assert_eq!(shown[1], ("Where is most ATP made?", atp));
        assert_eq!(shown[2].0, "What are membranes made of?");
        assert!(shown[2].1.starts_with("Membranes\n\nTwo layers"));
        Ok(())
    }

    #[test]
    fn parts_with_the_same_name_have_their_own_scores() -> Result<()> {
        let db = Db::open_in_memory()?;
        let summary = "# Summary\nWater moves through it\n# Summary\nSalt does not move";
        add(&db, 1, summary, 9)?;
        add(&db, 2, "# Summary\nEverything about living cells", 9)?;
        let topics: Vec<_> = round(&db, "Bio")?.into_iter().map(|c| c.topic).collect();
        assert_eq!(
            topics,
            [
                "Summary, page 1",
                "Summary, page 1, part 2",
                "Summary, page 2"
            ]
        );
        Ok(())
    }

    #[test]
    fn asks_about_the_note_and_not_its_properties() {
        let note = "---\ntags: [history, exam]\naliases: [Versailles]\n---\n# Treaty of Versailles";
        assert_eq!(heading(note), "Treaty of Versailles");
        assert_eq!(
            heading("---\nA line between two rules\n"),
            "A line between two rules"
        );
    }

    #[test]
    fn asks_about_the_first_real_line() {
        let rows = [
            (
                "[[cell diagram.png]]\nThe cell membrane",
                "The cell membrane",
            ),
            (
                "[cell](img/cell.png)\nThe cell membrane",
                "The cell membrane",
            ),
            (
                "## [Lecture 3](https://example.org/a) Enzymes",
                "Lecture 3 Enzymes",
            ),
            ("See [[Biology/Week 1|week 1]] first", "See week 1 first"),
            ("- [ ] Learn the Krebs cycle", "Learn the Krebs cycle"),
            ("- [-] Learn the Krebs cycle", "Learn the Krebs cycle"),
            ("> [!note] Enzymes", "Enzymes"),
            ("1. **Mitosis** and meiosis", "1. Mitosis and meiosis"),
            ("==Osmosis== moves water", "Osmosis moves water"),
            ("- **Osmosis**: water moves to the salt", "Osmosis"),
            ("**Osmosis:** water moves to the salt", "Osmosis"),
            ("1. ==Osmosis== – water moves", "Osmosis"),
            ("* **Osmosis** = water moves", "Osmosis"),
            ("**Osmosis**:", "Osmosis:"),
            ("**Note:** see the book", "Note: see the book"),
            ("the interval [0, 1]", "the interval [0, 1]"),
            ("2 * 3 * 4 = 24 steps", "2 * 3 * 4 = 24 steps"),
            ("x_1 and x_2 are roots", "x_1 and x_2 are roots"),
            ("## The *cell* cycle ^a1b2c3", "The cell cycle"),
            (
                "## Phases[^1] of _mitosis_ (*short*)",
                "Phases of mitosis (short)",
            ),
            ("~~Old~~ new theory", "Old new theory"),
            ("> [!warning]+ Exam trap", "Exam trap"),
            ("snake_case and a*b*c", "snake_case and a*b*c"),
            ("What __init__ does", "What __init__ does"),
            ("10 ^23 and x ^2", "10 ^23 and x ^2"),
            ("Why $a_1 * b_2 * c$ is *big*", "Why $a_1 * b_2 * c$ is big"),
        ];
        for (page, want) in rows {
            assert_eq!(heading(page), want, "{page}");
        }
    }

    #[test]
    fn a_date_or_a_page_number_is_not_the_topic() {
        let rows = [
            ("Monday, 3 March\nOsmosis", "Osmosis"),
            ("3 March 2026\nOsmosis", "Osmosis"),
            ("March 3, 2026\nOsmosis", "Osmosis"),
            ("Mon 3 Mar\nOsmosis", "Osmosis"),
            ("Date: 3 March\nOsmosis", "Osmosis"),
            ("Page 12\nOsmosis", "Osmosis"),
            ("Page 1 of 9\nOsmosis", "Osmosis"),
            ("Name: ______\nOsmosis", "Osmosis"),
            ("March of the Penguins\nFilm", "March of the Penguins"),
            ("May 1968 in Paris\nStudents", "May 1968 in Paris"),
            ("Page tables in memory\nMaps", "Page tables in memory"),
            ("Sunday effect\nPrices", "Sunday effect"),
        ];
        for (page, want) in rows {
            assert_eq!(heading(page), want, "{page}");
        }
    }

    #[test]
    fn the_number_of_a_lecture_is_not_the_topic() {
        for (page, want) in [
            ("# Lecture 5\n## Osmosis\nWater moves", "Osmosis"),
            ("Week 03 - Day 2\nOsmosis", "Osmosis"),
            ("Lecture notes, March 3\nOsmosis", "Osmosis"),
            ("# Lecture 5: Osmosis\nWater", "Lecture 5: Osmosis"),
            (
                "18.02 Lecture 3. – Tue, Sept 11, 2007\n\nOsmosis",
                "Osmosis",
            ),
            ("Lecture 6\nHandouts: PS5 and PS6.\n\nOsmosis.", "Osmosis."),
            ("Handouts: PS5 and PS6.", "Handouts: PS5 and PS6."),
            ("Unit circle\nsin and cos", "Unit circle"),
            // It is all there is.
            ("# Lecture 5\n", "Lecture 5"),
            ("#bio\n# Lecture 5\n---\n3 March", "Lecture 5"),
        ] {
            assert_eq!(heading(page), want, "{page}");
        }
    }

    #[test]
    fn a_tag_or_a_comment_is_not_the_topic() {
        let rows = [
            ("#biology #exam\n# Osmosis", "Osmosis"),
            ("[toc]\n# Osmosis", "Osmosis"),
            ("<!-- made in 2026 -->\n# Osmosis", "Osmosis"),
            ("# R&amp;D&nbsp;costs", "R&D costs"),
            (
                "Mitosis::Division of the nucleus",
                "Mitosis: Division of the nucleus",
            ),
            (":::note\nOsmosis moves water\n:::", "Osmosis moves water"),
            ("%% to do %%\n# Osmosis", "Osmosis"),
            ("```python\nx = 1\n```\nLoops", "Loops"),
            ("#1 rule of osmosis", "1 rule of osmosis"),
            ("# Osmosis", "Osmosis"),
            ("Read [toc] first", "Read [toc] first"),
        ];
        for (page, want) in rows {
            assert_eq!(heading(page), want, "{page}");
        }
    }

    #[test]
    fn a_test_mixes_the_notebooks_and_reviews_none() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (notebook, pages) in [("Bio", 12), ("Maths", 2), ("Law", 1)] {
            for page in 1..=pages {
                let input = PageInput {
                    notebook,
                    source_path: notebook,
                    page,
                    text: &format!("# {notebook} {page}\nSomething to remember here"),
                    image_path: None,
                    flagged: false,
                    handwritten: false,
                    fingerprint: "",
                };
                db.upsert_page(&input, Utc::now() - Duration::days(9))?;
            }
        }
        let books = ["Law", "Bio", "Maths", "Empty"].map(String::from);
        let asked = |db: &Db| -> Vec<String> {
            let cards = test(db, &books).unwrap().into_iter();
            cards.map(|c| c.topic).collect()
        };
        let first = asked(&db);
        assert_eq!(
            first[..5],
            ["Law 1", "Bio 1", "Maths 1", "Bio 2", "Maths 2"]
        );
        assert_eq!(first.len(), TEST);
        let studied = db.study_times()?.len();
        score(&db, "Bio", 1, "Bio 1", Answer::Knew)?;
        score(&db, "Bio", 9, "Bio 9", Answer::Not)?;
        assert_eq!(db.study_times()?.len(), studied);
        // What went wrong comes back, what went well makes room.
        let next = asked(&db);
        assert_eq!(next[..2], ["Bio 9", "Law 1"]);
        assert!(!next.contains(&"Bio 1".to_string()));
        Ok(())
    }

    #[test]
    fn a_sign_of_chinese_says_more_than_a_letter() {
        let count = |text| letters(text, char::is_alphanumeric);
        assert!(count("细胞\n细胞是所有生命的基本单位。") >= ALMOST_EMPTY);
        assert!(count("Lecture 5, 12 March") < ALMOST_EMPTY);
        assert_eq!(count("αβγ 12"), 5);
    }

    #[test]
    fn the_heading_is_the_first_line_that_says_something() {
        assert_eq!(heading("12\n\n## **Cell division**\nmore"), "Cell division");
        assert_eq!(heading("$$\n= 3\n$$"), "");
        assert_eq!(
            heading("$$\n\\begin{aligned}\nc &= d\n\\end{aligned}\n$$\nForces"),
            "Forces"
        );
        assert_eq!(heading("$$F = ma$$"), "F = ma");
        assert_eq!(
            heading("∫_0^1 f(x) and lim_(x→0) x"),
            "∫_0^1 f(x) and lim_(x→0) x"
        );
        assert_eq!(heading("_Cells_ and a |_b_| c"), "Cells and a |b| c");
        assert_eq!(heading("# pH\nHow sour it is"), "pH");
        assert_eq!(heading("pH\nHow sour it is"), "How sour it is");
        assert_eq!(heading("细胞\n细胞是生命的基本单位"), "细胞");
        assert_eq!(heading("# 세포\n모든 생물"), "세포");
        assert_eq!(heading("é1\nthe rest"), "the rest");
        assert_eq!(heading("# G\n```mermaid\ngraph TD\n```"), "graph TD");
        assert_eq!(
            heading("$$\n\\begin{aligned}\nF &= ma\n\\end{aligned}\n$$\nForce"),
            "F = ma"
        );
        assert_eq!(heading("# Energy $E = mc^2$"), "Energy $E = mc^2$");
        assert_eq!(heading("$x^2$ and $y^2$"), "$x^2$ and $y^2$");
        for (line, says) in [
            (
                "## [[Krebs cycle|Citric acid cycle]] ??",
                "Citric acid cycle ??",
            ),
            ("- **ATP** from [[Glycolysis]]", "ATP from Glycolysis"),
            ("[Lecture 4](https://uni.edu/bio)", "Lecture 4"),
            ("![[cell.png]]\nThe cell", "The cell"),
            // Handwriting, the way the reader writes it down.
            ("# Malus[?]' law[?]", "Malus' law"),
            ("$E = mc^2$[?]", "E = mc^2"),
            ("![Light → polariser]\nMalus' law", "Malus' law"),
            ("[Diagram: a cell]\nCells", "Cells"),
            ("![A triangle ABC]", "A triangle ABC"),
            ("[Diagram: a cell]", "Diagram: a cell"),
            (
                "| Acid | Where |\n|---|---|\n| Citric | lemons |",
                "Acid · Where",
            ),
            (
                "<table><tr><th>Acid</th><th>Where</th></tr></table>",
                "Acid · Where",
            ),
            (
                "| causes? | **The wall**<br>built in 1961 |\n| --- | --- |",
                "causes? · The wall",
            ),
            ("|abs| + |more|", "|abs| + |more|"),
            ("![A cell](cell.png)\nThe cell", "The cell"),
            (
                "<details>\n<summary><b>Parsing</b> it</summary>",
                "Parsing it",
            ),
            (
                "When a < b and f[x](y) > c, 5! is [big]",
                "When a < b and f[x](y) > c, 5! is [big]",
            ),
        ] {
            assert_eq!(heading(line), says, "{line}");
        }
        let long = heading(&"mitosis ".repeat(20));
        let question = format!(
            "Why is {}here? Or not? Because. Is it",
            "mitosis ".repeat(12)
        );
        let asked = format!("Why is {}here? Or not?", "mitosis ".repeat(12));
        assert_eq!(heading(&question), asked);
        assert_eq!(without_continued("Transport (cont.)"), "Transport");
        assert_eq!(without_continued("Salt (NaCl)"), "Salt (NaCl)");
        assert!(long.ends_with("mitosis…") && long.chars().count() <= LONGEST_HEADING + 1);
    }
}
