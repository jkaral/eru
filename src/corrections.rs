//! Words the student corrected. A correction belongs to the picture of a page, and counts for more
//! than anything eru or an AI app reads in it. When the handwriting changes, eru reads the page
//! again; the old correction is kept and offered, because most of it is usually still right.

use anyhow::{Result, bail};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use crate::db::{Db, ROUGH};

pub const SCHEMA: &str = r#"
-- Both columns say what a picture is the way pages.hash does.
CREATE TABLE IF NOT EXISTS corrections (
    hash   TEXT PRIMARY KEY,
    -- The picture the page shows now, if it changed since.
    now_on TEXT,
    text   TEXT NOT NULL,
    -- What the page said before, to go back to.
    before TEXT NOT NULL,
    at     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS corrections_now_on ON corrections(now_on);
"#;

/// For `pages`: did the student correct this page, as it is now?
pub const CORRECTED: &str = "EXISTS (SELECT 1 FROM corrections c WHERE c.hash = pages.hash)";

/// Who "read" a corrected page. Like an AI app's reading, any reader can add to it.
const STUDENT: &str = "ai:student";

/// The longest text one page can have.
const LONGEST: usize = 40_000;

/// The text of a page, for correcting it next to its picture.
#[derive(Debug, Serialize)]
pub struct Reading {
    pub text: String,
    /// Stands for the picture, so that a correction never ends up on another version of the page.
    pub picture: String,
    pub corrected: bool,
    /// No good reader has read it yet, so this is the text the note app saved.
    pub rough: bool,
    /// What the student made of the page before they wrote more on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub earlier: Option<String>,
}

impl Db {
    /// What a handwritten page says, found by its picture. Nothing for typed pages: those are
    /// right already.
    pub fn reading(&self, image_path: &str) -> Result<Option<Reading>> {
        let found = self
            .conn
            .query_row(
                &format!(
                    "SELECT text, hash, {CORRECTED},
                        (SELECT text FROM corrections WHERE now_on = pages.hash
                         ORDER BY at DESC LIMIT 1), {ROUGH}
                     FROM pages WHERE image_path = ?1 AND handwritten = 1 AND hash GLOB 'image:*'"
                ),
                params![image_path],
                |r| {
                    Ok(Reading {
                        text: r.get(0)?,
                        picture: r.get(1)?,
                        corrected: r.get(2)?,
                        earlier: r.get(3)?,
                        rough: r.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(found.map(|r| Reading {
            // Nothing to offer when the page only grew: then it is in the text already.
            earlier: r
                .earlier
                .filter(|e| !r.corrected && !r.text.starts_with(e.as_str())),
            ..r
        }))
    }

    /// Give a page the text the student typed.
    pub fn correct(
        &self,
        image_path: &str,
        picture: &str,
        text: &str,
        flagged: bool,
    ) -> Result<()> {
        if text.chars().count() > LONGEST {
            bail!("That is too long for one page.");
        }
        let tx = self.conn.unchecked_transaction()?;
        let before: Option<String> = tx
            .query_row(
                "SELECT text FROM pages WHERE image_path = ?1 AND hash = ?2 AND handwritten = 1",
                params![image_path, picture],
                |r| r.get(0),
            )
            .optional()?;
        let Some(before) = before else {
            bail!("This page changed in the meantime. Close it and open it again.");
        };
        tx.execute(
            "INSERT INTO corrections (hash, text, before, at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (hash) DO UPDATE SET text = excluded.text, at = excluded.at",
            params![picture, text, before, Utc::now().to_rfc3339()],
        )?;
        // This one takes the place of those from before the page changed.
        tx.execute(
            "DELETE FROM corrections WHERE now_on = ?1 AND hash != ?1",
            params![picture],
        )?;
        tx.execute(
            "UPDATE pages SET text = ?1, flagged = ?2, behind = '' WHERE hash = ?3",
            params![text, flagged, picture],
        )?;
        tx.commit()?;
        // Lines that are added below later go behind this text, not behind the misread one.
        if let (Some(hash), Ok(png)) = (picture.strip_prefix("image:"), std::fs::read(image_path)) {
            self.remember_read(hash, STUDENT, text, &png)?;
        }
        Ok(())
    }

    /// Go back to what eru read. Returns that text.
    pub fn undo_correction(
        &self,
        image_path: &str,
        flagged: &dyn Fn(&str) -> bool,
    ) -> Result<Option<String>> {
        let tx = self.conn.unchecked_transaction()?;
        let found: Option<(String, String)> = tx
            .query_row(
                "SELECT c.hash, c.before FROM corrections c JOIN pages p ON p.hash = c.hash
                 WHERE p.image_path = ?1",
                params![image_path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((picture, before)) = found else {
            return Ok(None);
        };
        // A better reader may have come since, so the file is looked at again.
        self.look_again(
            "source_path IN (SELECT source_path FROM pages WHERE hash = ?1)",
            params![picture],
        )?;
        tx.execute(
            "UPDATE pages SET text = ?1, flagged = ?2, behind = '' WHERE hash = ?3",
            params![before, flagged(&before), picture],
        )?;
        tx.execute("DELETE FROM corrections WHERE hash = ?1", params![picture])?;
        tx.execute("DELETE FROM last_read WHERE shown = ?1", params![picture])?;
        tx.commit()?;
        Ok(Some(before))
    }

    /// What this picture says for sure: the student's own correction, or else what an AI app read.
    pub fn settled(&self, image_hash: &str) -> Result<Option<String>> {
        let own = self
            .conn
            .query_row(
                "SELECT text FROM corrections WHERE hash = 'image:' || ?1",
                params![image_hash],
                |r| r.get(0),
            )
            .optional()?;
        match own {
            Some(text) => Ok(Some(text)),
            None => self.read_by_ai(image_hash),
        }
    }

    /// Did the student correct what this picture says?
    pub fn is_corrected(&self, image_hash: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM corrections WHERE hash = 'image:' || ?1)",
            params![image_hash],
            |r| r.get(0),
        )?)
    }

    /// The student wrote more on a page, so it has another picture now.
    pub fn corrected_page_changed(&self, old: &str, new: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE corrections SET now_on = ?2 WHERE hash = ?1 OR now_on = ?1",
            params![old, new],
        )?;
        Ok(())
    }

    /// Forget the corrections of pages that are gone, when their history is forgotten too.
    pub fn forget_old_corrections(&self) -> Result<()> {
        self.conn.execute(
            "DELETE FROM corrections WHERE NOT EXISTS
                 (SELECT 1 FROM pages WHERE hash IN (corrections.hash, corrections.now_on))
             AND NOT EXISTS
                 (SELECT 1 FROM gone WHERE hash IN (corrections.hash, corrections.now_on))",
            [],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::PageInput;

    fn store(db: &Db, picture: &str, text: &str) -> Result<()> {
        let page = PageInput {
            notebook: "Bio",
            source_path: "/n/Bio.pdf",
            page: 1,
            text,
            image_path: Some("bio-1.png"),
            flagged: false,
            handwritten: true,
            fingerprint: picture,
        };
        db.upsert_page(&page, Utc::now())?;
        Ok(())
    }

    fn fix(db: &Db, text: &str) -> Result<()> {
        let now = db.reading("bio-1.png")?.unwrap();
        db.correct("bio-1.png", &now.picture, text, false)
    }

    #[test]
    fn a_correction_is_found_and_can_be_undone() -> Result<()> {
        let db = Db::open_in_memory()?;
        store(&db, "a", "The mitochondna[?] make ATP")?;
        fix(&db, "The mitochondria make ATP")?;
        assert_eq!(db.search("mitochondria", None, 5)?.len(), 1);
        assert_eq!(
            db.settled("a")?.as_deref(),
            Some("The mitochondria make ATP")
        );
        assert!(!db.read_pages("Bio", 1, 1)?[0].rough_text);
        assert_eq!(db.page_infos()?[0].revisions, 1, "nothing new was written");

        // Undo goes back to eru's own reading, however often it was corrected.
        fix(&db, "The mitochondria make most ATP")?;
        let before = db.undo_correction("bio-1.png", &|_| false)?;
        assert_eq!(before.as_deref(), Some("The mitochondna[?] make ATP"));
        assert!(db.search("mitochondria", None, 5)?.is_empty());
        assert!(db.settled("a")?.is_none() && !db.reading("bio-1.png")?.unwrap().corrected);
        Ok(())
    }

    #[test]
    fn a_correction_is_offered_when_the_page_changed() -> Result<()> {
        let db = Db::open_in_memory()?;
        store(&db, "a", "hepas")?;
        let old = db.reading("bio-1.png")?.unwrap().picture;
        fix(&db, "Heaps")?;
        store(&db, "b", "hepas trees")?;
        store(&db, "c", "hepas trees graphs")?;
        let now = db.reading("bio-1.png")?.unwrap();
        assert_eq!(
            (now.text.as_str(), now.corrected),
            ("hepas trees graphs", false)
        );
        assert_eq!(now.earlier.as_deref(), Some("Heaps"));
        assert!(db.correct("bio-1.png", &old, "Heaps", false).is_err());

        fix(&db, "Heaps, trees, graphs")?;
        assert_eq!(db.reading("bio-1.png")?.unwrap().earlier, None);
        db.forget_old_corrections()?;
        assert!(db.settled("c")?.is_some());
        store(&db, "d", "empty")?;
        db.conn.execute("DELETE FROM pages", [])?;
        db.forget_old_corrections()?;
        assert!(db.settled("c")?.is_none());
        Ok(())
    }

    #[test]
    fn a_page_that_is_as_before_can_be_corrected_again() -> Result<()> {
        let db = Db::open_in_memory()?;
        store(&db, "a", "hepas")?;
        fix(&db, "Heaps")?;
        // They write something on it, and take it off again.
        store(&db, "b", "hepas trees")?;
        store(&db, "a", "Heaps")?;
        fix(&db, "Binary heaps")?;
        let now = db.reading("bio-1.png")?.unwrap();
        assert!(now.corrected && now.earlier.is_none());
        assert_eq!(db.settled("a")?.as_deref(), Some("Binary heaps"));
        let before = db.undo_correction("bio-1.png", &|_| false)?;
        assert_eq!(before.as_deref(), Some("hepas"));
        Ok(())
    }
}
