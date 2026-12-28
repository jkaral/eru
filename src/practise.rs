//! Practising in eru's own window: a page from the student's notes with its writing covered. They
//! say what they remember, uncover it, and say how it went. That is saved like the scores AI apps
//! give, so it decides what comes back sooner. AI apps can leave questions here, which are asked
//! without them later.

use std::collections::HashMap;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::db::{Db, Recall};
use crate::ingest::is_flagged;
use crate::office;
use crate::review::{SHAKY, SOLID};
use crate::typed::without_properties;

/// How many pages one round has. Short enough to finish.
const ROUND: usize = 5;
/// And in a practice test.
const TEST: usize = 10;
/// Pages with fewer letters than this say too little to ask about.
const ALMOST_EMPTY: usize = 25;
const LONGEST_HEADING: usize = 80;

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
    /// What the score is saved under. No two pages or questions have the same.
    pub topic: String,
    /// The rest of a typed page. A handwritten one has its picture.
    pub text: String,
    pub image: Option<String>,
    /// A question an AI app wrote, with its answer.
    pub question: Option<Question>,
}

/// A question about one page, kept to be asked again.
#[derive(Debug, Clone, Serialize)]
pub struct Question {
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

/// Every page of a notebook that can be practised, with how soon it should be: first what the student marked or was shaky on, then what they
/// never practised, then what they practised longest ago. A page with questions is asked about with
/// one of them.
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
    let mut questions: HashMap<i64, Vec<Question>> = HashMap::new();
    for q in db.questions(notebook)? {
        questions.entry(q.page).or_default().push(q);
    }
    let mut pages = db.read_pages(notebook, 1, i64::MAX)?;
    pages.retain(|p| {
        questions.contains_key(&p.page)
            || p.text.chars().filter(|c| c.is_alphanumeric()).count() >= ALMOST_EMPTY
    });
    pages.dedup_by_key(|p| p.page);
    let headings: Vec<String> = pages.iter().map(|p| heading(&p.text)).collect();
    let mut cards = vec![];
    for (p, name) in pages.into_iter().zip(&headings) {
        let marked = is_flagged(&p.text);
        let same = headings.iter().filter(|h| *h == name).count() > 1;
        let topic = match name.as_str() {
            "" => format!("Page {}", p.page),
            name if same => format!("{name}, page {}", p.page),
            name => name.to_string(),
        };
        let seen_of = |q: &Question| by_topic.get(&(p.page, short(&q.question).to_lowercase()));
        // The question whose turn it is.
        let question = questions.remove(&p.page).and_then(|all| {
            all.into_iter().min_by_key(|q| {
                let seen = seen_of(q);
                (order(seen, false), seen.map(|s| s.0), q.id)
            })
        });
        let seen = question.as_ref().map_or(by_page.get(&p.page), seen_of);
        cards.push((
            order(seen, marked),
            seen.map(|s| s.0),
            Card {
                notebook: notebook.into(),
                page: p.page,
                heading: question
                    .as_ref()
                    .map_or(name.clone(), |q| q.question.clone()),
                topic: question.as_ref().map_or(topic, |q| short(&q.question)),
                // The picture of a slide has only what isn't in its text.
                text: if p.image_path.is_some() && !office::has_pictures(&p.text) {
                    String::new()
                } else {
                    p.text
                },
                image: p.image_path,
                question,
            },
        ));
    }
    cards.sort_by_key(|(order, when, card)| (*order, *when, card.page));
    Ok(cards)
}

/// How soon a page should be practised, when it last was, and the page.
type Turn = (u8, Option<DateTime<Utc>>, Card);

/// What a score is saved under is never longer than this.
fn short(topic: &str) -> String {
    topic.chars().take(120).collect()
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
            return Ok(Err(format!("{notebook} has no page {page}.")));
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
    fn rename_page_scores(&self, notebook: &str, page: i64, topic: &str) -> Result<()> {
        let asked: Vec<String> = self
            .questions(notebook)?
            .iter()
            .filter(|q| q.page == page)
            .map(|q| short(&q.question).to_lowercase())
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
        for old in before.iter().filter(|t| !asked.contains(&t.to_lowercase())) {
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

/// The first line that says something, without Markdown and LaTeX around it.
fn heading(text: &str) -> String {
    let line = without_properties(text)
        .lines()
        .map(plain_line)
        .find(|l| l.chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .unwrap_or_default();
    let mut short: String = line.chars().take(LONGEST_HEADING).collect();
    if short.len() < line.len() {
        // Not in the middle of a word.
        if let Some(end) = short.rfind(' ') {
            short.truncate(end);
        }
        short.push('…');
    }
    short
}

/// One line of a note, with pictures, links and marks taken off. Empty when the line is only a picture.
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
        {
            s = rest.to_string();
            continue;
        }
        if let Some(rest) = t.strip_prefix("[!")
            && let Some(end) = rest.find(']')
        {
            let tag = &rest[..end];
            if !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                s = rest[end + 1..].to_string();
                continue;
            }
        }
        break;
    }
    if picture_line(s.trim()) {
        return String::new();
    }
    s = marks_off(&s);
    s.trim_matches(|c: char| c.is_whitespace() || "#*_$>-•=".contains(c))
        .to_string()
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
                if !text.contains('[') && !url.contains('(') {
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
            ("> [!note] Enzymes", "Enzymes"),
            ("1. **Mitosis** and meiosis", "1. Mitosis and meiosis"),
            ("==Osmosis== moves water", "Osmosis moves water"),
            ("the interval [0, 1]", "the interval [0, 1]"),
            ("2 * 3 * 4 = 24 steps", "2 * 3 * 4 = 24 steps"),
            ("x_1 and x_2 are roots", "x_1 and x_2 are roots"),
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
    fn the_heading_is_the_first_line_that_says_something() {
        assert_eq!(heading("12\n\n## **Cell division**\nmore"), "Cell division");
        assert_eq!(heading("$$\n= 3\n$$"), "");
        let long = heading(&"mitosis ".repeat(20));
        assert!(long.ends_with("mitosis…") && long.chars().count() <= LONGEST_HEADING + 1);
    }
}
