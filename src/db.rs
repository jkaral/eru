//! The SQLite store: pages, their revision history, edit events and keyword search.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::added;
use crate::corrections::{self, CORRECTED};
use crate::finding::{plain, short_names, starred, whole, whole_snippet};
use crate::ingest::{is_flagged, settle, unless_it_panics};
use crate::practise::shown::Printed;
use crate::typed::without_properties;
use crate::{history, office, pdftext, practise, typed};
use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;
use unicode_normalization::char::is_combining_mark;

pub struct Db {
    pub(crate) conn: Connection,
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

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub notebook: String,
    pub page: i64,
    pub snippet: String,
    pub image_path: Option<String>,
    pub handwritten: bool,
}

/// Changes to one notebook that came close together. eru sees them when a file is saved or a backup
/// arrives, which can be a whole notebook at once, so this never says how long someone studied.
#[derive(Debug, Serialize)]
pub struct StudySession {
    pub notebook: String,
    pub started: DateTime<Utc>,
    pub ended: DateTime<Utc>,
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
    #[serde(skip)]
    pub text: String,
    /// The page's picture, for eru's own window.
    #[serde(skip)]
    pub image_path: Option<String>,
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

/// One thing to learn, as saved by the user or by an AI app for them.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SavedLesson {
    pub id: i64,
    pub course: String,
    pub title: String,
    /// The notebook with its notes, and which pages of it (all pages when empty).
    pub notebook: Option<String>,
    pub first_page: Option<i64>,
    pub last_page: Option<i64>,
    /// "planned", "learning" or "learned".
    pub status: String,
    /// The day to learn it by, as YYYY-MM-DD.
    pub due: Option<String>,
}

/// What the lesson and progress trackers need to know about one page.
pub struct PageInfo {
    pub notebook: String,
    pub source_path: String,
    pub page: i64,
    pub revisions: i64,
    pub flagged: bool,
    pub last_changed: DateTime<Utc>,
}

/// One full page, for reading a notebook through.
#[derive(Debug, Serialize)]
pub struct PageText {
    pub page: i64,
    pub text: String,
    pub handwritten: bool,
    /// The handwriting wasn't read properly yet: the text is only what the note app recognized.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rough_text: bool,
    /// Which picture the page shows, for `save_reading`. Only for pages with rough text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    #[serde(skip)]
    pub image_path: Option<String>,
    #[serde(skip)]
    pub in_pdf: bool,
}

/// One time an AI app used eru.
#[derive(Debug, Serialize)]
pub struct AgentCall {
    pub at: String,
    pub app: String,
    pub tool: String,
    pub detail: String,
}

/// One AI app's chats that used the notes.
#[derive(Debug, Serialize, PartialEq)]
pub struct Chats {
    pub app: String,
    pub chats: usize,
    pub lookups: usize,
    pub last: DateTime<Utc>,
    /// When each chat started, oldest first.
    pub started: Vec<DateTime<Utc>>,
}

/// How well an AI app thought the user knew something after going over it with them.
#[derive(Debug, Clone, Serialize)]
pub struct Recall {
    pub at: DateTime<Utc>,
    pub app: String,
    pub notebook: String,
    pub page: Option<i64>,
    pub topic: String,
    /// 0 (no idea) to 100 (knows it cold).
    pub confidence: i64,
    pub note: String,
}

/// Kept while the user wants the handwriting read even though they are using the computer.
pub const READ_NOW: &str = "read_now";
/// Kept while Google no longer accepts eru's sign-in.
pub const SIGNED_OUT: &str = "drive_signed_out";
/// Kept with the path of each file that an older eru read, until this one has: its size and when it
/// was changed.
pub const OLDER: &str = "read_by_older:";
/// The ids of the Google Drive folders that Google can't find any more, separated by spaces.
const GONE_FOLDERS: &str = "drive_gone";

/// How many of the AI apps' look-ups to remember.
const KEEP_CALLS: i64 = 20_000;
/// Look-ups by one app with less than this many minutes between them are one chat.
const CHAT_GAP: i64 = 30;

/// Changes to a page that are closer together than this are one time of writing it.
const SAME_SITTING_HOURS: i64 = 3;

/// Did the student write this page (`p`)? Worksheets, exam papers and articles are PDFs with typed
/// text, and slides are the teacher's. Handwriting is the student's own, and so are notes from an
/// app such as Obsidian or Word.
/// A slide with only pictures from someone else on it isn't (see `office::IN_PICTURES`).
const OWN: &str = "((p.handwritten = 1 AND instr(p.text, 'In the pictures:') = 0)
    OR (p.source_path NOT LIKE '%.pdf' AND p.source_path NOT LIKE '%.pptx'
        AND p.source_path NOT LIKE '%.odp'))";
/// Is this page (`p`) in handwriting, as far as the student is told?
const BY_HAND: &str = "(p.handwritten = 1 AND instr(p.text, 'In the pictures:') = 0)";
/// How much more a match counts on those pages. In the made-up notes in `tests/finding`, the page
/// someone looked for came first for 38% of the questions with 1.0, for 69% with 1.25 and for 91%
/// with 1.5. With 2.0, pages that are only printed started to drop.
const OWN_WORDS: f64 = 1.5;
/// How much more a page counts when a word of the search isn't on it, but is in the name of its
/// notebook or course. In the same notes, "<notebook> <word>" found that notebook first for 59% of
/// the words without this, for 85% with 0.5 and for 95% with 1.0. More than that changed nothing.
const IN_NAME: f64 = 1.0;
/// How much more a page of the student counts when the words of a search stand next to each other on
/// it. Their own page came first for 93% of the questions without this and for 95% with 1.0. When it
/// counted for printed pages too, that fell to 83%.
const TOGETHER: f64 = 1.0;
/// How much more a page of the student counts when the search is a heading on it. With 1.5 their own
/// page came first for 97% of the questions, which was 95%, and for all of the ones with a typing
/// mistake, which was 90%.
const HEADING: f64 = 1.5;
const NEAR_THE_TOP: usize = 50;
/// What the score of an agenda or a list of objectives is worth.
const PLAN: f64 = 0.3;
/// How much of the score of a question is for its subject alone.
const SUBJECT: f64 = 0.9;
/// The same for search by meaning, added to a score that is mostly between 0.56 and 0.73.
const OWN_MEANING: f32 = 0.05;

/// Words that say nothing about what someone looks for.
pub const COMMON: &[&str] = &[
    "a", "about", "an", "and", "are", "as", "at", "be", "by", "can", "did", "do", "does", "for",
    "from", "had", "has", "have", "how", "i", "in", "is", "it", "its", "me", "my", "of", "on",
    "or", "our", "should", "so", "that", "the", "their", "there", "these", "they", "this", "to",
    "was", "we", "were", "what", "when", "where", "which", "who", "why", "will", "with", "you",
    "your",
];

