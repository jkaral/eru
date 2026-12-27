//! Practising in eru's own window: a page from the student's notes with its writing covered. They
//! say what they remember, uncover it, and say how it went. That is saved like the scores AI apps
//! give, so it decides what comes back sooner.

use std::collections::HashMap;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::db::{Db, Recall};
use crate::ingest::is_flagged;
use crate::review::{SHAKY, SOLID};

/// How many pages one round has. Short enough to finish.
const ROUND: usize = 5;
/// Pages with fewer letters than this say too little to ask about.
const ALMOST_EMPTY: usize = 25;
const LONGEST_HEADING: usize = 80;

#[derive(Debug, Serialize)]
pub struct Card {
    pub page: i64,
    /// What is shown before the page is uncovered.
    pub heading: String,
    /// What the score is saved under. No two pages have the same.
    pub topic: String,
    /// The rest of a typed page. A handwritten one has its picture.
    pub text: String,
    pub image: Option<String>,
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

/// The pages of a notebook to practise now: first what the student marked or was shaky on, then what
/// they never practised, then what they practised longest ago.
pub fn round(db: &Db, notebook: &str) -> Result<Vec<Card>> {
    let mut last: HashMap<i64, (DateTime<Utc>, i64)> = HashMap::new();
    for r in db.recalls()? {
        if let (true, Some(page)) = (r.notebook == notebook, r.page) {
            last.insert(page, (r.at, r.confidence));
        }
    }
    let mut pages = db.read_pages(notebook, 1, i64::MAX)?;
    pages.retain(|p| p.text.chars().filter(|c| c.is_alphanumeric()).count() >= ALMOST_EMPTY);
    pages.dedup_by_key(|p| p.page);
    let headings: Vec<String> = pages.iter().map(|p| heading(&p.text)).collect();
    let mut cards: Vec<_> = pages
        .into_iter()
        .zip(&headings)
        .map(|(p, name)| {
            let seen = last.get(&p.page);
            let order = match seen {
                Some((_, sure)) if *sure < SHAKY => 0,
                Some((_, sure)) if *sure < SOLID && is_flagged(&p.text) => 0,
                None if is_flagged(&p.text) => 0,
                None => 1,
                Some(_) => 2,
            };
            let same = headings.iter().filter(|h| *h == name).count() > 1;
            let topic = match name.as_str() {
                "" => format!("Page {}", p.page),
                name if same => format!("{name}, page {}", p.page),
                name => name.to_string(),
            };
            let when = seen.map(|(at, _)| *at);
            let card = Card {
                page: p.page,
                heading: name.clone(),
                topic,
                text: if p.image_path.is_some() {
                    String::new()
                } else {
                    p.text
                },
                image: p.image_path,
            };
            (order, when, card)
        })
        .collect();
    cards.sort_by_key(|(order, when, card)| (*order, *when, card.page));
    Ok(cards.into_iter().take(ROUND).map(|(.., c)| c).collect())
}

/// Save how it went. It also counts as a review of the notebook.
pub fn save(db: &Db, notebook: &str, page: i64, topic: &str, answer: Answer) -> Result<()> {
    let topic = topic.trim();
    if topic.is_empty() || db.read_pages(notebook, page, page)?.is_empty() {
        bail!("This page isn't in your notes any more.");
    }
    let now = Utc::now();
    db.save_recall(&Recall {
        at: now,
        app: "eru".into(),
        notebook: notebook.into(),
        page: Some(page),
        topic: topic.chars().take(120).collect(),
        confidence: answer.confidence(),
        note: String::new(),
    })?;
    db.mark_reviewed(notebook, now)
}

/// The first line that says something, without Markdown and LaTeX around it.
fn heading(text: &str) -> String {
    let line = text
        .lines()
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || "#*_$>-•=".contains(c)))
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
    fn the_heading_is_the_first_line_that_says_something() {
        assert_eq!(heading("12\n\n## **Cell division**\nmore"), "Cell division");
        assert_eq!(heading("$$\n= 3\n$$"), "");
        let long = heading(&"mitosis ".repeat(20));
        assert!(long.ends_with("mitosis…") && long.chars().count() <= LONGEST_HEADING + 1);
    }
}
