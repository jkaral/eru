//! The SQLite store: pages, their revision history, edit events and keyword search.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

pub struct Db {
    conn: Connection,
}

/// One page of a notebook as eru understands it.
pub struct PageInput<'a> {
    pub notebook: &'a str,
    pub source_path: &'a str,
    pub page: i64,
    pub text: &'a str,
    pub image_path: Option<&'a str>,
    pub flagged: bool,
    /// The text came from reading handwriting, not from a text layer.
    pub handwritten: bool,
    /// Extra content that defines whether the page changed (e.g. the page image's hash).
    pub fingerprint: &'a str,
}

#[derive(Debug, Serialize)]
pub struct SearchHit {
    pub notebook: String,
    pub page: i64,
    pub snippet: String,
    pub image_path: Option<String>,
    pub handwritten: bool,
}

#[derive(Debug, Serialize)]
pub struct StudySession {
    pub notebook: String,
    pub started: DateTime<Utc>,
    pub ended: DateTime<Utc>,
    pub minutes: i64,
    pub pages_touched: usize,
}

#[derive(Debug, Serialize)]
pub struct Neglected {
    pub notebook: String,
    pub last_touched: DateTime<Utc>,
    pub days_ago: i64,
}

#[derive(Debug, Serialize)]
pub struct WeakSpot {
    pub notebook: String,
    pub page: i64,
    pub revisions: i64,
    pub flagged: bool,
    pub snippet: String,
}

/// One notebook, for the notebook list and the card stack.
#[derive(Debug, Serialize)]
pub struct Notebook {
    pub notebook: String,
    pub pages: i64,
    pub handwritten: i64,
    pub revisions: i64,
    pub last_touched: String,
    /// The image of its most revised page, if it has page images.
    pub image: Option<String>,
}

/// Where a notebook stands in its review schedule.
#[derive(Debug, Serialize)]
pub struct Review {
    pub notebook: String,
    pub last_studied: DateTime<Utc>,
    pub days_ago: i64,
    /// Days past the date it should have been looked at again (0 = due today).
    pub overdue: i64,
    /// On how many different days it was studied so far.
    pub times: usize,
}

