//! Words in a search that are on no page: typed wrong, or written right and misread by eru.
//! The search then also looks for the words in the notes that are spelled almost the same.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::params;

use crate::db::Db;

/// Shorter words have too many others that differ by one letter.
const SHORTEST: usize = 5;
/// From this length on, two letters may be wrong.
const LONG: usize = 8;
/// How many words to try for one that isn't in the notes.
const TRIES: usize = 3;
/// A search has a few words. AI apps sometimes send whole paragraphs, and those find pages anyway.
const MOST: usize = 12;

struct Missing {
    word: Vec<char>,
    /// How many letters may be different.
    allowed: usize,
}

impl Db {
    /// The search, followed by words from the notes for those that are on no page.
    pub fn with_close_words(&self, query: &str) -> Result<String> {
        let mut missing: Vec<Missing> = vec![];
        for word in words(query).take(MOST) {
            let letters = lower(word);
            if letters.len() >= SHORTEST
                && letters.iter().all(|c| c.is_alphabetic())
                && !missing.iter().any(|m| m.word == letters)
                && !self.is_written(word)?
            {
                let allowed = if letters.len() >= LONG { 2 } else { 1 };
                missing.push(Missing {
                    word: letters,
                    allowed,
                });
            }
        }
        if missing.is_empty() {
            return Ok(query.into());
        }
        // For every missing word: the words like it, with how many letters differ and how often
        // they are written.
        let mut close: Vec<HashMap<Vec<char>, (usize, usize)>> =
            vec![HashMap::new(); missing.len()];
        let mut pages = self.conn.prepare("SELECT text FROM pages")?;
        let mut rows = pages.query([])?;
        while let Some(row) = rows.next()? {
            let text = row.get_ref(0)?.as_str()?;
            for word in words(text) {
                for (m, close) in missing.iter().zip(&mut close) {
                    if !could_be(m, word) {
                        continue;
                    }
                    let letters = lower(word);
                    if let Some((_, times)) = close.get_mut(&letters) {
                        *times += 1;
                    } else {
                        let wrong = different(&m.word, &letters);
                        if wrong <= m.allowed {
                            close.insert(letters, (wrong, 1));
                        }
                    }
                }
            }
        }
        let mut out = query.to_string();
        for close in close {
            let Some(least) = close.values().map(|(wrong, _)| *wrong).min() else {
                continue;
            };
            let mut best: Vec<_> = close
                .into_iter()
                .filter(|(_, (wrong, _))| *wrong == least)
                .map(|(word, (_, times))| (times, word))
                .collect();
            best.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            for (_, word) in best.into_iter().take(TRIES) {
                out.push(' ');
                out.extend(word);
            }
        }
        Ok(out)
    }

    /// Is this word, or another form of it, on any page?
    fn is_written(&self, word: &str) -> Result<bool> {
        Ok(self
            .conn
            .prepare_cached("SELECT 1 FROM pages_fts WHERE pages_fts MATCH ?1 LIMIT 1")?
            .exists(params![format!("\"{word}\"")])?)
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

fn lower(word: &str) -> Vec<char> {
    word.chars().flat_map(char::to_lowercase).collect()
}

/// A quick look before counting: hardly anyone gets the first letter wrong, and asking for it
/// keeps "better" from finding "letter".
fn could_be(missing: &Missing, word: &str) -> bool {
    let first = word.chars().next().and_then(|c| c.to_lowercase().next());
    first == missing.word.first().copied()
        && word.chars().count().abs_diff(missing.word.len()) <= missing.allowed
}

/// How many letters are wrong, missing, extra or swapped with the one next to them.
fn different(a: &[char], b: &[char]) -> usize {
    let mut before: Vec<usize> = vec![];
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut now = vec![i];
        for j in 1..=b.len() {
            let wrong = usize::from(a[i - 1] != b[j - 1]);
            let mut least = (last[j] + 1).min(now[j - 1] + 1).min(last[j - 1] + wrong);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(before[j - 2] + 1);
            }
            now.push(least);
        }
        before = std::mem::replace(&mut last, now);
    }
    last[b.len()]
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn notes(pages: &[&str]) -> Db {
        let db = Db::open(Path::new(":memory:")).unwrap();
        for (i, text) in pages.iter().enumerate() {
            let input = crate::db::PageInput {
                notebook: "Notes",
                source_path: "/notes/Notes.md",
                page: i as i64 + 1,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&input, chrono::Utc::now()).unwrap();
        }
        db
    }

    #[test]
    fn counts_wrong_letters() {
        let n = |a, b| different(&lower(a), &lower(b));
        assert_eq!(n("photosynthesis", "photosynthesis"), 0);
        assert_eq!(n("photosinthesis", "Photosynthesis"), 1);
        assert_eq!(n("acceleratoin", "acceleration"), 1);
        assert_eq!(n("mitocondira", "mitochondria"), 2);
        assert_eq!(n("", "abc"), 3);
    }

    #[test]
    fn looks_for_the_word_that_was_meant() {
        let db = notes(&["Acceleration is a change of velocity", "Mitosis\nmeiosis"]);
        let q = |q| db.with_close_words(q).unwrap();
        assert_eq!(q("acceleratoin graph"), "acceleratoin graph acceleration");
        // Words that are there, also in another form, stay alone.
        assert_eq!(q("mitosis accelerating"), "mitosis accelerating");
        // So do words that are simply not in the notes, short words and numbers.
        assert_eq!(
            q("osmosis volcano velo 12345"),
            "osmosis volcano velo 12345"
        );
        assert_eq!(
            q("\"; DROP -- 'velocityy"),
            "\"; DROP -- 'velocityy velocity"
        );
    }

    #[test]
    fn finds_a_page_that_eru_misread() {
        let db = notes(&["The mitochondna make ATP", "Ribosomes make proteins"]);
        let nothing = Path::new("/no/search/model");
        let hits = crate::embed::search(nothing, &db, "mitochondria", None, 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.contains("**mitochondna**"));
    }
}
