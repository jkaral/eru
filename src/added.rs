//! Reads only what was added below the writing that was already read. In a lesson, a page grows line
//! by line, and every backup of it is a new picture. For each page, this keeps what the last picture
//! that was read said and a fingerprint of its written part, to recognize it in the next one.

use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use crate::db::{BY_AI, Db};
use crate::prep::{self, Written};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS last_read (
    -- The picture the page shows now, as in pages.hash.
    shown   TEXT PRIMARY KEY,
    -- About the last picture that was read, which can be an earlier one.
    reader  TEXT NOT NULL,
    text    TEXT NOT NULL,
    width   INTEGER NOT NULL,
    height  INTEGER NOT NULL,
    rows    INTEGER NOT NULL,
    pixels  TEXT NOT NULL
);
"#;

/// What the last picture of a page said, and how to recognize it.
pub struct LastRead {
    pub reader: String,
    pub text: String,
    written: Written,
}

impl LastRead {
    /// The new picture without the part that was read before. `None` if something else changed too.
    pub fn added(&self, png: &[u8]) -> Option<Vec<u8>> {
        prep::below(png, &self.written).unwrap_or(None)
    }

    /// Can what `reader` reads now be put behind this? AI apps read better than any of them.
    pub fn goes_with(&self, reader: &str) -> bool {
        self.reader == reader || self.reader.starts_with(BY_AI)
    }
}

impl Db {
    /// Remember what a picture says, for when the page grows.
    pub fn remember_read(
        &self,
        image_hash: &str,
        reader: &str,
        text: &str,
        png: &[u8],
    ) -> Result<()> {
        let Some(w) = prep::written(png)? else {
            return Ok(());
        };
        self.conn.execute(
            "INSERT OR REPLACE INTO last_read VALUES ('image:' || ?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                image_hash,
                reader,
                text,
                w.width as i64,
                w.height as i64,
                w.rows as i64,
                w.pixels
            ],
        )?;
        Ok(())
    }

    /// The last reading of the page that shows this picture now.
    pub fn last_read(&self, image_hash: &str) -> Result<Option<LastRead>> {
        self.last_read_where("shown = 'image:' || ?1", params![image_hash])
    }

    /// The last reading of this page, before its new picture is saved.
    pub fn last_read_on(&self, source: &str, page: i64) -> Result<Option<LastRead>> {
        self.last_read_where(
            "shown = (SELECT hash FROM pages WHERE source_path = ?1 AND page = ?2)",
            params![source, page],
        )
    }

    fn last_read_where(
        &self,
        which: &str,
        with: &[&dyn rusqlite::ToSql],
    ) -> Result<Option<LastRead>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT reader, text, width, height, rows, pixels FROM last_read WHERE {which}"
                ),
                with,
                |r| {
                    Ok(LastRead {
                        reader: r.get(0)?,
                        text: r.get(1)?,
                        written: Written {
                            width: r.get::<_, i64>(2)? as usize,
                            height: r.get::<_, i64>(3)? as usize,
                            rows: r.get::<_, i64>(4)? as usize,
                            pixels: r.get(5)?,
                        },
                    })
                },
            )
            .optional()?)
    }

    /// The page has another picture now.
    pub fn read_page_changed(&self, old: &str, new: &str) -> Result<()> {
        // Another page can show the old picture too, so it stays until nobody does (`prune`).
        self.conn.execute(
            "INSERT OR IGNORE INTO last_read
             SELECT ?2, reader, text, width, height, rows, pixels FROM last_read WHERE shown = ?1",
            params![old, new],
        )?;
        Ok(())
    }

    pub fn forget_old_last_reads(&self) -> Result<()> {
        self.conn.execute(
            "DELETE FROM last_read WHERE NOT EXISTS (SELECT 1 FROM pages WHERE hash = shown)",
            [],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prep::{self, Rgb};

    /// White paper with dark lines on the given rows.
    fn page(lines: &[usize]) -> Vec<u8> {
        let (width, height) = (60, 200);
        let mut data = vec![255u8; width * height * 3];
        for &y in lines {
            data[(y * width + 5) * 3..(y * width + 50) * 3].fill(0);
        }
        prep::encode(&Rgb {
            width,
            height,
            data,
        })
        .unwrap()
    }

    #[test]
    fn remembers_the_text_and_reader() -> Result<()> {
        let db = Db::open_in_memory()?;
        assert!(db.last_read("never")?.is_none());
        db.remember_read("blank", "hand", "nothing here", &page(&[]))?;
        assert!(db.last_read("blank")?.is_none());
        db.remember_read("page", "hand", "two lines", &page(&[20, 40]))?;
        let read = db.last_read("page")?.unwrap();
        assert_eq!(read.reader, "hand");
        assert_eq!(read.text, "two lines");
        Ok(())
    }

    #[test]
    fn added_is_the_new_lines_below() -> Result<()> {
        let db = Db::open_in_memory()?;
        let before = page(&[20, 40]);
        db.remember_read("page", "hand", "two lines", &before)?;
        let read = db.last_read("page")?.unwrap();
        assert_eq!(read.added(&page(&[20, 40, 90])), Some(page(&[90])));
        // An old line changed as well.
        assert_eq!(read.added(&page(&[20, 30, 40, 90])), None);
        // Nothing new below.
        assert_eq!(read.added(&before), None);
        Ok(())
    }

    #[test]
    fn goes_with_the_same_reader_or_an_ai_app() -> Result<()> {
        let db = Db::open_in_memory()?;
        let png = page(&[20, 40]);
        db.remember_read("page", "hand", "two lines", &png)?;
        let read = db.last_read("page")?.unwrap();
        assert!(read.goes_with("hand"));
        assert!(!read.goes_with("other"));
        db.remember_read("ai", &format!("{BY_AI}app"), "from an app", &png)?;
        let read = db.last_read("ai")?.unwrap();
        assert!(read.goes_with("hand"));
        assert!(read.goes_with(&format!("{BY_AI}app")));
        Ok(())
    }

    #[test]
    fn a_changed_picture_keeps_the_reading_until_no_page_shows_it() -> Result<()> {
        let db = Db::open_in_memory()?;
        db.remember_read("old", "hand", "two lines", &page(&[20, 40]))?;
        db.read_page_changed("image:old", "image:new")?;
        for hash in ["old", "new"] {
            let read = db.last_read(hash)?.unwrap();
            assert_eq!(read.reader, "hand");
            assert_eq!(read.text, "two lines");
        }
        db.forget_old_last_reads()?;
        assert!(db.last_read("old")?.is_none());
        assert!(db.last_read("new")?.is_none());
        Ok(())
    }
}