/// Days to wait after the 1st, 2nd, 3rd... day of study before looking at a notebook again.
const REVIEW_AFTER: [i64; 6] = [1, 3, 7, 14, 30, 60];
/// Notebooks untouched for longer than this are finished courses, not overdue reviews.
const REVIEW_WINDOW: i64 = 120;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS pages (
    id           INTEGER PRIMARY KEY,
    notebook     TEXT NOT NULL,
    source_path  TEXT NOT NULL,
    page         INTEGER NOT NULL,
    text         TEXT NOT NULL,
    hash         TEXT NOT NULL,
    image_path   TEXT,
    flagged      INTEGER NOT NULL DEFAULT 0,
    handwritten  INTEGER NOT NULL DEFAULT 0,
    revisions    INTEGER NOT NULL DEFAULT 1,
    first_seen   TEXT NOT NULL,
    last_changed TEXT NOT NULL,
    UNIQUE (source_path, page)
);
CREATE TABLE IF NOT EXISTS events (
    page_id INTEGER NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    at      TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS events_at ON events(at);
CREATE TABLE IF NOT EXISTS files (
    source_path TEXT PRIMARY KEY,
    size        INTEGER NOT NULL,
    modified    INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS reviews (
    notebook TEXT NOT NULL,
    at       TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS read_cache (
    image_hash TEXT NOT NULL,
    reader     TEXT NOT NULL,
    text       TEXT NOT NULL,
    PRIMARY KEY (image_hash, reader)
);
CREATE VIRTUAL TABLE IF NOT EXISTS pages_fts USING fts5(
    text, content='pages', content_rowid='id', tokenize='porter unicode61'
);
CREATE TRIGGER IF NOT EXISTS pages_ai AFTER INSERT ON pages BEGIN
    INSERT INTO pages_fts(rowid, text) VALUES (new.id, new.text);
END;
CREATE TRIGGER IF NOT EXISTS pages_ad AFTER DELETE ON pages BEGIN
    INSERT INTO pages_fts(pages_fts, rowid, text) VALUES ('delete', old.id, old.text);
END;
CREATE TRIGGER IF NOT EXISTS pages_au AFTER UPDATE OF text ON pages BEGIN
    INSERT INTO pages_fts(pages_fts, rowid, text) VALUES ('delete', old.id, old.text);
    INSERT INTO pages_fts(rowid, text) VALUES (new.id, new.text);
END;
"#;

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=10000;",
        )?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    /// Store a page. Returns true when it is new or its content changed,
    /// in which case an edit event is recorded for study tracking.
    pub fn upsert_page(&self, p: &PageInput, at: DateTime<Utc>) -> Result<bool> {
        let mut hasher = blake3::Hasher::new();
        hasher
            .update(p.text.as_bytes())
            .update(b"\0")
            .update(p.fingerprint.as_bytes());
        let hash = hasher.finalize().to_hex().to_string();
        let now = at.to_rfc3339();
        let existing: Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT id, hash FROM pages WHERE source_path = ?1 AND page = ?2",
                params![p.source_path, p.page],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;

        let id = match existing {
            Some((_, old)) if old == hash => return Ok(false),
            Some((id, _)) => {
                self.conn.execute(
                    "UPDATE pages SET text=?1, hash=?2, image_path=?3, flagged=?4,
                     revisions=revisions+1, last_changed=?5, notebook=?6, handwritten=?7 WHERE id=?8",
                    params![p.text, hash, p.image_path, p.flagged, now, p.notebook, p.handwritten, id],
                )?;
                id
            }
            None => {
                self.conn.execute(
                    "INSERT INTO pages (notebook, source_path, page, text, hash, image_path,
                     flagged, handwritten, first_seen, last_changed)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)",
                    params![
                        p.notebook,
                        p.source_path,
                        p.page,
                        p.text,
                        hash,
                        p.image_path,
                        p.flagged,
                        p.handwritten,
                        now
                    ],
                )?;
                self.conn.last_insert_rowid()
            }
        };
        self.conn.execute(
            "INSERT INTO events (page_id, at) VALUES (?1, ?2)",
            params![id, now],
        )?;
        Ok(true)
    }

    /// Remove pages of a file beyond its current page count (pages were deleted).
    pub fn trim_pages(&self, source_path: &str, page_count: i64) -> Result<()> {
        self.conn.execute(
            "DELETE FROM pages WHERE source_path = ?1 AND page > ?2",
            params![source_path, page_count],
        )?;
        Ok(())
    }

    pub fn remove_file(&self, source_path: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM pages WHERE source_path = ?1",
            params![source_path],
        )?;
        self.conn.execute(
            "DELETE FROM files WHERE source_path = ?1",
            params![source_path],
        )?;
        Ok(())
    }

    /// Was this file indexed before with the same size and modification time?
    pub fn file_unchanged(&self, source_path: &str, size: i64, modified: i64) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM files WHERE source_path = ?1 AND size = ?2 AND modified = ?3",
                params![source_path, size, modified],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn mark_file(&self, source_path: &str, size: i64, modified: i64) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO files (source_path, size, modified) VALUES (?1, ?2, ?3)",
            params![source_path, size, modified],
        )?;
        Ok(())
    }

    pub fn cached_read(&self, image_hash: &str, reader: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT text FROM read_cache WHERE image_hash = ?1 AND reader = ?2",
                params![image_hash, reader],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn store_read(&self, image_hash: &str, reader: &str, text: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO read_cache (image_hash, reader, text) VALUES (?1, ?2, ?3)",
            params![image_hash, reader, text],
        )?;
        Ok(())
    }

    /// How many indexed pages are handwritten, and how many of those have no text yet.
    pub fn handwriting_counts(&self) -> Result<(i64, i64)> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(trim(text) = ''), 0) FROM pages WHERE handwritten = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    pub fn page_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM pages", [], |r| r.get(0))?)
    }

    /// Keyword search, best matches first.
    pub fn search(&self, query: &str, limit: i64) -> Result<Vec<SearchHit>> {
        let fts_query = to_fts_query(query);
        if fts_query.is_empty() {
            return Ok(vec![]);
        }
        let mut stmt = self.conn.prepare(
            "SELECT p.notebook, p.page, snippet(pages_fts, 0, '**', '**', ' … ', 24), p.image_path,
                    p.handwritten
             FROM pages_fts JOIN pages p ON p.id = pages_fts.rowid
             WHERE pages_fts MATCH ?1 ORDER BY bm25(pages_fts) LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![fts_query, limit], |r| {
            Ok(SearchHit {
                notebook: r.get(0)?,
                page: r.get(1)?,
                snippet: r.get(2)?,
                image_path: r.get(3)?,
                handwritten: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Group edit events since `since` into study sessions per notebook.
    pub fn sessions(&self, since: DateTime<Utc>, gap_minutes: i64) -> Result<Vec<StudySession>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.notebook, e.at, e.page_id FROM events e JOIN pages p ON p.id = e.page_id
             WHERE e.at >= ?1 ORDER BY p.notebook, e.at",
        )?;
        let events = stmt
            .query_map(params![since.to_rfc3339()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let gap = Duration::minutes(gap_minutes);
        let mut out: Vec<StudySession> = vec![];
        let mut pages: HashSet<i64> = Default::default();
        for (notebook, at, page_id) in events {
            let at = DateTime::parse_from_rfc3339(&at)?.with_timezone(&Utc);
            match out.last_mut() {
                Some(s) if s.notebook == notebook && at - s.ended <= gap => {
                    s.ended = at;
                    pages.insert(page_id);
                    s.pages_touched = pages.len();
                }
                _ => {
                    pages.clear();
                    pages.insert(page_id);
                    out.push(StudySession {
                        notebook,
                        started: at,
                        ended: at,
                        minutes: 0,
                        pages_touched: 1,
                    });
                }
            }
        }
        for s in &mut out {
            // A single edit still counts as a few minutes of study.
            s.minutes = (s.ended - s.started).num_minutes().max(5);
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.started));
        Ok(out)
    }

    /// Notebooks not touched for at least `days` days, oldest first.
    pub fn neglected(&self, days: i64, now: DateTime<Utc>) -> Result<Vec<Neglected>> {
        let mut stmt = self
            .conn
            .prepare("SELECT notebook, MAX(last_changed) FROM pages GROUP BY notebook")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut out = vec![];
        for (notebook, last) in rows {
            let last = DateTime::parse_from_rfc3339(&last)?.with_timezone(&Utc);
            let days_ago = (now - last).num_days();
            if days_ago >= days {
                out.push(Neglected {
                    notebook,
                    last_touched: last,
                    days_ago,
                });
            }
        }
        out.sort_by_key(|n| std::cmp::Reverse(n.days_ago));
        Ok(out)
    }

    /// Every notebook, most recently changed first.
    pub fn notebooks(&self) -> Result<Vec<Notebook>> {
        let mut stmt = self.conn.prepare(
            "SELECT notebook, COUNT(*), SUM(handwritten), SUM(revisions), MAX(last_changed),
                    (SELECT image_path FROM pages i WHERE i.notebook = p.notebook
                     AND image_path IS NOT NULL ORDER BY revisions DESC, page LIMIT 1)
             FROM pages p GROUP BY notebook ORDER BY MAX(last_changed) DESC, notebook",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Notebook {
                notebook: r.get(0)?,
                pages: r.get(1)?,
                handwritten: r.get(2)?,
                revisions: r.get(3)?,
                last_touched: r.get(4)?,
                image: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// How many pages were first seen since `since`.
    pub fn pages_added(&self, since: DateTime<Utc>) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM pages WHERE first_seen >= ?1",
            params![since.to_rfc3339()],
            |r| r.get(0),
        )?)
    }

    /// How many pages are marked for review, and how many others were revised a lot.
    pub fn weak_counts(&self, min_revisions: i64) -> Result<(i64, i64)> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(flagged = 1), 0),
                    COALESCE(SUM(flagged = 0 AND revisions >= ?1), 0) FROM pages",
            params![min_revisions],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// Record that the user went over a notebook without editing it.
    pub fn mark_reviewed(&self, notebook: &str, at: DateTime<Utc>) -> Result<()> {
        self.conn.execute(
            "INSERT INTO reviews (notebook, at) SELECT ?1, ?2
             WHERE EXISTS (SELECT 1 FROM pages WHERE notebook = ?1)",
            params![notebook, at.to_rfc3339()],
        )?;
        Ok(())
    }

    /// Every edit and review: which notebook, and when.
    pub fn study_times(&self) -> Result<Vec<(String, DateTime<Utc>)>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.notebook, e.at FROM events e JOIN pages p ON p.id = e.page_id
             UNION SELECT notebook, at FROM reviews
             WHERE notebook IN (SELECT notebook FROM pages)",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(n, at)| Ok((n, DateTime::parse_from_rfc3339(&at)?.with_timezone(&Utc))))
            .collect()
    }

    /// Is this path one of eru's own page images?
    pub fn is_page_image(&self, path: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM pages WHERE image_path = ?1 LIMIT 1",
                params![path],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Pages revised often or marked for review, most worrying first.
    pub fn weak_spots(&self, min_revisions: i64, limit: i64) -> Result<Vec<WeakSpot>> {
        let mut stmt = self.conn.prepare(
            "SELECT notebook, page, revisions, flagged, substr(text, 1, 240) FROM pages
             WHERE revisions >= ?1 OR flagged = 1
             ORDER BY flagged DESC, revisions DESC, last_changed DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![min_revisions, limit], |r| {
            Ok(WeakSpot {
                notebook: r.get(0)?,
                page: r.get(1)?,
                revisions: r.get(2)?,
                flagged: r.get(3)?,
                snippet: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

/// Notebooks due for another look, most overdue first. The wait grows each day a notebook is
/// studied, as in spaced repetition.
pub fn reviews_due<Tz: TimeZone>(
    times: &[(String, DateTime<Utc>)],
    now: DateTime<Utc>,
    tz: &Tz,
) -> Vec<Review> {
    let mut by_notebook: HashMap<&str, (DateTime<Utc>, HashSet<NaiveDate>)> = HashMap::new();
    for (notebook, at) in times {
        let (last, days) = by_notebook
            .entry(notebook)
            .or_insert_with(|| (*at, HashSet::new()));
        *last = (*last).max(*at);
        days.insert(at.with_timezone(tz).date_naive());
    }
    let today = now.with_timezone(tz).date_naive();
    let mut out: Vec<Review> = by_notebook
        .into_iter()
        .filter_map(|(notebook, (last, days))| {
            let days_ago = (today - last.with_timezone(tz).date_naive()).num_days();
            let wait = REVIEW_AFTER[days.len().min(REVIEW_AFTER.len()) - 1];
            (days_ago >= wait && days_ago <= REVIEW_WINDOW).then(|| Review {
                notebook: notebook.to_string(),
                last_studied: last,
                days_ago,
                overdue: days_ago - wait,
                times: days.len(),
            })
        })
        .collect();
    out.sort_by(|a, b| (b.overdue, &a.notebook).cmp(&(a.overdue, &b.notebook)));
    out
}

/// Days studied in a row up to today, and the longest run ever. Not having studied yet today
/// doesn't end the streak.
pub fn streak(days: &BTreeSet<NaiveDate>, today: NaiveDate) -> (i64, i64) {
    let (mut best, mut run) = (0, 0);
    let mut previous: Option<NaiveDate> = None;
    for &day in days {
        run = if previous.is_some_and(|p| p.succ_opt() == Some(day)) {
            run + 1
        } else {
            1
        };
        best = best.max(run);
        previous = Some(day);
    }
    let current = match previous {
        Some(p) if (today - p).num_days() <= 1 => run,
        _ => 0,
    };
    (current, best)
}

/// Turn free text into a safe FTS5 query: each word quoted, any word may match.
fn to_fts_query(q: &str) -> String {
    q.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\""))
        .collect::<Vec<_>>()
        .join(" OR ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page<'a>(text: &'a str, page: i64, flagged: bool) -> PageInput<'a> {
        PageInput {
            notebook: "Algorithms",
            source_path: "/n/alg.pdf",
            page,
            text,
            image_path: None,
            flagged,
            handwritten: false,
            fingerprint: "",
        }
    }

    #[test]
    fn stores_searches_and_tracks_revisions() -> Result<()> {
        let db = Db::open_in_memory()?;
        let t0 = Utc::now();
        assert!(db.upsert_page(&page("Dijkstra uses a priority queue", 1, false), t0)?);
        assert!(!db.upsert_page(&page("Dijkstra uses a priority queue", 1, false), t0)?);
        db.upsert_page(
            &page("Dijkstra uses a min-heap priority queue", 1, false),
            t0,
        )?;
        db.upsert_page(&page("Dijkstra: min-heap, O(E log V)", 1, false), t0)?;
        db.upsert_page(&page("Red-black trees? review", 2, true), t0)?;

        let hits = db.search("dijkstra heap", 5)?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].page, 1);

        let weak = db.weak_spots(3, 10)?;
        assert_eq!(weak[0].page, 2, "flagged pages come first");
        assert_eq!(weak[1].revisions, 3);
        Ok(())
    }

    #[test]
    fn groups_edits_into_sessions() -> Result<()> {
        let db = Db::open_in_memory()?;
        let t0 = Utc::now() - Duration::hours(5);
        db.upsert_page(&page("a", 1, false), t0)?;
        db.upsert_page(&page("b", 2, false), t0 + Duration::minutes(20))?;
        db.upsert_page(&page("c", 3, false), t0 + Duration::hours(3))?;
        let s = db.sessions(t0 - Duration::minutes(1), 30)?;
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].pages_touched, 2);
        assert_eq!(s[1].minutes, 20);
        Ok(())
    }

    #[test]
    fn review_waits_grow_and_marking_reviewed_resets_them() -> Result<()> {
        let db = Db::open_in_memory()?;
        let now = Utc::now();
        db.upsert_page(&page("a", 1, false), now - Duration::days(5))?;
        let due = reviews_due(&db.study_times()?, now, &Utc);
        assert_eq!((due[0].times, due[0].overdue), (1, 4));
        db.mark_reviewed("Algorithms", now - Duration::days(2))?;
        // Studied on two days now, so the wait is 3 days and only 2 have passed.
        assert!(reviews_due(&db.study_times()?, now, &Utc).is_empty());
        db.mark_reviewed("No such notebook", now)?;
        assert_eq!(db.study_times()?.len(), 2);
        Ok(())
    }

    #[test]
    fn counts_streaks() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 3, d).unwrap();
        let days = BTreeSet::from([1, 2, 3, 4, 8, 9].map(day));
        assert_eq!(streak(&days, day(9)), (2, 4));
        assert_eq!(streak(&days, day(10)), (2, 4), "today isn't over yet");
        assert_eq!(streak(&days, day(11)), (0, 4));
        assert_eq!(streak(&BTreeSet::new(), day(1)), (0, 0));
    }
}
