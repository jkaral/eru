//! The SQLite store: pages, their revision history, edit events and keyword search.

use std::path::Path;

use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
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
        let mut pages: std::collections::HashSet<i64> = Default::default();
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

    /// Page count, total revisions and the best page image (most revised handwritten page)
    /// for one notebook.
    pub fn notebook_card(&self, notebook: &str) -> Result<(i64, i64, Option<String>)> {
        let (pages, revisions): (i64, i64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(revisions), 0) FROM pages WHERE notebook = ?1",
            params![notebook],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let image = self
            .conn
            .query_row(
                "SELECT image_path FROM pages WHERE notebook = ?1 AND image_path IS NOT NULL
                 ORDER BY revisions DESC, page LIMIT 1",
                params![notebook],
                |r| r.get(0),
            )
            .optional()?;
        Ok((pages, revisions, image))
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
}