/// Words that say what is asked about a subject, and not which: "the function of the Golgi", "where does
/// glycolysis take place". A page about the subject comes before one that only has such a word.
const VAGUE: &[&str] = &[
    "advantage",
    "advantages",
    "affect",
    "affects",
    "benefit",
    "benefits",
    "between",
    "calculate",
    "calculated",
    "call",
    "called",
    "cause",
    "caused",
    "causes",
    "characteristic",
    "characteristics",
    "compare",
    "conjugate",
    "define",
    "definition",
    "describe",
    "difference",
    "differences",
    "different",
    "disadvantage",
    "disadvantages",
    "discovered",
    "during",
    "effect",
    "effects",
    "equation",
    "example",
    "examples",
    "explain",
    "fast",
    "feature",
    "features",
    "find",
    "formula",
    "function",
    "functions",
    "get",
    "gets",
    "give",
    "gives",
    "happen",
    "happened",
    "happens",
    "if",
    "important",
    "invented",
    "involved",
    "keep",
    "keeps",
    "key",
    "kind",
    "kinds",
    "long",
    "made",
    "main",
    "make",
    "makes",
    "many",
    "mean",
    "meaning",
    "means",
    "much",
    "need",
    "needed",
    "occur",
    "occurs",
    "own",
    "part",
    "parts",
    "place",
    "product",
    "products",
    "purpose",
    "reason",
    "reasons",
    "responsible",
    "role",
    "said",
    "say",
    "says",
    "show",
    "side",
    "simple",
    "solve",
    "stage",
    "stages",
    "state",
    "stated",
    "states",
    "step",
    "steps",
    "symptom",
    "symptoms",
    "take",
    "takes",
    "type",
    "types",
    "unit",
    "units",
    "use",
    "used",
    "uses",
    "using",
    "way",
    "ways",
    "work",
    "works",
];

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
    behind       TEXT NOT NULL DEFAULT '',
    revisions    INTEGER NOT NULL DEFAULT 1,
    first_seen   TEXT NOT NULL,
    last_changed TEXT NOT NULL,
    UNIQUE (source_path, page)
);
CREATE INDEX IF NOT EXISTS pages_notebook ON pages(notebook);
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
CREATE TABLE IF NOT EXISTS lessons (
    id         INTEGER PRIMARY KEY,
    course     TEXT NOT NULL COLLATE NOCASE,
    title      TEXT NOT NULL COLLATE NOCASE,
    notebook   TEXT,
    first_page INTEGER,
    last_page  INTEGER,
    status     TEXT NOT NULL,
    due        TEXT,
    UNIQUE (course, title)
);
CREATE TABLE IF NOT EXISTS agent_calls (
    id     INTEGER PRIMARY KEY,
    at     TEXT NOT NULL,
    app    TEXT NOT NULL,
    tool   TEXT NOT NULL,
    detail TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS read_cache (
    image_hash TEXT NOT NULL,
    reader     TEXT NOT NULL,
    text       TEXT NOT NULL,
    PRIMARY KEY (image_hash, reader)
);
CREATE TABLE IF NOT EXISTS asked (
    notebook TEXT NOT NULL,
    page     INTEGER NOT NULL,
    PRIMARY KEY (notebook, page)
);
CREATE TABLE IF NOT EXISTS kept (
    name  TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS recalls (
    id         INTEGER PRIMARY KEY,
    at         TEXT NOT NULL,
    app        TEXT NOT NULL,
    notebook   TEXT NOT NULL,
    page       INTEGER,
    topic      TEXT NOT NULL,
    confidence INTEGER NOT NULL,
    note       TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS meanings (
    page_id INTEGER NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    part    INTEGER NOT NULL,
    model   TEXT NOT NULL,
    text    TEXT NOT NULL,
    vector  BLOB NOT NULL,
    PRIMARY KEY (page_id, part)
);
CREATE TRIGGER IF NOT EXISTS pages_meaning AFTER UPDATE OF text ON pages
WHEN old.text != new.text BEGIN
    DELETE FROM meanings WHERE page_id = old.id;
END;
"#;

/// What a search looks through: the text of the pages, and behind it the words that only the note
/// app read in the handwriting. Nobody sees those, but more than half of the words eru misreads
/// are right there.
const SEARCHED: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS pages_fts USING fts5(
    text, behind, content='pages', content_rowid='id', tokenize='porter unicode61'
);
CREATE TRIGGER IF NOT EXISTS pages_ai AFTER INSERT ON pages BEGIN
    INSERT INTO pages_fts(rowid, text, behind) VALUES (new.id, new.text, new.behind);
END;
CREATE TRIGGER IF NOT EXISTS pages_ad AFTER DELETE ON pages BEGIN
    INSERT INTO pages_fts(pages_fts, rowid, text, behind) VALUES ('delete', old.id, old.text, old.behind);
END;
CREATE TRIGGER IF NOT EXISTS pages_au AFTER UPDATE OF text, behind ON pages BEGIN
    INSERT INTO pages_fts(pages_fts, rowid, text, behind) VALUES ('delete', old.id, old.text, old.behind);
    INSERT INTO pages_fts(rowid, text, behind) VALUES (new.id, new.text, new.behind);
END;
"#;

/// Is this page's handwriting still to be read, or only read by Windows' rough reader?
/// 'image:' in front of a picture's hash is 6 letters long.
pub const ROUGH: &str = "(handwritten = 1 AND NOT EXISTS (SELECT 1 FROM read_cache
    WHERE image_hash = substr(pages.hash, 7) AND reader != 'windows')
    AND NOT EXISTS (SELECT 1 FROM corrections c WHERE c.hash = pages.hash))";

/// What an AI app read in a picture is stored in `read_cache` under this and the app's name.
pub const BY_AI: &str = "ai:";

/// Two typed pages with the same text of this length or more are the same page, wherever they are.
const SAYS_ENOUGH: i64 = 200;

/// How many letters of a picture's hash stand for it when an AI app talks about it.
const SHORT_ID: usize = 12;

/// A page an AI app has read for the user.
pub struct Picture {
    pub source_path: String,
    pub text: String,
    /// The picture's whole hash.
    pub hash: String,
}

pub struct UnreadPage {
    pub source_path: String,
    pub text: String,
    pub image_path: String,
    /// The picture's hash.
    pub picture: String,
}

/// What identifies a page by its text (and its picture, if it has one).
fn text_hash(text: &str, fingerprint: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher
        .update(text.as_bytes())
        .update(b"\0")
        .update(fingerprint.as_bytes());
    hasher.finalize().to_hex().to_string()
}

/// "Lecture 5" for "Biology/Lecture 5 (1)" and "Old/lecture 5 copy": what copies of a file share.
fn title(notebook: &str) -> String {
    let name = notebook.rsplit('/').next().unwrap_or(notebook);
    let name = name.to_lowercase();
    let mut left = [".docx", ".pptx", ".odt", ".odp"]
        .iter()
        .find_map(|e| name.strip_suffix(e))
        .unwrap_or(&name)
        .trim_end();
    let digits = |c: char| c.is_ascii_digit();
    if let Some(inner) = left.strip_suffix(')')
        && let Some(rest) = inner.trim_end_matches(digits).strip_suffix(" (")
        && inner.ends_with(digits)
    {
        left = rest.trim_end();
    }
    // "Notes copy 2" on a Mac, "Notes - Copy" on Windows.
    let bare = left.trim_end_matches(digits).trim_end();
    for copy in [" - copy", " copy"] {
        if let Some(rest) = bare.strip_suffix(copy) {
            return rest.trim_end().to_string();
        }
    }
    left.to_string()
}

/// What identifies a page. A handwritten page changed when its picture did. Reading the same
/// picture better (say, after downloading the handwriting reader) is not the student rewriting it.
pub fn page_hash(text: &str, fingerprint: &str, handwritten: bool) -> String {
    if handwritten && !fingerprint.is_empty() {
        picture_hash(fingerprint)
    } else {
        text_hash(text, fingerprint)
    }
}

/// What identifies a handwritten page: only its picture.
fn picture_hash(fingerprint: &str) -> String {
    format!("image:{fingerprint}")
}

fn connect(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA busy_timeout=10000; PRAGMA foreign_keys=ON;")?;
    Ok(conn)
}

/// Is another program writing right now?
fn is_busy(e: &anyhow::Error) -> bool {
    let code = e
        .downcast_ref()
        .and_then(rusqlite::Error::sqlite_error_code);
    code == Some(rusqlite::ErrorCode::DatabaseBusy)
}

/// The number of a page and its picture.
type Beside = (i64, Option<String>);

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Preparing can write, and then waits for whoever is storing notes right now. The window
        // opens the database for every request, so do it only once per process.
        static PREPARED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
        let mut prepared = PREPARED.lock().unwrap_or_else(|e| e.into_inner());
        let prepared = prepared.get_or_insert_default();
        let known = path.exists() && prepared.contains(path);
        if known {
            let conn = connect(path)?;
            return Ok(Self { conn });
        }
        let db = Self::open_first(path)?;
        prepared.insert(path.to_path_buf());
        Ok(db)
    }

    /// SQLite doesn't always wait by itself for another eru that prepares the same new database,
    /// such as when the window and an AI app start together. So this tries again.
    fn open_first(path: &Path) -> Result<Self> {
        let start = std::time::Instant::now();
        loop {
            let conn = connect(path)?;
            let ready = conn.execute_batch("PRAGMA journal_mode=WAL;");
            match ready.map_err(Into::into).and_then(|()| Self::prepare(conn)) {
                Err(e) if is_busy(&e) && start.elapsed().as_secs() < 10 => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                done => return done,
            }
        }
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        Self::prepare(conn)
    }

    #[cfg(test)]
    pub fn conn_for_tests(&self) -> &Connection {
        &self.conn
    }

    /// Until 0.9, only the text of the pages was searched.
    fn prepare_search(conn: &Connection) -> Result<()> {
        let is_old =
            "SELECT NOT EXISTS (SELECT 1 FROM pragma_table_info('pages') WHERE name = 'behind')";
        let is_old = || conn.query_row(is_old, [], |r| r.get::<_, bool>(0));
        if !is_old()? {
            return Ok(conn.execute_batch(SEARCHED)?);
        }
        let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
        // Another eru process may have done it in the meantime.
        if is_old()? {
            tx.execute_batch(&format!(
                "DROP TRIGGER IF EXISTS pages_ai; DROP TRIGGER IF EXISTS pages_ad;
                 DROP TRIGGER IF EXISTS pages_au; DROP TABLE IF EXISTS pages_fts;
                 ALTER TABLE pages ADD COLUMN behind TEXT NOT NULL DEFAULT '';
                 {SEARCHED}
                 INSERT INTO pages_fts(pages_fts) VALUES ('rebuild');"
            ))?;
        }
        Ok(tx.commit()?)
    }

    /// Create what's missing, and bring databases from older versions up to date.
    fn prepare(conn: Connection) -> Result<Self> {
        conn.execute_batch(SCHEMA)?;
        Self::prepare_search(&conn)?;
        conn.execute_batch(history::SCHEMA)?;
        conn.execute_batch(corrections::SCHEMA)?;
        conn.execute_batch(practise::SCHEMA)?;
        conn.execute_batch(added::SCHEMA)?;
        // Which reader read a file's handwriting. Added in 0.6.
        let has_reader: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info('files') WHERE name = 'reader')",
            [],
            |r| r.get(0),
        )?;
        if !has_reader
            && let Err(e) =
                conn.execute_batch("ALTER TABLE files ADD COLUMN reader TEXT NOT NULL DEFAULT ''")
            // Another eru process may have added it in the meantime.
            && !e.to_string().contains("duplicate column")
        {
            return Err(e.into());
        }
        // Until 0.7, pages from older versions were not marked as handwritten when they should be.
        conn.execute(
            "UPDATE pages SET handwritten = 1 WHERE handwritten = 0 AND hash GLOB 'image:*'",
            [],
        )?;
        // Until 0.6, a model in Ollama that thought for too long left pages empty, as if they were
        // blank. They are read once more; really blank ones are quick now.
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
            conn.execute_batch(
                "BEGIN IMMEDIATE;
                 DELETE FROM read_cache WHERE reader LIKE 'ollama:%' AND trim(text) = '';
                 UPDATE files SET reader = '' WHERE reader LIKE 'ollama:%' AND source_path IN
                     (SELECT source_path FROM pages WHERE handwritten = 1 AND trim(text) = '');
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        // Until 0.9, every save counted as a revision, so a page became a weak spot while it was
        // being written. The times of the changes tell how often someone really came back to it.
        if version < 2 {
            conn.execute_batch(&format!(
                "BEGIN IMMEDIATE;
                 UPDATE pages SET revisions = min(revisions, (SELECT 1 + COUNT(*) FROM
                     (SELECT julianday(at) AS day, LAG(julianday(at)) OVER (ORDER BY julianday(at))
                          AS before FROM events WHERE page_id = pages.id)
                     WHERE (day - before) * 24 >= {SAME_SITTING_HOURS})) WHERE revisions > 1;
                 PRAGMA user_version = 2;
                 COMMIT;"
            ))?;
        }
        // Until 0.9, "Literature review:" also marked a page, and "I don't get this" didn't.
        if version < 3 {
            let tx = conn.unchecked_transaction()?;
            let changed: Vec<(i64, bool)> = tx
                .prepare("SELECT id, flagged, text FROM pages")?
                .query_map([], |r| {
                    let is_marked = is_flagged(r.get_ref(2)?.as_str()?);
                    let was_marked: bool = r.get(1)?;
                    Ok((is_marked != was_marked).then_some((r.get(0)?, is_marked)))
                })?
                .filter_map(Result::transpose)
                .collect::<Result<_, _>>()?;
            for (id, is_marked) in changed {
                let sql = "UPDATE pages SET flagged = ?2 WHERE id = ?1";
                tx.execute(sql, params![id, is_marked])?;
            }
            tx.execute_batch("PRAGMA user_version = 3;")?;
            tx.commit()?;
        }
        // Until 0.6, Windows paths were stored in their long form (\\?\C:\...).
        if cfg!(windows) {
            conn.execute_batch(
                r"UPDATE OR IGNORE pages SET source_path = substr(source_path, 5) WHERE source_path GLOB '\\[?]\[A-Za-z]:*';
                  UPDATE OR IGNORE files SET source_path = substr(source_path, 5) WHERE source_path GLOB '\\[?]\[A-Za-z]:*';",
            )?;
        }
        Ok(Self { conn })
    }

    #[cfg(test)]
    pub fn upsert_page(&self, p: &PageInput, at: DateTime<Utc>) -> Result<bool> {
        self.store_page(p, at, false)
    }

    /// Store a page. Returns true when it is new or its content changed,
    /// in which case an edit event is recorded for study tracking. Note apps save while someone
    /// writes, so it only counts as revised when they come back to it later.
    /// In the `same_file` as last time nobody changed a page, whatever eru reads in it now.
    pub fn store_page(&self, p: &PageInput, at: DateTime<Utc>, same_file: bool) -> Result<bool> {
        let with_text = text_hash(p.text, p.fingerprint);
        let hash = page_hash(p.text, p.fingerprint, p.handwritten);
        let now = at.to_rfc3339();
        // Versions before 0.5 made pictures of typed pages too, which is part of their hash.
        let existing: Option<(i64, String, Option<String>, String)> = self
            .conn
            .query_row(
                "SELECT id, hash, CASE WHEN NOT handwritten THEN text END, last_changed FROM pages
                 WHERE source_path = ?1 AND page = ?2",
                params![p.source_path, p.page],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;

        // Nobody studied when eru got better at reading a PDF.
        let pdf = p.source_path.to_lowercase().ends_with(".pdf");
        let same_typed = |text: &Option<String>| {
            let same = |t: &String| t == p.text || (pdf && pdftext::same_words(t, p.text));
            !p.handwritten && text.as_ref().is_some_and(same)
        };

        let id = match existing {
            Some((id, old, typed, _))
                if same_file || old == hash || old == with_text || same_typed(&typed) =>
            {
                if same_file && old != hash {
                    self.corrected_page_changed(&old, &hash)?;
                    self.read_page_changed(&old, &hash)?;
                }
                self.conn.execute(
                    "UPDATE pages SET text=?1, hash=?2, image_path=?3, flagged=?4, handwritten=?5
                     WHERE id=?6 AND (text != ?1 OR hash != ?2 OR image_path IS NOT ?3
                     OR flagged != ?4 OR handwritten != ?5)",
                    params![p.text, hash, p.image_path, p.flagged, p.handwritten, id],
                )?;
                return Ok(false);
            }
            Some((id, old, _, last)) => {
                self.corrected_page_changed(&old, &hash)?;
                self.read_page_changed(&old, &hash)?;
                let last = DateTime::parse_from_rfc3339(&last)?;
                let came_back = at.signed_duration_since(last).num_hours() >= SAME_SITTING_HOURS;
                self.conn.execute(
                    "UPDATE pages SET text=?1, hash=?2, image_path=?3, flagged=?4,
                     revisions=revisions+?9, last_changed=?5, notebook=?6, handwritten=?7 WHERE id=?8",
                    params![
                        p.text,
                        hash,
                        p.image_path,
                        p.flagged,
                        now,
                        p.notebook,
                        p.handwritten,
                        id,
                        came_back
                    ],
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

    /// Versions before 0.9 kept the data of pictures inside typed notes. Take it out of the notes
    /// that are here already, once. Nobody edited them, so it isn't noted as studying.
    pub fn clean_typed(&self) -> Result<()> {
        const DONE: &str = "typed_cleaned";
        if self.kept(DONE)?.is_some() {
            return Ok(());
        }
        let mut stmt = self
            .conn
            .prepare("SELECT id, text FROM pages WHERE NOT handwritten AND length(text) > 200")?;
        let mut rows = stmt.query([])?;
        let mut cleaned = vec![];
        while let Some(r) = rows.next()? {
            let text: String = r.get(1)?;
            if typed::has_data(&text) {
                cleaned.push((r.get::<_, i64>(0)?, typed::without_data(&text)));
            }
        }
        drop(rows);
        for (id, text) in cleaned {
            self.conn.execute(
                "UPDATE pages SET text = ?1, hash = ?2 WHERE id = ?3",
                params![text, page_hash(&text, "", false), id],
            )?;
        }
        self.keep(DONE, Some("yes"))
    }

    /// Versions before 0.9 kept the text of PDFs as it was printed. Repair the PDFs that are here
    /// already, once. Nobody edited them, so it isn't noted as studying. They also skipped pages
    /// that have next to no text although something is printed there, so those files are looked at
    /// again. Arabic and Hebrew were backwards and spread headings had no words, and only the file
    /// tells how those go.
    pub fn repair_pdf_text(&self) -> Result<()> {
        const DONE: &str = "pdf_text_repaired_4";
        // Pages with less have a picture already, because eru reads those.
        const LITTLE: usize = 20;
        if self.kept(DONE)?.is_some() {
            return Ok(());
        }
        let sources: Vec<String> = self
            .conn
            .prepare("SELECT DISTINCT source_path FROM pages WHERE source_path LIKE '%.pdf'")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for source in sources {
            let pages: Vec<((i64, bool, usize), String)> = self
                .conn
                .prepare_cached(
                    "SELECT id, image_path IS NULL, page, text FROM pages
                     WHERE source_path = ?1 AND NOT handwritten",
                )?
                .query_map(params![source], |r| {
                    let page = r.get::<_, i64>(2)? as usize;
                    Ok(((r.get(0)?, r.get(1)?, page), r.get(3)?))
                })?
                .collect::<Result<_, _>>()?;
            let (ids, old): (Vec<(i64, bool, usize)>, Vec<String>) = pages.into_iter().unzip();
            let mut new = old.clone();
            pdftext::repair(&mut new);
            if new
                .iter()
                .any(|t| t.contains(pdftext::from_right) || t.lines().any(pdftext::is_spaced_out))
            {
                // A file that isn't there now stays as it is until it changes.
                let read = std::fs::read(&source).map_err(Into::into);
                let read = read.and_then(|pdf| unless_it_panics(|| pdftext::pages(&pdf)));
                for ((_, _, page), text) in ids.iter().zip(&mut new) {
                    let turned = read.as_ref().ok().and_then(|all| all.get(page - 1));
                    // Not a page that someone corrected, or that is different by now.
                    if let Some(turned) = turned.filter(|t| pdftext::same_letters(t, text)) {
                        *text = turned.trim().to_string();
                    }
                }
            }
            let lost = ids.iter().zip(&new).any(|((_, unseen, _), text)| {
                *unseen && text.chars().filter(|c| c.is_alphanumeric()).count() < LITTLE
            });
            if lost {
                self.look_again("source_path = ?1", params![source])?;
            }
            let tx = self.conn.unchecked_transaction()?;
            for (((id, _, _), old), new) in
                ids.iter().zip(&old).zip(&new).filter(|((_, a), b)| a != b)
            {
                // Unless another eru process stored something else since.
                tx.execute(
                    "UPDATE pages SET text = ?1, hash = ?2 WHERE id = ?3 AND text = ?4",
                    params![new, page_hash(new, "", false), id, old],
                )?;
            }
            tx.commit()?;
        }
        self.keep(DONE, Some("yes"))
    }

    /// Versions before 0.9 didn't see what someone adds to a PDF: text boxes, comments and pen
    /// strokes. Every PDF, document and slide deck is looked at again, once for each `READ_AS`.
    pub fn look_for_comments(&self) -> Result<()> {
        /// Raise this before a release that reads these files better than the one before it, or
        /// only files that change later get the better text.
        const READ_AS: &str = "2";
        const DONE: &str = "pdf_comments";
        const WHICH: &str =
            "source_path LIKE '%.pdf' OR source_path LIKE '%.docx' OR source_path LIKE '%.pptx'
             OR source_path LIKE '%.odt' OR source_path LIKE '%.odp'";
        if self.kept(DONE)?.as_deref() != Some(READ_AS) {
            self.look_again(WHICH, params![])?;
            self.conn.execute(
                &format!(
                    "INSERT OR REPLACE INTO kept (name, value)
                     SELECT ?1 || source_path,
                         (CASE WHEN size < 0 THEN -1 - size ELSE size END) || ' ' || modified
                     FROM files WHERE {WHICH}"
                ),
                params![OLDER],
            )?;
            self.keep(DONE, Some(READ_AS))?;
        }
        Ok(())
    }

    /// Was this file last read by an eru that didn't read such files as well?
    pub fn read_by_older_eru(&self, source_path: &str) -> Result<bool> {
        Ok(self.kept(&format!("{OLDER}{source_path}"))?.is_some())
    }

    /// Have these files read again although nobody changed them. Their size is kept as a number
    /// below zero, so that `same_file` still knows them.
    pub fn look_again(&self, which: &str, params: impl rusqlite::Params) -> Result<()> {
        self.conn.execute(
            &format!("UPDATE files SET size = -1 - size WHERE size >= 0 AND ({which})"),
            params,
        )?;
        Ok(())
    }

    /// Is this file as it was when eru read it last?
    pub fn same_file(&self, source_path: &str, size: i64, modified: i64) -> Result<bool> {
        Ok(self.file_unchanged(source_path, size, modified)?
            || self.file_unchanged(source_path, -1 - size, modified)?)
    }

    /// The text a handwritten page has now, if it still shows the same picture.
    pub fn text_of_picture(
        &self,
        source_path: &str,
        page: i64,
        fingerprint: &str,
    ) -> Result<Option<String>> {
        let row: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT text, hash FROM pages WHERE source_path = ?1 AND page = ?2",
                params![source_path, page],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row
            .filter(|(text, hash)| {
                *hash == picture_hash(fingerprint) || *hash == text_hash(text, fingerprint)
            })
            .map(|(text, _)| text))
    }

    /// Give a page the text read from its picture, unless the page changed since. This is not
    /// a revision: the student wrote nothing new.
    pub fn store_reading(
        &self,
        source_path: &str,
        page: i64,
        fingerprint: &str,
        text: &str,
        flagged: bool,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE pages SET text = ?1, flagged = ?2, behind = ''
             WHERE source_path = ?3 AND page = ?4 AND hash = ?5",
            params![text, flagged, source_path, page, picture_hash(fingerprint)],
        )?;
        Ok(())
    }

    /// Words that only a search looks through, see `SEARCHED`.
    pub fn put_behind(&self, source_path: &str, page: i64, words: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE pages SET behind = ?1 WHERE source_path = ?2 AND page = ?3 AND behind != ?1",
            params![words, source_path, page],
        )?;
        Ok(())
    }

    /// Remove pages of a file beyond its current page count (pages were deleted).
    pub fn trim_pages(&self, source_path: &str, page_count: i64) -> Result<()> {
        self.conn.execute(
            "DELETE FROM pages WHERE source_path = ?1 AND page > ?2",
            params![source_path, page_count],
        )?;
        Ok(())
    }

    pub fn pages_in_file(&self, source_path: &str) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM pages WHERE source_path = ?1",
            params![source_path],
            |r| r.get(0),
        )?)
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

    /// What a note says, if it seems to show pictures.
    pub fn text_with_pictures(&self, source_path: &str) -> Result<Option<String>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT text FROM pages WHERE source_path = ?1 AND page = 1
             AND (text LIKE '%![%' OR text LIKE '%<img %')",
        )?;
        Ok(stmt.query_row([source_path], |r| r.get(0)).optional()?)
    }

    /// The files of the notes that name this picture.
    pub fn notes_that_show(&self, picture: &Path) -> Result<Vec<String>> {
        let Some(name) = picture.file_name().map(|n| n.to_string_lossy()) else {
            return Ok(vec![]);
        };
        // In an address, a space can be "%20".
        let mut stmt = self.conn.prepare_cached(
            "SELECT DISTINCT source_path FROM pages WHERE page = 1
             AND source_path NOT LIKE '%.pdf' AND (instr(text, ?1) OR instr(text, ?2))",
        )?;
        let rows = stmt.query_map([&*name, &name.replace(' ', "%20")], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Remember that a file was read, and which reader read its handwriting ("" for none).
    pub fn mark_file(
        &self,
        source_path: &str,
        size: i64,
        modified: i64,
        reader: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO files (source_path, size, modified, reader)
             VALUES (?1, ?2, ?3, ?4)",
            params![source_path, size, modified, reader],
        )?;
        self.keep(&format!("{OLDER}{source_path}"), None)
    }

    /// Have files whose handwriting was not (completely) read yet looked at again, for example after the
    /// handwriting reader was downloaded. A model also replaces the plainer reading of Apple Vision or Windows.
    /// Otherwise a different reader doesn't start over: that could take hours.
    /// Older versions didn't mark every handwritten page, so any page with a picture counts.
    pub fn forget_unread(&self, reader: &str) -> Result<()> {
        self.look_again(
            "(reader = '' OR (reader IN ('apple', 'windows') AND ?1 NOT IN ('apple', 'windows')))
             AND source_path IN
             (SELECT source_path FROM pages WHERE handwritten = 1 OR image_path IS NOT NULL)",
            params![reader],
        )
    }

    /// Every file that has pages in the index.
    pub fn sources(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT source_path FROM pages UNION SELECT source_path FROM files")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The picture of every page that has one.
    pub fn image_paths(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT image_path FROM pages WHERE image_path IS NOT NULL")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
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

    /// What a model (not Apple Vision or Windows) last read in this picture, if one did.
    pub fn cached_better(&self, image_hash: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT text FROM read_cache WHERE image_hash = ?1
                 AND reader NOT IN ('apple', 'windows') AND trim(text) != ''
                 ORDER BY rowid DESC LIMIT 1",
                params![image_hash],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// What an AI app read in this picture. It counts for more than any reader on this computer.
    pub fn read_by_ai(&self, image_hash: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT text FROM read_cache WHERE image_hash = ?1 AND reader GLOB ?2 || '*'
                 ORDER BY rowid DESC LIMIT 1",
                params![image_hash, BY_AI],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The handwritten page that shows this picture now. `picture` is the short id AI apps get.
    pub fn picture(&self, notebook: &str, page: i64, picture: &str) -> Result<Option<Picture>> {
        Ok(self
            .conn
            .query_row(
                "SELECT source_path, text, substr(hash, 7) FROM pages
                 WHERE notebook = ?1 AND page = ?2 AND handwritten = 1
                 AND substr(hash, 1, 6) = 'image:' AND substr(hash, 7, ?4) = ?3",
                params![notebook, page, picture, SHORT_ID as i64],
                |r| {
                    Ok(Picture {
                        source_path: r.get(0)?,
                        text: r.get(1)?,
                        hash: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    /// The short id of the picture a handwritten page shows now.
    pub fn picture_id(&self, notebook: &str, page: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT substr(hash, 7, ?3) FROM pages WHERE notebook = ?1 AND page = ?2
                 AND handwritten = 1 AND substr(hash, 1, 6) = 'image:'",
                params![notebook, page, SHORT_ID as i64],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Give a page the text an AI app read in its picture.
    pub fn store_ai_reading(
        &self,
        app: &str,
        notebook: &str,
        page: i64,
        p: &Picture,
        text: &str,
        flagged: bool,
    ) -> Result<()> {
        let reader = format!("{BY_AI}{app}");
        self.store_read(&p.hash, &reader, text)?;
        self.conn.execute(
            "UPDATE last_read SET reader = ?2, text = ?3 WHERE shown = 'image:' || ?1",
            params![p.hash, reader, text],
        )?;
        let text = &settle(&p.text, text.to_string());
        self.store_reading(
            &p.source_path,
            page,
            &p.hash,
            text,
            flagged || is_flagged(text),
        )?;
        self.conn.execute(
            "DELETE FROM asked WHERE notebook = ?1 AND page = ?2",
            params![notebook, page],
        )?;
        Ok(())
    }

    /// How many pages have the text an AI app read.
    pub fn ai_readings(&self) -> Result<i64> {
        Ok(self.conn.query_row(
            &format!("SELECT COUNT(*) FROM pages WHERE {}", Self::AI_READ),
            params![BY_AI],
            |r| r.get(0),
        )?)
    }

    const AI_READ: &str = "handwritten = 1 AND EXISTS (SELECT 1 FROM read_cache
        WHERE image_hash = substr(pages.hash, 7) AND reader GLOB ?1 || '*')";

    /// Drop what AI apps read. The pages get their text from the notes themselves again, the next
    /// time eru looks through the folders.
    pub fn forget_ai_readings(&self) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        self.look_again(
            &format!(
                "source_path IN (SELECT source_path FROM pages WHERE {})",
                Self::AI_READ
            ),
            params![BY_AI],
        )?;
        tx.execute(
            &format!(
                "UPDATE pages SET text = '', behind = '' WHERE {} AND NOT {CORRECTED}",
                Self::AI_READ
            ),
            params![BY_AI],
        )?;
        tx.execute(
            "DELETE FROM read_cache WHERE reader GLOB ?1 || '*'",
            params![BY_AI],
        )?;
        tx.execute(
            "DELETE FROM last_read WHERE reader GLOB ?1 || '*'",
            params![BY_AI],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// A small thing every eru process should know, such as `READ_NOW`.
    pub fn kept(&self, name: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM kept WHERE name = ?1",
                params![name],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn keep(&self, name: &str, value: Option<&str>) -> Result<()> {
        match value {
            Some(v) => self.conn.execute(
                "INSERT OR REPLACE INTO kept (name, value) VALUES (?1, ?2)",
                params![name, v],
            )?,
            None => self
                .conn
                .execute("DELETE FROM kept WHERE name = ?1", params![name])?,
        };
        Ok(())
    }

    /// Whether pictures of pages are packed quickly. A page is recognized by its picture's file, and
    /// readings, corrections and history belong to that. So whoever has any goes on as before, and
    /// only someone who starts with eru gets the quick way, for good.
    pub fn quick_pictures(&self) -> Result<bool> {
        const HOW: &str = "pictures";
        if let Some(how) = self.kept(HOW)? {
            return Ok(how == "quick");
        }
        let used: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM pages) OR EXISTS (SELECT 1 FROM read_cache)
                 OR EXISTS (SELECT 1 FROM gone) OR EXISTS (SELECT 1 FROM corrections)",
            [],
            |r| r.get(0),
        )?;
        self.keep(HOW, Some(if used { "small" } else { "quick" }))?;
        Ok(!used)
    }

    pub fn keep_gone_folders(&self, ids: &[String]) -> Result<()> {
        self.keep(
            GONE_FOLDERS,
            (!ids.is_empty()).then(|| ids.join(" ")).as_deref(),
        )
    }

    pub fn gone_folders(&self) -> Result<Vec<String>> {
        let ids = self.kept(GONE_FOLDERS)?.unwrap_or_default();
        Ok(ids.split_whitespace().map(String::from).collect())
    }

    /// When a note last changed, as far as eru has seen.
    pub fn last_note(&self) -> Result<Option<DateTime<Utc>>> {
        let ms: Option<i64> = self
            .conn
            .query_row("SELECT MAX(modified) FROM files", [], |r| r.get(0))?;
        Ok(ms.and_then(DateTime::from_timestamp_millis))
    }

    pub fn store_read(&self, image_hash: &str, reader: &str, text: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO read_cache (image_hash, reader, text) VALUES (?1, ?2, ?3)",
            params![image_hash, reader, text],
        )?;
        Ok(())
    }

    /// Someone wants this page now, so its handwriting should be read next.
    pub fn ask_for(&self, notebook: &str, page: i64) -> Result<()> {
        self.conn.execute(
            &format!(
                "INSERT OR REPLACE INTO asked (notebook, page) SELECT notebook, page FROM pages
                 WHERE notebook = ?1 AND page = ?2 AND {ROUGH}"
            ),
            params![notebook, page],
        )?;
        Ok(())
    }

    /// The same, for the page with this picture.
    pub fn ask_for_picture(&self, image_path: &str) -> Result<()> {
        self.conn.execute(
            &format!(
                "INSERT OR REPLACE INTO asked (notebook, page) SELECT notebook, page FROM pages
                 WHERE image_path = ?1 AND {ROUGH}"
            ),
            params![image_path],
        )?;
        Ok(())
    }

    /// The pages asked for since the last time, newest first.
    pub fn take_asked(&self) -> Result<Vec<(String, i64)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT notebook, page, rowid FROM asked ORDER BY rowid DESC")?;
        let rows: Vec<(String, i64, i64)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        if let Some((.., newest)) = rows.first() {
            // Not the ones that came in since.
            self.conn
                .execute("DELETE FROM asked WHERE rowid <= ?1", params![newest])?;
        }
        Ok(rows.into_iter().map(|(n, p, _)| (n, p)).collect())
    }

    /// A handwritten page that no good reader has read yet.
    pub fn unread_page(&self, notebook: &str, page: i64) -> Result<Option<UnreadPage>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT source_path, text, image_path, substr(hash, 7) FROM pages
                     WHERE notebook = ?1 AND page = ?2 AND image_path IS NOT NULL
                     AND hash LIKE 'image:%' AND {ROUGH}"
                ),
                params![notebook, page],
                |r| {
                    Ok(UnreadPage {
                        source_path: r.get(0)?,
                        text: r.get(1)?,
                        image_path: r.get(2)?,
                        picture: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    /// How many indexed pages are handwritten, and how many of those have no text yet. A page that
    /// was read and has none is empty.
    pub fn handwriting_counts(&self) -> Result<(i64, i64)> {
        Ok(self.conn.query_row(
            &format!(
                "SELECT COUNT(*), COALESCE(SUM(trim(text) = '' AND NOT EXISTS
                     (SELECT 1 FROM read_cache WHERE image_hash = substr(p.hash, 7))), 0)
                 FROM pages p WHERE {BY_HAND}"
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// Handwritten pages that only have the rough text of the note app.
    pub fn rough_count(&self) -> Result<i64> {
        let count = format!("SELECT COUNT(*) FROM pages WHERE {ROUGH}");
        Ok(self.conn.query_row(&count, [], |r| r.get(0))?)
    }

    pub fn page_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM pages", [], |r| r.get(0))?)
    }

    /// Keyword search, best matches first.
    pub fn search(
        &self,
        query: &str,
        notebook: Option<&str>,
        limit: i64,
    ) -> Result<Vec<SearchHit>> {
        let fts_query = to_fts_query(query);
        if fts_query.is_empty() {
            return Ok(vec![]);
        }
        let in_names = self.words_in_names(query)?;
        let of_subject = match subject(query) {
            Some(subject) => Some(self.scores(&to_fts_query(&subject))?),
            None => None,
        };
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT p.id, p.notebook, bm25(pages_fts, 1.0, 0.5), {OWN}
             FROM pages_fts JOIN pages p ON p.id = pages_fts.rowid
             WHERE pages_fts MATCH ?1 AND (?2 IS NULL OR p.notebook = ?2)",
        ))?;
        let rows = stmt.query_map(params![fts_query, notebook], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;
        let mut rows = rows.collect::<Result<Vec<(i64, String, f64, bool)>, _>>()?;
        if let Some(scores) = of_subject {
            for (id, _, score, _) in &mut rows {
                let subject = scores.get(id).copied().unwrap_or(0.0);
                *score = *score * (1.0 - SUBJECT) + subject * SUBJECT;
            }
        }
        // "Worksheet" in a search asks for something printed, when it is in such a name and nowhere
        // in their own notes.
        let mut printed: Vec<&InNames> = in_names.iter().collect();
        for (id, name, ..) in rows.iter().filter(|r| r.3) {
            printed.retain(|w| !w.notebooks.contains(name) && !w.pages.contains(id));
        }
        let together = self.pages_with_all(&together(query))?;
        // The best scores are the lowest.
        let mut found: Vec<(f64, i64, bool)> = rows
            .iter()
            .map(|(id, name, score, own)| {
                let words = in_names.iter().filter(|w| w.notebooks.contains(name));
                // On the page itself, the word counts already.
                let missing = words.filter(|w| !w.pages.contains(id));
                let says: f64 = missing.map(|w| w.says).sum();
                let asked = *own || printed.iter().any(|w| w.notebooks.contains(name));
                let first = if asked { OWN_WORDS } else { 1.0 };
                let next = together.iter().filter(|(_, on)| asked && on.contains(id));
                let next: f64 = next.map(|(share, _)| TOGETHER * share).sum();
                let score = score * first * (1.0 + IN_NAME * says) * (1.0 + next);
                (score, *id, asked)
            })
            .collect();
        let by_score =
            |a: &(f64, i64, bool), b: &(f64, i64, bool)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
        found.sort_by(by_score);
        // Reading the headings of every page would take long, and the best ones are near the top.
        let wanted: Vec<String> = query_words(query).into_iter().map(plain).collect();
        let mut text = self
            .conn
            .prepare_cached("SELECT text FROM pages WHERE id = ?1")?;
        for (score, id, _) in found.iter_mut().filter(|f| f.2).take(NEAR_THE_TOP) {
            let text: Option<String> = text.query_row([*id], |r| r.get(0)).optional()?;
            *score *= 1.0 + HEADING * text.map_or(0.0, |text| in_heading(&text, &wanted));
        }
        // The agenda of a lecture has the words of every slide behind it, and explains none.
        let asks_for_plan = practise::around::is_plan(query);
        for (score, id, _) in found.iter_mut().filter(|f| !f.2).take(NEAR_THE_TOP) {
            let text: Option<String> = text.query_row([*id], |r| r.get(0)).optional()?;
            if !asks_for_plan && text.is_some_and(|text| practise::around::is_plan(&text)) {
                *score *= PLAN;
            }
        }
        found.sort_by(by_score);
        found.truncate(limit.max(0) as usize);
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT p.notebook, p.page, snippet(pages_fts, 0, char(2), char(3), ' … ', 24), p.image_path,
                    {BY_HAND}, p.text
             FROM pages_fts JOIN pages p ON p.id = pages_fts.rowid
             WHERE pages_fts MATCH ?1 AND pages_fts.rowid = ?2",
        ))?;
        let mut hits = vec![];
        for (_, id, _) in found {
            let hit = stmt.query_row(params![fts_query, id], |r| {
                let (text, snippet): (String, String) = (r.get(5)?, r.get(2)?);
                Ok(SearchHit {
                    notebook: r.get(0)?,
                    page: r.get(1)?,
                    snippet: starred(&whole_snippet(&text, &snippet)),
                    image_path: r.get(3)?,
                    handwritten: r.get(4)?,
                })
            });
            // Another eru process may have replaced the page since: then it is left out.
            hits.extend(hit.optional()?);
        }
        Ok(hits)
    }

    /// How well each page fits these words. The best scores are the lowest.
    fn scores(&self, fts_query: &str) -> Result<HashMap<i64, f64>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT rowid, bm25(pages_fts, 1.0, 0.5) FROM pages_fts WHERE pages_fts MATCH ?1",
        )?;
        let rows = stmt.query_map([fts_query], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The same for two pages when they say the same, or show the same writing. With little typed
    /// text, such as a title above a picture, only the place tells whether they are the same: then
    /// the number of the page is part of it.
    pub fn content_id(&self, notebook: &str, page: i64) -> Result<Option<String>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT CASE WHEN hash GLOB 'image:*' OR length(text) >= ?3 THEN hash
                         ELSE page || ' ' || hash END
             FROM pages WHERE notebook = ?1 AND page = ?2",
        )?;
        Ok(stmt
            .query_row(params![notebook, page, SAYS_ENOUGH], |r| r.get(0))
            .optional()?)
    }

    /// The pages that each of these phrases is on, and how much of the search it is.
    fn pages_with_all(&self, phrases: &[String]) -> Result<Vec<(f64, HashSet<i64>)>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT rowid FROM pages_fts WHERE pages_fts MATCH ?1")?;
        let mut on = |phrase: &String| -> Result<(f64, HashSet<i64>)> {
            let pages = stmt.query_map([format!("\"{phrase}\"")], |r| r.get(0))?;
            Ok((1.0 / phrases.len() as f64, pages.collect::<Result<_, _>>()?))
        };
        phrases.iter().map(&mut on).collect()
    }

    /// The words of a search that are in the names of notebooks or their courses.
    fn words_in_names(&self, query: &str) -> Result<Vec<InNames>> {
        let mut stmt = self.conn.prepare("SELECT DISTINCT notebook FROM pages")?;
        let names = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        let mut found: HashMap<String, HashSet<String>> = query_words(query)
            .into_iter()
            .map(|w| (plain(w), HashSet::new()))
            .collect();
        for name in &names {
            for word in plain(name).split(|c: char| !c.is_alphanumeric()) {
                if let Some(notebooks) = found.get_mut(word) {
                    notebooks.insert(name.clone());
                }
            }
        }
        let mut stmt = self
            .conn
            .prepare_cached("SELECT rowid FROM pages_fts WHERE pages_fts MATCH ?1")?;
        // "Econ" for the course "Economics", unless a page has that word.
        for (word, notebooks) in found.iter_mut().filter(|(_, n)| n.is_empty()) {
            let fits = |name: &&String| {
                let course = name.rsplit_once('/').map_or("", |(course, _)| course);
                crate::lessons::names::is_short_for(word, course)
            };
            let courses: Vec<&String> = names.iter().filter(fits).collect();
            if !courses.is_empty() && !stmt.exists([format!("\"{word}\"")])? {
                notebooks.extend(courses.into_iter().cloned());
            }
        }
        let found = found
            .into_iter()
            .filter(|(word, n)| !word.is_empty() && !n.is_empty());
        found
            .map(|(word, notebooks)| {
                let pages = stmt.query_map([format!("\"{word}\"")], |r| r.get(0))?;
                Ok(InNames {
                    says: 1.0 - notebooks.len() as f64 / names.len() as f64,
                    notebooks,
                    pages: pages.collect::<Result<_, _>>()?,
                })
            })
            .collect()
    }

    /// Group edit events since `since` per notebook.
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
                        pages_touched: 1,
                    });
                }
            }
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.started));
        Ok(out)
    }

    /// Notebooks not changed or reviewed for at least `days` days, oldest first.
    pub fn neglected(&self, days: i64, now: DateTime<Utc>) -> Result<Vec<Neglected>> {
        let mut stmt = self.conn.prepare(
            "SELECT notebook, MAX(at) FROM
                 (SELECT notebook, last_changed AS at FROM pages
                  UNION ALL SELECT notebook, at FROM reviews
                  WHERE notebook IN (SELECT notebook FROM pages))
             GROUP BY notebook",
        )?;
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
        let mut stmt = self.conn.prepare(&format!(
            "SELECT notebook, COUNT(*), SUM({BY_HAND}), SUM(revisions), MAX(last_changed),
                    (SELECT image_path FROM pages i WHERE i.notebook = p.notebook
                     AND image_path IS NOT NULL ORDER BY revisions DESC, page LIMIT 1)
             FROM pages p GROUP BY notebook ORDER BY MAX(last_changed) DESC, notebook"
        ))?;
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

    /// Notebooks with nothing in them to look at again: nothing at all, or only tasks and links.
    /// Handwriting that still has to be read is something, and so is a note with a score or questions.
    pub fn empty_notebooks(&self) -> Result<HashSet<String>> {
        // A note with more letters than this is never empty in practice, and isn't looked at.
        // Pages of a PDF and slides aren't notes with tasks: only an empty one counts there.
        let mut stmt = self.conn.prepare(
            "SELECT notebook, text,
             source_path LIKE '%.pdf' OR source_path LIKE '%.pptx' OR source_path LIKE '%.odp'
             OR notebook IN (SELECT notebook FROM recalls UNION SELECT notebook FROM questions)
             FROM pages GROUP BY notebook
             HAVING COUNT(*) = SUM(handwritten = 0 AND image_path IS NULL AND length(text) < 4000)
             AND (COUNT(*) = 1 OR SUM(trim(text) != '') = 0)",
        )?;
        let rows = stmt.query_map([], |r| {
            let is_kept: bool = r.get(2)?;
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, is_kept))
        })?;
        let rows = rows.collect::<Result<Vec<_>, _>>()?;
        let empty = rows.into_iter().filter(|(notebook, text, is_kept)| {
            typed::is_empty(text) || !is_kept && practise::is_only_tasks(notebook, text)
        });
        Ok(empty.map(|(notebook, ..)| notebook).collect())
    }

    /// Notebooks with the same pages, together, each with how many pages it has. Of those with the
    /// same title, one can also have grown: more pages behind the others, or more on the last one.
    /// Two with next to nothing in them, such as days started from the same template, aren't copies.
    pub fn copies(&self) -> Result<Vec<Vec<(String, usize)>>> {
        const LITTLE: i64 = 40;
        struct Notebook {
            name: String,
            pages: Vec<String>,
            /// How many letters are on each page. A picture is like a few words.
            letters: Vec<i64>,
        }
        let mut stmt = self.conn.prepare(
            "SELECT notebook, hash, length(text) + iif(image_path IS NULL, 0, ?1) FROM pages
             ORDER BY notebook, page",
        )?;
        let mut rows = stmt.query([LITTLE])?;
        let mut all: Vec<Notebook> = vec![];
        while let Some(row) = rows.next()? {
            let name = row.get_ref(0)?.as_str()?;
            if all.last().is_none_or(|n| n.name != name) {
                all.push(Notebook {
                    name: name.to_string(),
                    pages: vec![],
                    letters: vec![],
                });
            }
            if let Some(n) = all.last_mut() {
                n.pages.push(row.get(1)?);
                n.letters.push(row.get(2)?);
            }
        }
        all.retain(|n| n.letters.iter().sum::<i64>() >= LITTLE);
        let mut same: HashMap<Vec<String>, Vec<Notebook>> = HashMap::new();
        for n in all {
            same.entry(n.pages.clone()).or_default().push(n);
        }
        // The longest first, so that each finds the notebook it grew into.
        let mut groups: Vec<Vec<Notebook>> = same.into_values().collect();
        groups.sort_by(|a, b| (b[0].pages.len(), &a[0].name).cmp(&(a[0].pages.len(), &b[0].name)));
        let grew = |old: &Notebook, new: &Notebook| {
            let kept = old.pages.iter().zip(&new.pages);
            let kept = kept.take_while(|(a, b)| a == b).count();
            // The first page alone is often a title or a template.
            let full = old.letters[..kept].iter().filter(|l| **l >= LITTLE);
            kept + 1 >= old.pages.len() && full.count() >= 2
        };
        let mut out: Vec<Vec<Notebook>> = vec![];
        let mut titled: HashMap<String, Vec<usize>> = HashMap::new();
        for group in groups {
            let titles: HashSet<String> = group.iter().map(|n| title(&n.name)).collect();
            let mut others = titles.iter().filter_map(|t| titled.get(t)).flatten();
            let into = others.find(|i| grew(&group[0], &out[**i][0])).copied();
            let into = into.unwrap_or_else(|| {
                out.push(vec![]);
                out.len() - 1
            });
            out[into].extend(group);
            for t in titles {
                titled.entry(t).or_default().push(into);
            }
        }
        let named = |g: Vec<Notebook>| g.into_iter().map(|n| (n.name, n.pages.len())).collect();
        Ok(out.into_iter().filter(|g| g.len() > 1).map(named).collect())
    }

    /// Everything the lesson and progress trackers count from.
    pub fn page_infos(&self) -> Result<Vec<PageInfo>> {
        let mut stmt = self.conn.prepare(
            "SELECT notebook, source_path, page, revisions, flagged, last_changed FROM pages
             ORDER BY notebook, page",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(5)?,
                    PageInfo {
                        notebook: r.get(0)?,
                        source_path: r.get(1)?,
                        page: r.get(2)?,
                        revisions: r.get(3)?,
                        flagged: r.get(4)?,
                        last_changed: Default::default(),
                    },
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(at, page)| {
                Ok(PageInfo {
                    last_changed: DateTime::parse_from_rfc3339(&at)?.with_timezone(&Utc),
                    ..page
                })
            })
            .collect()
    }

    /// Whether the text of a page is from a printed PDF or an office file, not from notes.
    pub fn printed_in(&self, notebook: &str, page: i64) -> Result<Option<Printed>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT source_path FROM pages
             WHERE notebook = ?1 AND page = ?2
             AND (image_path IS NULL OR source_path NOT LIKE '%.pdf') ORDER BY source_path",
        )?;
        let path: Option<String> = stmt
            .query_row(params![notebook, page], |r| r.get(0))
            .optional()?;
        Ok(path.and_then(|path| {
            if office::is_office(Path::new(&path)) {
                return Some(Printed::Office);
            }
            path.to_lowercase()
                .ends_with(".pdf")
                .then_some(Printed::Pdf)
        }))
    }

    /// The pages of a notebook from `first` to `last`, in full.
    pub fn read_pages(&self, notebook: &str, first: i64, last: i64) -> Result<Vec<PageText>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT page, text, handwritten, image_path, {ROUGH},
             CASE WHEN {ROUGH} AND hash LIKE 'image:%' THEN substr(hash, 7, ?4) END,
             source_path LIKE '%.pdf' FROM pages
             WHERE notebook = ?1 AND page BETWEEN ?2 AND ?3 ORDER BY page, source_path"
        ))?;
        let rows = stmt.query_map(params![notebook, first, last, SHORT_ID as i64], |r| {
            Ok(PageText {
                page: r.get(0)?,
                text: r.get(1)?,
                handwritten: r.get(2)?,
                image_path: r.get(3)?,
                rough_text: r.get(4)?,
                picture: r.get(5)?,
                in_pdf: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Typed notes other than this one that have the first words of a text in them.
    pub fn notes_with(&self, notebook: &str, text: &str) -> Result<Vec<String>> {
        const WORDS: usize = 12;
        const MOST: i64 = 30;
        let words = text.split(|c: char| !c.is_alphanumeric());
        let words: Vec<&str> = words.filter(|w| !w.is_empty()).take(WORDS).collect();
        if words.is_empty() {
            return Ok(vec![]);
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT p.text FROM pages_fts JOIN pages p ON p.id = pages_fts.rowid
             WHERE pages_fts MATCH ?1 AND p.notebook != ?2 AND p.image_path IS NULL
             AND p.source_path NOT LIKE '%.pdf' LIMIT ?3",
        )?;
        let phrase = format!("\"{}\"", words.join(" "));
        let rows = stmt.query_map(params![phrase, notebook, MOST], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Which page has this picture.
    pub fn page_with(&self, image: &str) -> Result<Option<(String, i64)>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT notebook, page FROM pages WHERE image_path = ?1")?;
        Ok(stmt
            .query_row([image], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    /// The pages before and after one in its notebook, each with its picture if it has one.
    pub fn beside(&self, notebook: &str, page: i64) -> Result<[Option<Beside>; 2]> {
        let next = |sign: &str, way: &str| -> Result<_> {
            // Two files can have one name, and then a page with a picture goes first.
            let mut stmt = self.conn.prepare_cached(&format!(
                "SELECT page, image_path FROM pages WHERE notebook = ?1 AND page {sign} ?2
                 ORDER BY page {way}, image_path IS NULL LIMIT 1"
            ))?;
            let found = stmt.query_row(params![notebook, page], |r| Ok((r.get(0)?, r.get(1)?)));
            Ok(found.optional()?)
        };
        Ok([next("<", "DESC")?, next(">", "ASC")?])
    }

    /// The PDF that a page without a picture of its own is in.
    pub fn pdf_of(&self, notebook: &str, page: i64) -> Result<Option<String>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT source_path FROM pages WHERE notebook = ?1 AND page = ?2
             AND source_path LIKE '%.pdf' AND image_path IS NULL",
        )?;
        let found = stmt.query_row(params![notebook, page], |r| r.get(0));
        Ok(found.optional()?)
    }

    /// What to tell an app that asks for a page that isn't there.
    pub fn no_page(&self, notebook: &str, page: i64) -> Result<String> {
        let last: Option<i64> = self.conn.query_row(
            "SELECT MAX(page) FROM pages WHERE notebook = ?1",
            [notebook],
            |r| r.get(0),
        )?;
        let last = last.map_or(String::new(), |last| format!(" Its last page is {last}."));
        Ok(format!("{notebook} has no page {page}.{last}"))
    }

    pub fn saved_lessons(&self) -> Result<Vec<SavedLesson>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, course, title, notebook, first_page, last_page, status, due
             FROM lessons ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(SavedLesson {
                id: r.get(0)?,
                course: r.get(1)?,
                title: r.get(2)?,
                notebook: r.get(3)?,
                first_page: r.get(4)?,
                last_page: r.get(5)?,
                status: r.get(6)?,
                due: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Add a lesson, or replace the saved one with the same course and title.
    pub fn save_lesson(&self, l: &SavedLesson) -> Result<()> {
        self.conn.execute(
            "INSERT INTO lessons (course, title, notebook, first_page, last_page, status, due)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT (course, title) DO UPDATE SET notebook=?3, first_page=?4, last_page=?5,
             status=?6, due=?7",
            params![
                l.course,
                l.title,
                l.notebook,
                l.first_page,
                l.last_page,
                l.status,
                l.due
            ],
        )?;
        Ok(())
    }

    /// Note that an AI app used eru, so the user can see what it looked up.
    pub fn log_call(&self, at: DateTime<Utc>, app: &str, tool: &str, detail: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO agent_calls (at, app, tool, detail) VALUES (?1, ?2, ?3, ?4)",
            params![at.to_rfc3339(), app, tool, detail],
        )?;
        self.conn.execute(
            "DELETE FROM agent_calls WHERE id <= (SELECT MAX(id) FROM agent_calls) - ?1",
            params![KEEP_CALLS],
        )?;
        Ok(())
    }

    /// What AI apps did with eru, newest first.
    pub fn agent_calls(&self, limit: i64) -> Result<Vec<AgentCall>> {
        let mut stmt = self
            .conn
            .prepare("SELECT at, app, tool, detail FROM agent_calls ORDER BY id DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(AgentCall {
                at: r.get(0)?,
                app: r.get(1)?,
                tool: r.get(2)?,
                detail: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// How often each AI app was used to chat about the notes, most chats first. AI apps don't say
    /// when a chat starts, so look-ups close together count as one.
    pub fn chats(&self) -> Result<Vec<Chats>> {
        let mut stmt = self.conn.prepare(
            "SELECT app, at FROM agent_calls WHERE tool != 'connected' ORDER BY app, at",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut out: Vec<Chats> = vec![];
        for (app, at) in rows {
            let at = DateTime::parse_from_rfc3339(&at)?.with_timezone(&Utc);
            if out.last().is_none_or(|c| c.app != app) {
                out.push(Chats {
                    app,
                    chats: 0,
                    lookups: 0,
                    last: at,
                    started: vec![],
                });
            }
            let c = out.last_mut().expect("just added");
            if c.lookups == 0 || at - c.last > Duration::minutes(CHAT_GAP) {
                c.chats += 1;
                c.started.push(at);
            }
            c.lookups += 1;
            c.last = at;
        }
        out.sort_by_key(|c| std::cmp::Reverse(c.chats));
        Ok(out)
    }

    pub fn save_recall(&self, r: &Recall) -> Result<()> {
        self.conn.execute(
            "INSERT INTO recalls (at, app, notebook, page, topic, confidence, note)
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                r.at.to_rfc3339(),
                r.app,
                r.notebook,
                r.page,
                r.topic,
                r.confidence,
                r.note
            ],
        )?;
        Ok(())
    }

    /// Every confidence score about notes that still exist, oldest first.
    pub fn recalls(&self) -> Result<Vec<Recall>> {
        let mut stmt = self.conn.prepare(
            "SELECT at, app, notebook, page, topic, confidence, note FROM recalls
             WHERE notebook IN (SELECT notebook FROM pages) ORDER BY id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    Recall {
                        at: Default::default(),
                        app: r.get(1)?,
                        notebook: r.get(2)?,
                        page: r.get(3)?,
                        topic: r.get(4)?,
                        confidence: r.get(5)?,
                        note: r.get(6)?,
                    },
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(at, r)| {
                Ok(Recall {
                    at: DateTime::parse_from_rfc3339(&at)?.with_timezone(&Utc),
                    ..r
                })
            })
            .collect()
    }

    /// Pages with text that search by meaning doesn't know yet: (id, text).
    pub fn pages_without_meaning(&self, model: &str, limit: i64) -> Result<Vec<(i64, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, text FROM pages WHERE trim(text) != '' AND NOT EXISTS
             (SELECT 1 FROM meanings m WHERE m.page_id = pages.id AND m.model = ?1)
             ORDER BY last_changed DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![model, limit], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// How many pages with text are ready for search by meaning, and how many there are.
    pub fn meaning_counts(&self, model: &str) -> Result<(i64, i64)> {
        Ok(self.conn.query_row(
            "SELECT (SELECT COUNT(DISTINCT page_id) FROM meanings WHERE model = ?1),
                    (SELECT COUNT(*) FROM pages WHERE trim(text) != '')",
            params![model],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// Store a page's pieces for search by meaning, unless its text changed in the meantime.
    pub fn store_meaning(
        &self,
        page_id: i64,
        model: &str,
        text: &str,
        parts: &[(Vec<u8>, String)],
    ) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        self.conn
            .execute("DELETE FROM meanings WHERE page_id = ?1", params![page_id])?;
        // A page with nothing to compare gets an empty entry, so it isn't tried again.
        let nothing = [(vec![], String::new())];
        let parts = if parts.is_empty() { &nothing } else { parts };
        for (i, (vector, piece)) in parts.iter().enumerate() {
            self.conn.execute(
                "INSERT INTO meanings (page_id, part, model, text, vector)
                 SELECT ?1, ?2, ?3, ?4, ?5 WHERE EXISTS
                 (SELECT 1 FROM pages WHERE id = ?1 AND text = ?6)",
                params![page_id, i as i64, model, piece, vector, text],
            )?;
        }
        Ok(tx.commit()?)
    }

    /// The pages whose best piece scores highest, if at least `min`.
    pub fn closest(
        &self,
        model: &str,
        notebook: Option<&str>,
        limit: usize,
        min: f32,
        score: &dyn Fn(&[u8]) -> f32,
    ) -> Result<Vec<SearchHit>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT m.rowid, m.page_id, m.vector, {OWN}
             FROM meanings m JOIN pages p ON p.id = m.page_id
             WHERE m.model = ?1 AND (?2 IS NULL OR p.notebook = ?2)",
        ))?;
        let mut best: HashMap<i64, (f32, i64)> = HashMap::new();
        let mut rows = stmt.query(params![model, notebook])?;
        while let Some(r) = rows.next()? {
            let s = score(r.get_ref(2)?.as_blob()?);
            if s < min {
                continue;
            }
            let s = if r.get(3)? { s + OWN_MEANING } else { s };
            let top = best.entry(r.get(1)?).or_insert((f32::MIN, 0));
            if s > top.0 {
                *top = (s, r.get(0)?);
            }
        }
        let mut best: Vec<(f32, i64)> = best.into_values().collect();
        best.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut hit = self.conn.prepare(&format!(
            "SELECT p.notebook, p.page, m.text, p.image_path, {BY_HAND}
             FROM meanings m JOIN pages p ON p.id = m.page_id WHERE m.rowid = ?1"
        ))?;
        best.iter()
            .take(limit)
            .filter_map(|(_, id)| {
                // Another eru process may have replaced the page since: then it is left out.
                let found = hit.query_row(params![id], |r| {
                    let text: String = r.get(2)?;
                    let words: Vec<&str> = without_properties(&text).split_whitespace().collect();
                    let first = words[..words.len().min(32)].join(" ").len();
                    let words = words.join(" ");
                    let end = whole(&words, 0..first, 0..0).end;
                    let more = if end < words.len() { " …" } else { "" };
                    Ok(SearchHit {
                        notebook: r.get(0)?,
                        page: r.get(1)?,
                        snippet: words[..end].trim_end().to_string() + more,
                        image_path: r.get(3)?,
                        handwritten: r.get(4)?,
                    })
                });
                found.optional().map_err(Into::into).transpose()
            })
            .collect()
    }

    pub fn clear_agent_calls(&self) -> Result<()> {
        self.conn.execute("DELETE FROM agent_calls", [])?;
        Ok(())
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
            "SELECT notebook, page, revisions, flagged, text, image_path FROM pages
             WHERE revisions >= ?1 OR flagged = 1
             ORDER BY flagged DESC, revisions DESC, last_changed DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![min_revisions, limit], |r| {
            let text: String = r.get(4)?;
            Ok(WeakSpot {
                notebook: r.get(0)?,
                page: r.get(1)?,
                revisions: r.get(2)?,
                flagged: r.get(3)?,
                snippet: gist(&text),
                text,
                image_path: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

/// "%% ask about this %%" is hidden in Obsidian, but it says what the student wanted to come back to.
fn without_comment_signs(text: &str) -> String {
    let is_comment = |line: &str| {
        let words = line.trim();
        let count = line.matches("%%").count();
        count > 0 && (count.is_multiple_of(2) || words.starts_with("%%") || words.ends_with("%%"))
    };
    let bare = |(line, code): (&str, bool)| match !code && is_comment(line) {
        true => line.replace("%%", ""),
        false => line.to_string(),
    };
    practise::parts::marked_up(text).map(bare).collect()
}

/// What a weak page is about, in a line or two: from the line the user marked, if there is one.
/// Lines to write on, page numbers and rules say nothing, so they are left out.
fn gist(text: &str) -> String {
    let says_something = |l: &&str| practise::letters(l, char::is_alphabetic) >= 3;
    let text = without_comment_signs(without_properties(text));
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || "._-".contains(c)))
        .filter(says_something)
        .collect();
    // "Why??" says little without the heading it is under.
    let heading = |at: usize| {
        let mut before = lines[..at].iter().rev();
        let name = before.find_map(|l| {
            let name = l.trim_start_matches('#');
            let is_heading = name.len() < l.len() && name.starts_with(' ');
            is_heading.then(|| name.trim().trim_end_matches(':'))
        });
        name.filter(|_| !lines[at].starts_with('#'))
    };
    // Quotes and tables start at the start of a line.
    let below = |heading: &str, text: &str| {
        let text = text.trim_start_matches(['>', '|', ' ']);
        format!("{heading}: {text}")
    };
    let marked = (0..lines.len()).filter(|at| crate::ingest::is_flagged(lines[*at]));
    let mut marked: Vec<usize> = marked.collect();
    // "#review" alone says that it is all of it, and the other marks say what.
    if marked.len() > 1 {
        let is_tag = |at: &usize| lines[*at].split_whitespace().all(|w| w.starts_with('#'));
        marked.retain(|at| !is_tag(at));
    }
    if marked.len() < 2 {
        let from = marked.first().copied().unwrap_or(0);
        let text = lines[from..].join("\n");
        let text = heading(from).map_or(text.clone(), |name| below(name, &text));
        return text.chars().take(LONGEST_GIST).collect();
    }
    // A typed note is one page, however long, and everything marked in it counts.
    let mut out = String::new();
    let mut last = None;
    for (i, &at) in marked.iter().enumerate() {
        let line: String = lines[at].chars().take(LONGEST_GIST).collect();
        let name = heading(at);
        let line = match name.filter(|_| name != last) {
            Some(name) => below(name, &line),
            None => line,
        };
        if i > 0 && out.chars().count() + line.chars().count() > LONGEST_LIST {
            let left = marked.len() - i;
            out += &format!("\n… and {left} more marked for review");
            break;
        }
        if i > 0 {
            out.push('\n');
        }
        out += &line;
        last = name;
    }
    out
}

/// How many letters say what a weak page is about, and how many when many lines are marked.
const LONGEST_GIST: usize = 240;
const LONGEST_LIST: usize = 1000;

/// Turn free text into a safe FTS5 query: each word quoted, any word may match. Common words are
/// left out, unless there is nothing else: a short printed question is full of them.
fn to_fts_query(q: &str) -> String {
    // "US" is also a small word, and to the word index both are one.
    let others = short_names::others(q).into_iter().map(|(_, other)| other);
    let others = others.filter(|other| other.len() > 2 && !is_common(other));
    let words = query_words(q).into_iter().chain(others).chain(decimals(q));
    let words = words.map(|w| format!("\"{w}\""));
    words.collect::<Vec<_>>().join(" OR ")
}

/// How much of a search is in one heading of the page, and how much of the heading that is: 1 when
/// they are the same.
fn in_heading(text: &str, wanted: &[String]) -> f64 {
    const LONGEST: usize = 80;
    let lines = without_properties(text)
        .lines()
        .filter(|l| !l.trim().is_empty());
    // Handwriting and slides have their title in the first line. One line alone is no title.
    let titled = lines.clone().nth(1).is_some();
    let is_heading = |(i, l): &(usize, &str)| *i == 0 && titled || l.starts_with('#');
    let headings = lines.enumerate().filter(is_heading);
    let share = |(_, line): (usize, &str)| {
        let heading: Vec<String> = query_words(line).into_iter().map(plain).collect();
        let is_in = |all: &[String], word: &String| all.iter().any(|w| same_word(w, word));
        let of = |some: &[String], all: &[String]| {
            some.iter().filter(|w| is_in(all, w)).count() as f64 / some.len().max(1) as f64
        };
        of(&heading, wanted) * of(wanted, &heading)
    };
    let short = headings.filter(|(_, l)| l.chars().count() <= LONGEST);
    short.map(share).fold(0.0, f64::max)
}

/// The same but for its ending: "limits" and "limit".
fn same_word(one: &str, other: &str) -> bool {
    let (short, long) = if one.len() < other.len() {
        (one, other)
    } else {
        (other, one)
    };
    long.starts_with(short) && long.len() - short.len() <= if short.len() > 3 { 2 } else { 0 }
}

/// Words that belong together say more next to each other than one here and one there: "price
/// elasticity", and all of a short search such as "state of the art". They find nothing new.
fn together(q: &str) -> Vec<String> {
    const SHORT: usize = 6;
    let all: Vec<&str> = words(q).take(32).collect();
    let two = all.windows(2);
    let two = two.filter(|two| !two.iter().any(|w| is_common(w)));
    let mut out: Vec<String> = two.map(|two| two.join(" ")).collect();
    if (3..=SHORT).contains(&all.len()) {
        out.push(all.join(" "));
    }
    out
}

/// "3.5" is two words to the index. Next to each other they say more than a 3 and a 5 somewhere.
fn decimals(q: &str) -> impl Iterator<Item = &str> {
    let is_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    q.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .map(|w| w.trim_matches(['.', ',']))
        .filter(move |w| {
            w.split_once(['.', ','])
                .is_some_and(|(a, b)| is_digits(a) && is_digits(b))
        })
}

/// "Chemistry energy" is about the energy in the chemistry notes, also on pages that don't say
/// "chemistry". This is what one word of a search says about that.
struct InNames {
    /// The notebooks with the word in their name or course.
    notebooks: HashSet<String>,
    /// The pages that have the word themselves.
    pages: HashSet<i64>,
    /// How much it tells: next to 1 when few notebooks have it, and 0 when all of them do.
    says: f64,
}

/// The words of a text. The signs above and below its letters belong to them, as in "विद्युत".
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || is_combining_mark(c)))
        .filter(|w| w.contains(char::is_alphanumeric))
}

/// What a question is about, without the words that are in any question. "Quadratic function" isn't
/// asked like one: there, every word was chosen.
fn subject(q: &str) -> Option<String> {
    let is_vague = |word: &str| VAGUE.contains(&word.to_lowercase().as_str());
    let asks = |w: &str| is_common(w) && !["a", "and"].contains(&w) || w == "between";
    let is_asked = words(q).any(asks);
    let (vague, rest): (Vec<&str>, Vec<&str>) =
        query_words(q).into_iter().partition(|w| is_vague(w));
    (is_asked && !vague.is_empty() && !rest.is_empty()).then(|| rest.join(" "))
}

/// The words of a search that say something.
fn query_words(q: &str) -> Vec<&str> {
    let words: Vec<&str> = words(q).collect();
    let all = words.iter().all(|w| is_common(w));
    words.into_iter().filter(|w| all || !is_common(w)).collect()
}

/// "The", "how" and other words that say nothing about a page.
pub fn is_common(word: &str) -> bool {
    COMMON.contains(&word.to_lowercase().as_str())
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
    fn a_copy_has_the_same_title_whatever_wrote_it() {
        for name in [
            "Bio/Lecture 5",
            "Lecture 5 (1).docx",
            "Lecture 5.pptx",
            "Lecture 5 (1).odt",
            "Old/lecture 5.odp",
        ] {
            assert_eq!(title(name), "lecture 5", "{name}");
        }
    }

    #[test]
    fn a_slide_comes_before_the_agenda_that_names_it() {
        let slides = [
            "Agenda\n\n• The cell cycle\n• Phases of mitosis\n• Meiosis",
            "Learning objectives\n\n• Explain the phases of mitosis",
            "Mitosis\n\n• Its phases are prophase, metaphase, anaphase and telophase, and then the \
             cell divides in two",
        ];
        let db = Db::open_in_memory().unwrap();
        for (number, text) in (1..).zip(slides) {
            let mut slide = page(text, number, false);
            slide.source_path = "/n/Lecture.pdf";
            db.upsert_page(&slide, Utc::now()).unwrap();
        }
        let first = |query| db.search(query, None, 5).unwrap()[0].page;
        assert_eq!(first("phases of mitosis"), 3);
        assert_eq!(first("learning objectives mitosis"), 2);
        assert_eq!(first("agenda"), 1);
    }

    #[test]
    fn only_a_new_eru_packs_pictures_quickly() -> Result<()> {
        let new = Db::open_in_memory()?;
        assert!(new.quick_pictures()?);
        new.store_read("a picture", "ollama:x", "Cells")?;
        assert!(new.quick_pictures()?, "for good");
        // Readings from a version that didn't know the quick way yet.
        let old = Db::open_in_memory()?;
        old.store_read("a picture", "ollama:x", "Cells")?;
        assert!(!old.quick_pictures()?);
        Ok(())
    }

    #[test]
    fn several_can_start_with_a_new_database() -> Result<()> {
        for _ in 0..20 {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("eru.db");
            let start = std::sync::Barrier::new(6);
            std::thread::scope(|s| {
                let all: Vec<_> = (0..6)
                    .map(|_| {
                        s.spawn(|| {
                            start.wait();
                            Db::open_first(&path).map(|_| ())
                        })
                    })
                    .collect();
                all.into_iter().try_for_each(|one| one.join().unwrap())
            })?;
        }
        Ok(())
    }

    #[test]
    fn old_pdf_text_is_repaired_once_and_is_not_studying() -> Result<()> {
        let db = Db::open_in_memory()?;
        db.upsert_page(&page("The deﬁnition of a graph", 1, false), Utc::now())?;
        db.upsert_page(&page("Nothing to repair", 2, false), Utc::now())?;
        assert_eq!(db.search("definition", None, 5)?.len(), 0);
        db.repair_pdf_text()?;
        assert_eq!(db.search("definition", None, 5)?.len(), 1);
        // Reading the file again finds nothing new.
        assert!(!db.upsert_page(&page("The definition of a graph", 1, false), Utc::now())?);
        assert_eq!(db.study_times()?.len(), 2);
        Ok(())
    }

    #[test]
    fn reading_a_pdf_better_is_not_studying() -> Result<()> {
        let db = Db::open_in_memory()?;
        db.upsert_page(&page("6.02 × 1023 per\nmole", 1, false), Utc::now())?;
        let better = "6.02 × 10^23 per mole";
        assert!(!db.upsert_page(&page(better, 1, false), Utc::now())?);
        assert_eq!(db.read_pages("Algorithms", 1, 1)?[0].text, better);
        assert!(db.upsert_page(&page("6.02 × 10^23 per mole!", 1, false), Utc::now())?);
        Ok(())
    }

    #[test]
    fn old_picture_data_is_taken_out_once_and_is_not_studying() -> Result<()> {
        let db = Db::open_in_memory()?;
        let data: String = (0..4000u32)
            .map(|i| char::from_digit(i * 7 % 36, 36).unwrap())
            .collect();
        let page = PageInput {
            notebook: "Bio",
            source_path: "/n/Bio.md",
            page: 1,
            text: &format!("ATP ![](data:image/png;base64,{data})"),
            image_path: None,
            flagged: false,
            handwritten: false,
            fingerprint: "",
        };
        db.upsert_page(&page, Utc::now())?;
        db.clean_typed()?;
        assert_eq!(db.read_pages("Bio", 1, 1)?[0].text, "ATP ![]()");
        assert_eq!(db.search("atp", None, 5)?.len(), 1);
        // Reading the file again finds nothing new.
        let page = PageInput {
            text: "ATP ![]()",
            ..page
        };
        assert!(!db.upsert_page(&page, Utc::now())?);
        assert_eq!(db.study_times()?.len(), 1);
        Ok(())
    }

    #[test]
    fn stores_searches_and_tracks_revisions() -> Result<()> {
        let db = Db::open_in_memory()?;
        let t0 = Utc::now();
        assert!(db.upsert_page(&page("Dijkstra uses a priority queue", 1, false), t0)?);
        assert!(!db.upsert_page(&page("Dijkstra uses a priority queue", 1, false), t0)?);
        db.upsert_page(
            &page("Dijkstra uses a min-heap priority queue", 1, false),
            t0 + Duration::days(1),
        )?;
        db.upsert_page(
            &page("Dijkstra: min-heap, O(E log V)", 1, false),
            t0 + Duration::days(2),
        )?;
        db.upsert_page(&page("Red-black trees? review", 2, true), t0)?;

        let hits = db.search("dijkstra heap", None, 5)?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].page, 1);

        let weak = db.weak_spots(3, 10)?;
        assert_eq!(weak[0].page, 2, "flagged pages come first");
        assert_eq!(weak[1].revisions, 3);
        Ok(())
    }

    #[test]
    fn a_reviewed_notebook_is_not_left_alone() -> Result<()> {
        let db = Db::open_in_memory()?;
        let now = Utc::now();
        for name in ["Maths", "Art"] {
            let path = format!("/n/{name}.pdf");
            let input = PageInput {
                notebook: name,
                source_path: &path,
                ..page("Waves", 1, false)
            };
            db.upsert_page(&input, now - Duration::days(30))?;
        }
        db.mark_reviewed("Maths", now - Duration::days(2))?;
        // Its notes are gone, so it isn't mentioned.
        db.mark_reviewed("Physics", now - Duration::days(20))?;
        let left: Vec<_> = db
            .neglected(1, now)?
            .into_iter()
            .map(|n| (n.notebook, n.days_ago))
            .collect();
        assert_eq!(left, [("Art".into(), 30), ("Maths".into(), 2)]);
        assert_eq!(db.neglected(14, now)?.len(), 1);
        Ok(())
    }

    #[test]
    fn a_page_is_not_weak_because_it_was_saved_while_writing() -> Result<()> {
        let db = Db::open_in_memory()?;
        let t0 = Utc::now() - Duration::days(9);
        let write = |text: &str, minutes| {
            db.upsert_page(&page(text, 1, false), t0 + Duration::minutes(minutes))
        };
        // A two hour lecture that the note app saves every ten minutes.
        for n in 0..=12 {
            assert!(write(&format!("Waves, part {n}"), n * 10)?);
        }
        assert!(db.weak_spots(3, 10)?.is_empty());
        assert_eq!(db.sessions(t0 - Duration::hours(1), 30)?.len(), 1);
        // Rewritten on two other days.
        for day in [3, 6] {
            write(&format!("Waves, from day {day}"), day * 24 * 60)?;
            write(&format!("Waves, again on day {day}"), day * 24 * 60 + 5)?;
        }
        assert_eq!(db.weak_spots(3, 10)?[0].revisions, 3);

        // What an older version counted is put right from the times of the changes.
        db.conn
            .execute_batch("UPDATE pages SET revisions = 17; PRAGMA user_version = 1;")?;
        let db = Db::prepare(db.conn)?;
        assert_eq!(db.page_infos()?[0].revisions, 3);
        Ok(())
    }

    #[test]
    fn search_by_meaning_survives_a_page_changing_meanwhile() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("eru.db");
        let (db, other) = (Db::open(&path)?, Db::open(&path)?);
        for n in 1..=2 {
            let text = format!("page {n}");
            db.upsert_page(&page(&text, n, false), Utc::now())?;
            let id = db.conn.last_insert_rowid();
            let id =
                db.conn
                    .query_row("SELECT page_id FROM events WHERE rowid = ?1", [id], |r| {
                        r.get(0)
                    })?;
            db.store_meaning(id, "m", &text, &[(vec![n as u8], text.clone())])?;
        }
        let hits = db.closest("m", None, 5, 0.5, &|_| {
            other.trim_pages("/n/alg.pdf", 1).unwrap();
            1.0
        })?;
        assert_eq!(hits.iter().map(|h| h.page).collect::<Vec<_>>(), [1]);
        Ok(())
    }

    #[test]
    fn reading_the_same_handwriting_better_is_not_a_revision() -> Result<()> {
        let db = Db::open_in_memory()?;
        let t0 = Utc::now();
        let hand = |text, fingerprint| PageInput {
            handwritten: true,
            fingerprint,
            ..page(text, 1, false)
        };
        db.upsert_page(&hand("Dijkstna", "a"), t0)?;
        assert!(!db.upsert_page(&hand("Dijkstra", "a"), t0)?);
        assert_eq!(db.search("dijkstra", None, 5)?.len(), 1);
        assert_eq!(db.page_infos()?[0].revisions, 1);
        let later = t0 + Duration::days(1);
        assert!(db.upsert_page(&hand("Dijkstra, O(E log V)", "b"), later)?);
        assert_eq!(db.page_infos()?[0].revisions, 2);
        Ok(())
    }

    #[test]
    fn marks_from_older_versions_are_checked_again() -> Result<()> {
        let db = Db::open_in_memory()?;
        db.upsert_page(&page("Literature review: sleep", 1, true), Utc::now())?;
        db.upsert_page(&page("Review: sleep", 2, true), Utc::now())?;
        db.upsert_page(&page("I don't get this step", 3, false), Utc::now())?;
        db.conn.execute_batch("PRAGMA user_version = 2;")?;
        let db = Db::prepare(db.conn)?;
        let marked = db.weak_spots(3, 10)?;
        let mut pages: Vec<i64> = marked.iter().map(|w| w.page).collect();
        pages.sort();
        assert_eq!(pages, [2, 3]);
        Ok(())
    }

    #[test]
    fn ai_readings_count_until_they_are_forgotten() -> Result<()> {
        let db = Db::open_in_memory()?;
        let hand = PageInput {
            fingerprint: "0123456789abcdef",
            handwritten: true,
            image_path: Some("1.png"),
            ..page("heeps", 1, false)
        };
        db.upsert_page(&hand, Utc::now())?;
        db.mark_file(hand.source_path, 1, 1, "")?;
        let id = db.read_pages(hand.notebook, 1, 1)?[0].picture.clone();
        assert_eq!(id.as_deref(), Some("0123456789ab"));
        assert!(db.picture(hand.notebook, 1, "another")?.is_none());

        db.ask_for(hand.notebook, 1)?;
        let p = db.picture(hand.notebook, 1, "0123456789ab")?.unwrap();
        db.store_ai_reading("Claude Desktop", hand.notebook, 1, &p, "Heaps", false)?;
        let now = &db.read_pages(hand.notebook, 1, 1)?[0];
        assert_eq!((now.text.as_str(), now.rough_text), ("Heaps", false));
        assert!(now.picture.is_none() && db.take_asked()?.is_empty());
        assert_eq!(db.ai_readings()?, 1);
        assert_eq!(db.page_infos()?[0].revisions, 1, "nothing new was written");

        db.forget_ai_readings()?;
        assert_eq!(db.ai_readings()?, 0);
        assert!(db.read_by_ai(&p.hash)?.is_none());
        assert!(!db.file_unchanged(hand.source_path, 1, 1)?);
        Ok(())
    }

    #[test]
    fn knows_which_pages_still_have_rough_text() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (n, fingerprint) in [(1, "a"), (2, "b"), (3, "c")] {
            let hand = PageInput {
                fingerprint,
                handwritten: true,
                image_path: Some(fingerprint),
                ..page("heeps", n, false)
            };
            db.upsert_page(&hand, Utc::now())?;
        }
        db.upsert_page(&page("typed", 4, false), Utc::now())?;
        db.store_read("a", "windows", "heeps")?;
        db.store_read("b", "ollama:m", "heaps")?;
        let notebook = page("", 1, false).notebook;
        let rough: Vec<i64> = db
            .read_pages(notebook, 1, 9)?
            .iter()
            .filter(|p| p.rough_text)
            .map(|p| p.page)
            .collect();
        assert_eq!(rough, [1, 3]);

        // Only those are worth asking for.
        for n in 1..=4 {
            db.ask_for(notebook, n)?;
        }
        db.ask_for_picture("a")?;
        assert_eq!(
            db.take_asked()?,
            [(notebook.into(), 1), (notebook.into(), 3)]
        );
        assert!(db.take_asked()?.is_empty());
        Ok(())
    }

    #[test]
    fn marks_handwritten_pages_from_older_versions() -> Result<()> {
        let db = Db::open_in_memory()?;
        let t0 = Utc::now();
        // How an older version stored a handwritten page and a typed one.
        for n in [1, 2] {
            db.upsert_page(
                &PageInput {
                    fingerprint: "a",
                    image_path: Some("p.png"),
                    ..page("heaps", n, false)
                },
                t0,
            )?;
        }
        db.mark_file("/n/alg.pdf", 1, 2, "")?;
        db.forget_unread("builtin")?;
        assert!(!db.file_unchanged("/n/alg.pdf", 1, 2)?);
        let hand = PageInput {
            fingerprint: "a",
            handwritten: true,
            ..page("heaps", 1, false)
        };
        assert!(!db.upsert_page(&hand, t0)?);
        assert!(!db.upsert_page(&page("heaps", 2, false), t0)?);
        assert_eq!(db.handwriting_counts()?, (1, 0));
        assert_eq!(db.study_times()?.len(), 1, "no new events");

        // A page that lost its mark gets it back when the database is opened.
        db.conn.execute("UPDATE pages SET handwritten = 0", [])?;
        let db = Db::prepare(db.conn)?;
        assert_eq!(db.handwriting_counts()?, (1, 0));
        Ok(())
    }

    #[test]
    fn pages_ollama_left_empty_are_read_once_more() -> Result<()> {
        let db = Db::open_in_memory()?;
        let empty = PageInput {
            fingerprint: "a",
            handwritten: true,
            ..page("", 1, false)
        };
        db.upsert_page(&empty, Utc::now())?;
        let save = |db: &Db| -> Result<()> {
            db.store_read("a", "ollama:m", "")?;
            db.store_read("b", "ollama:m", "heaps")?;
            db.mark_file("/n/alg.pdf", 1, 2, "ollama:m")
        };
        save(&db)?;
        db.conn.execute_batch("PRAGMA user_version = 0")?;
        let db = Db::prepare(db.conn)?;
        db.forget_unread("ollama:m")?;
        assert_eq!(db.cached_read("a", "ollama:m")?, None);
        assert!(db.cached_read("b", "ollama:m")?.is_some());
        assert!(!db.file_unchanged("/n/alg.pdf", 1, 2)?);

        // A page that is really blank stays that way.
        save(&db)?;
        let db = Db::prepare(db.conn)?;
        db.forget_unread("ollama:m")?;
        assert!(db.cached_read("a", "ollama:m")?.is_some());
        assert!(db.file_unchanged("/n/alg.pdf", 1, 2)?);
        Ok(())
    }

    #[test]
    fn a_new_reader_gets_the_pages_nothing_read_yet() -> Result<()> {
        let db = Db::open_in_memory()?;
        db.upsert_page(
            &PageInput {
                handwritten: true,
                fingerprint: "a",
                ..page("", 1, false)
            },
            Utc::now(),
        )?;
        db.mark_file("/n/alg.pdf", 1, 2, "")?;
        db.forget_unread("builtin")?;
        assert!(!db.file_unchanged("/n/alg.pdf", 1, 2)?);
        // Once read, even a page that turned out blank isn't read again.
        db.mark_file("/n/alg.pdf", 1, 2, "builtin")?;
        db.forget_unread("builtin")?;
        assert!(db.file_unchanged("/n/alg.pdf", 1, 2)?);
        Ok(())
    }

    #[test]
    fn opens_a_database_from_an_older_version() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("eru.db");
        Connection::open(&path)?.execute_batch(
            "CREATE TABLE files (source_path TEXT PRIMARY KEY, size INTEGER NOT NULL,
             modified INTEGER NOT NULL); INSERT INTO files VALUES ('/n/alg.pdf', 1, 2);
             CREATE TABLE pages (id INTEGER PRIMARY KEY, notebook TEXT NOT NULL, source_path TEXT NOT NULL,
             page INTEGER NOT NULL, text TEXT NOT NULL, hash TEXT NOT NULL, image_path TEXT,
             flagged INTEGER NOT NULL DEFAULT 0, handwritten INTEGER NOT NULL DEFAULT 0,
             revisions INTEGER NOT NULL DEFAULT 1, first_seen TEXT NOT NULL, last_changed TEXT NOT NULL,
             UNIQUE (source_path, page));
             CREATE VIRTUAL TABLE pages_fts USING fts5(text, content='pages', content_rowid='id',
             tokenize='porter unicode61');
             CREATE TRIGGER pages_ai AFTER INSERT ON pages BEGIN
             INSERT INTO pages_fts(rowid, text) VALUES (new.id, new.text); END;
             INSERT INTO pages (notebook, source_path, page, text, hash, first_seen, last_changed)
             VALUES ('alg', '/n/alg.pdf', 1, 'Every matrix has a rank', 'h', '', '');",
        )?;
        let db = Db::open(&path)?;
        assert!(db.file_unchanged("/n/alg.pdf", 1, 2)?);
        assert_eq!(db.search("matrix", None, 5)?.len(), 1);
        db.put_behind("/n/alg.pdf", 1, "kernel")?;
        assert_eq!(db.search("kernel", None, 5)?.len(), 1);
        db.mark_file("/n/alg.pdf", 1, 3, "builtin")?;
        Db::open(&path)?;
        Ok(())
    }

    #[test]
    fn weak_spots_show_what_was_marked() {
        let blank = ".".repeat(90);
        assert_eq!(
            gist(&format!(
                "Bonding\n{blank}\n12\nWhy is this polar ??\nNext\n{blank}"
            )),
            "Why is this polar ??\nNext"
        );
        assert_eq!(
            gist(&format!("{blank}\nIonic bonds\n{blank}")),
            "Ionic bonds"
        );
        assert_eq!(gist(&blank), "");
        // With the heading it is under, unless it is one.
        let note = "# Cells\n## Osmosis\nWater moves.\n> But why??\n## Mitosis";
        assert_eq!(gist(note), "Osmosis: But why??\n## Mitosis");
        assert_eq!(gist("# 细胞\n为什么??"), "细胞: 为什么??");
        // Obsidian hides these, but the signs say nothing.
        let hidden = "# Pumps\n%%\nnot sure about this\n%%";
        assert_eq!(gist(hidden), "Pumps: not sure about this");
        assert_eq!(
            gist("# Pumps\n%% ask the teacher %%\n"),
            "Pumps: ask the teacher"
        );
        let table = "# Cells\n| Ribosome | what?? |\n| Nucleus | DNA |";
        assert_eq!(gist(table), "Cells: Ribosome | what?? |\n| Nucleus | DNA |");
        assert_eq!(gist("# Cells\n## Osmosis??\nWater"), "## Osmosis??\nWater");
        // Everything that is marked in a long note, not only the first.
        let note = "#review\n# Osmosis\nWhy down??\nIt is water\nWhere to??\n# Mitosis\n- How many phases??\nFour";
        assert_eq!(
            gist(note),
            "Osmosis: Why down??\nWhere to??\nMitosis: How many phases??"
        );
        let many = gist(&format!(
            "# Osmosis\n{}",
            "Why does it go down??\n".repeat(60)
        ));
        assert!(
            many.ends_with(" more marked for review") && many.len() < 1100,
            "{many}"
        );
        assert_eq!(
            gist("---\ntags: [bio]\ncreated: today\n---\n# Cells"),
            "# Cells"
        );
    }

    /// Goodnotes ends most notebooks with an empty page, and nobody can do more about it.
    #[test]
    fn an_empty_page_that_was_read_is_not_left() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (at, text) in [(1, "cells"), (2, ""), (3, " ")] {
            let fingerprint = format!("picture {at}");
            let page = PageInput {
                handwritten: true,
                fingerprint: &fingerprint,
                ..page(text, at, false)
            };
            db.upsert_page(&page, Utc::now())?;
        }
        assert_eq!(db.handwriting_counts()?, (3, 2));
        db.store_read("picture 2", "builtin", "")?;
        assert_eq!(db.handwriting_counts()?, (3, 1));
        db.store_read("picture 3", "windows", "")?;
        assert_eq!(db.handwriting_counts()?, (3, 0));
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
        Ok(())
    }

    #[test]
    fn look_ups_close_together_are_one_chat() -> Result<()> {
        let db = Db::open_in_memory()?;
        let t0 = Utc::now() - Duration::days(1);
        for (minutes, app, tool) in [
            (0, "Claude Desktop", "connected"),
            (1, "Claude Desktop", "search_notes"),
            (20, "Claude Desktop", "read_notes"),
            (45, "Claude Desktop", "search_notes"),
            (30, "Cursor", "search_notes"),
            (90, "Claude Desktop", "search_notes"),
        ] {
            db.log_call(t0 + Duration::minutes(minutes), app, tool, "")?;
        }
        let c = db.chats()?;
        assert_eq!(
            (c[0].app.as_str(), c[0].chats, c[0].lookups),
            ("Claude Desktop", 2, 4)
        );
        assert_eq!((c[1].app.as_str(), c[1].chats), ("Cursor", 1));
        Ok(())
    }

    #[test]
    fn changed_pages_are_prepared_for_meaning_again() -> Result<()> {
        let db = Db::open_in_memory()?;
        let t0 = Utc::now();
        db.upsert_page(&page("heaps", 1, false), t0)?;
        let (id, text) = db.pages_without_meaning("m", 9)?.remove(0);
        db.store_meaning(id, "m", "older text", &[(vec![1], "old".into())])?;
        assert_eq!(
            db.meaning_counts("m")?,
            (0, 1),
            "the text changed meanwhile"
        );
        db.store_meaning(
            id,
            "m",
            &text,
            &[(vec![1], "heaps".into()), (vec![9], "b".into())],
        )?;
        assert_eq!(db.meaning_counts("m")?, (1, 1));
        let hits = db.closest("m", None, 5, 2.0, &|v| v[0] as f32)?;
        assert_eq!((hits.len(), hits[0].snippet.as_str()), (1, "b"));
        assert!(
            db.closest("m", Some("other"), 5, 0.0, &|v| v[0] as f32)?
                .is_empty()
        );
        db.upsert_page(&page("queues", 1, false), t0)?;
        assert_eq!(db.pages_without_meaning("m", 9)?.len(), 1);
        Ok(())
    }
}
