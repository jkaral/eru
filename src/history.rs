//! Study history belongs to a page, wherever it goes. When a page is put in the middle of a
//! notebook, the ones after it move; when a notebook is renamed, eru sees one file disappear and
//! another one appear. Pages are recognized by what is on them (their hash), so that moving them
//! never counts as rewriting them, and their history, scores and reviews come along.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{Duration, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::db::{Db, OLDER};
use crate::lessons::course_of;
use crate::pdftext;

/// How long to remember the history of notes that are gone, in case they come back.
const REMEMBER_DAYS: i64 = 90;

pub const SCHEMA: &str = r#"
CREATE INDEX IF NOT EXISTS pages_hash ON pages(hash);
-- Pages of files that are gone: no text, only what is needed when they come back.
CREATE TABLE IF NOT EXISTS gone (
    source_path  TEXT NOT NULL,
    notebook     TEXT NOT NULL,
    page         INTEGER NOT NULL,
    hash         TEXT NOT NULL,
    revisions    INTEGER NOT NULL,
    first_seen   TEXT NOT NULL,
    last_changed TEXT NOT NULL,
    -- When it was changed, with spaces in between.
    events       TEXT NOT NULL,
    since        TEXT NOT NULL,
    PRIMARY KEY (source_path, page)
);
CREATE INDEX IF NOT EXISTS gone_hash ON gone(hash);
"#;

/// Where each old page is in the new version of a file: (old page, new page), counted from 1.
/// Pages that aren't in the result were taken out.
fn moves(old: &[(i64, String)], new: &[String]) -> Vec<(i64, i64)> {
    let mut places: HashMap<&str, Vec<i64>> = HashMap::new();
    for (page, hash) in (1..).zip(new) {
        places.entry(hash).or_default().push(page);
    }
    let mut out = vec![];
    let mut changed = vec![];
    // Pages that stayed where they are go first, or an equal one could take their place.
    let (same, others): (Vec<_>, Vec<_>) = old
        .iter()
        .partition(|(page, hash)| places.get(hash.as_str()).is_some_and(|p| p.contains(page)));
    for (page, hash) in same.into_iter().chain(others) {
        let free = places.get_mut(hash.as_str());
        let nearest = free.and_then(|p| {
            let i = (0..p.len()).min_by_key(|&i| (p[i] - page).abs())?;
            Some(p.remove(i))
        });
        match nearest {
            Some(to) => out.push((*page, to)),
            None => changed.push(*page),
        }
    }
    // What is on the others was changed. They moved as far as the page before them, or after them.
    out.sort_unstable();
    let known = out.clone();
    let mut taken: HashSet<i64> = out.iter().map(|(_, to)| *to).collect();
    for page in changed {
        let next = known.partition_point(|(p, _)| *p < page);
        let neighbor = known[..next].last().or(known.get(next));
        let to = page + neighbor.map_or(0, |(from, to)| to - from);
        if (1..=new.len() as i64).contains(&to) && taken.insert(to) {
            out.push((page, to));
        }
    }
    out.sort_unstable();
    out
}

/// How much of two pages has to be the same words for them to be one page, read by two versions of
/// eru. Of 406 pages of lecture notes that 0.8 and 0.9 read differently, 397 had more in common.
/// Pages that don't are taken for changed ones, as they always were.
const SAME_PAGE: f64 = 0.75;

/// Which old page is which new one, when `alike` says how much they have in common (0 to 1). Pages
/// stay in their order here: slides that build up are nearly the same as the ones next to them.
fn in_order(old: usize, new: usize, alike: impl Fn(usize, usize) -> f64) -> Vec<(usize, usize)> {
    // The most that the pages from `i` and from `j` on can have in common.
    let mut best = vec![vec![0f32; new + 1]; old + 1];
    let mut same = vec![vec![0f32; new]; old];
    for i in (0..old).rev() {
        for j in (0..new).rev() {
            let much = alike(i, j);
            if much >= SAME_PAGE {
                same[i][j] = much as f32;
            }
            let both = same[i][j] + best[i + 1][j + 1];
            best[i][j] = both.max(best[i + 1][j]).max(best[i][j + 1]);
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < old && j < new {
        if same[i][j] > 0. && best[i][j] == same[i][j] + best[i + 1][j + 1] {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if best[i][j] == best[i + 1][j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// The words of a page, sorted. Short ones are left out: in formulas, they are what changes most
/// when eru gets better at reading.
fn words_of(text: &str) -> Vec<String> {
    let plain: String = text.nfkd().filter(|c| !is_combining_mark(*c)).collect();
    let mut words: Vec<String> = plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 2)
        .map(str::to_lowercase)
        .collect();
    words.sort_unstable();
    words
}

/// How much of both lists (sorted) is the same, from 0 to 1.
fn in_common(a: &[String], b: &[String]) -> f64 {
    let (mut i, mut j, mut same) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
            Ordering::Equal => (i, j, same) = (i + 1, j + 1, same + 1),
        }
    }
    2. * f64::from(same) / (a.len() + b.len()).max(1) as f64
}

impl Db {
    /// An older eru read this file, and it changed since. Pages that only read differently now get
    /// their new hash here, so that they count as the same pages: nobody wrote them again.
    pub fn recognize_pages(&self, source: &str, new: &[(String, String)]) -> Result<()> {
        let old: Vec<(i64, String, Option<String>)> = self
            .conn
            .prepare(
                "SELECT id, hash, CASE WHEN NOT handwritten THEN text END FROM pages
                 WHERE source_path = ?1 ORDER BY page",
            )?
            .query_map(params![source], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let words = |text: &str| (words_of(text), text.chars().any(char::is_alphanumeric));
        let before: Vec<_> = old
            .iter()
            .map(|(_, _, text)| text.as_deref().map(words))
            .collect();
        let now: Vec<_> = new.iter().map(|(text, _)| words(text)).collect();
        let alike = |i: usize, j: usize| {
            if old[i].1 == new[j].1 {
                return 1.;
            }
            match (&before[i], &now[j]) {
                (Some((a, true)), (b, true)) => {
                    let much = in_common(a, b);
                    let text = old[i].2.as_deref().unwrap_or_default();
                    // Arabic and Hebrew were backwards, and words can have been in pieces.
                    let turned = || much < SAME_PAGE && pdftext::same_letters(text, &new[j].0);
                    if turned() { SAME_PAGE } else { much }
                }
                _ => 0.,
            }
        };
        let tx = self.conn.unchecked_transaction()?;
        for (i, j) in in_order(old.len(), new.len(), alike) {
            tx.execute(
                "UPDATE pages SET hash = ?2 WHERE id = ?1 AND hash != ?2",
                params![old[i].0, new[j].1],
            )?;
        }
        Ok(tx.commit()?)
    }

    /// Is this new file one that an older eru read, under another name or in another folder? Its
    /// pages can read differently now, so the file itself tells: it is as large and as old. Then it
    /// gets the history that was kept, under its new hashes.
    pub fn recognize_file(
        &self,
        (source, notebook): (&str, &str),
        (size, modified): (i64, i64),
        new: &[String],
    ) -> Result<()> {
        let gone: Option<String> = self
            .conn
            .prepare_cached(
                "SELECT source_path FROM gone JOIN kept ON name = ?1 || source_path
                 WHERE value = ?2 AND NOT EXISTS (SELECT 1 FROM pages WHERE source_path = ?3)
                 LIMIT 1",
            )?
            .query_row(params![OLDER, format!("{size} {modified}"), source], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(gone) = gone else { return Ok(()) };
        let tx = self.conn.unchecked_transaction()?;
        for (page, hash) in (1i64..).zip(new) {
            tx.execute(
                "UPDATE gone SET hash = ?3 WHERE source_path = ?1 AND page = ?2",
                params![gone, page, hash],
            )?;
        }
        bring_back(&tx, &gone, source, notebook)?;
        Ok(tx.commit()?)
    }

    /// Get a file's stored pages ready for a new version of it, which has pages with these
    /// hashes: put each one where it is now, and bring back the history of a file that is gone
    /// if this one is the same under another name.
    pub fn follow_pages(&self, source: &str, notebook: &str, new: &[String]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let mut old = pages_of(&tx, "pages", source)?;
        if old.is_empty()
            && let Some(before) = same_notebook_gone(&tx, new)?
        {
            bring_back(&tx, &before, source, notebook)?;
            old = pages_of(&tx, "pages", source)?;
        }
        if (1..).zip(new).eq(old.iter().map(|(p, h)| (*p, h))) {
            return Ok(tx.commit()?);
        }
        let to: HashMap<i64, i64> = moves(&old, new).into_iter().collect();
        if to.len() == old.len() && to.iter().all(|(from, to)| from == to) {
            return Ok(tx.commit()?);
        }
        // Out of each other's way first: a file can't have two pages with one number.
        tx.execute(
            "UPDATE pages SET page = -page WHERE source_path = ?1",
            params![source],
        )?;
        for (from, to) in &to {
            tx.execute(
                "UPDATE pages SET page = ?3 WHERE source_path = ?1 AND page = -?2",
                params![source, from, to],
            )?;
        }
        tx.execute(
            "DELETE FROM pages WHERE source_path = ?1 AND page < 0",
            params![source],
        )?;
        if !others_named(&tx, notebook, source)? {
            let scores: Vec<(i64, i64)> = tx
                .prepare("SELECT id, page FROM recalls WHERE notebook = ?1 AND page IS NOT NULL")?
                .query_map(params![notebook], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            for (id, page) in scores {
                // The score of a page that was taken out stays with the notebook.
                tx.execute(
                    "UPDATE recalls SET page = ?2 WHERE id = ?1",
                    params![id, to.get(&page)],
                )?;
            }
            // A question about a page that was taken out has nothing to show with its answer.
            let questions: Vec<(i64, i64)> = tx
                .prepare("SELECT id, page FROM questions WHERE notebook = ?1")?
                .query_map(params![notebook], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            for (id, page) in &questions {
                // Out of each other's way, like the pages above.
                tx.execute(
                    "UPDATE questions SET page = -?2 WHERE id = ?1",
                    params![id, page],
                )?;
            }
            for (id, page) in questions {
                match to.get(&page) {
                    Some(page) => tx.execute(
                        "UPDATE questions SET page = ?2 WHERE id = ?1",
                        params![id, page],
                    )?,
                    None => tx.execute("DELETE FROM questions WHERE id = ?1", params![id])?,
                };
            }
            let lessons: Vec<(i64, i64, i64)> = tx
                .prepare(
                    "SELECT id, first_page, last_page FROM lessons
                     WHERE notebook = ?1 AND first_page IS NOT NULL AND last_page IS NOT NULL",
                )?
                .query_map(params![notebook], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<_, _>>()?;
            for (id, first, last) in lessons {
                // From its first page that is still there to its last one.
                let mut still = old
                    .iter()
                    .filter(|(page, _)| (first..=last).contains(page))
                    .filter_map(|(page, _)| to.get(page));
                let Some(first) = still.next() else { continue };
                let last = still.next_back().unwrap_or(first);
                tx.execute(
                    "UPDATE lessons SET first_page = ?2, last_page = ?3 WHERE id = ?1",
                    params![id, first.min(last), first.max(last)],
                )?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Forget the history of notes that have been gone for long, and the handwriting read in
    /// pictures that no page shows any more: earlier versions of a page, and notes that are gone.
    /// Until then it is kept, because reading a renamed notebook again can take hours.
    pub fn forget_long_gone(&self) -> Result<()> {
        let before = Utc::now() - Duration::days(REMEMBER_DAYS);
        self.conn.execute(
            "DELETE FROM gone WHERE since < ?1",
            params![before.to_rfc3339()],
        )?;
        self.conn.execute(
            "DELETE FROM questions WHERE notebook NOT IN (SELECT notebook FROM pages)
             AND notebook NOT IN (SELECT notebook FROM gone)",
            [],
        )?;
        self.conn.execute(
            "DELETE FROM kept WHERE substr(name, 1, length(?1)) = ?1
             AND substr(name, length(?1) + 1) NOT IN (SELECT source_path FROM files)
             AND substr(name, length(?1) + 1) NOT IN (SELECT source_path FROM gone)",
            params![OLDER],
        )?;
        // Versions before 0.5 identified handwritten pages another way. Those are brought up to
        // date when their file is read, so wait for that.
        self.conn.execute(
            "DELETE FROM read_cache WHERE
             NOT EXISTS (SELECT 1 FROM pages WHERE hash = 'image:' || image_hash)
             AND NOT EXISTS (SELECT 1 FROM gone WHERE hash = 'image:' || image_hash)
             AND NOT EXISTS (SELECT 1 FROM pages WHERE handwritten = 1 AND hash NOT GLOB 'image:*')",
            [],
        )?;
        Ok(())
    }

    /// Give the notebooks whose files `name` calls something else than their old name that new one, with all that is
    /// stored under the old one. Their files are where they were: the student chose the folder around
    /// the one they had chosen before, or the folder inside it.
    pub fn rename_notebooks(&self, name: impl Fn(&str, &str) -> Option<String>) -> Result<()> {
        let all: Vec<(String, String)> = self
            .conn
            .prepare("SELECT DISTINCT source_path, notebook FROM pages")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut all: Vec<(String, String, String)> = all
            .into_iter()
            .filter_map(|(source, old)| Some((name(&source, &old)?, source, old)))
            .filter(|(new, _, old)| new != old)
            .collect();
        // "Biology/Cells" gets its longer name before "Cells" takes that one, and the other way
        // around when names get shorter.
        all.sort_by_key(|(new, _, old)| {
            let long = old.len() as i64;
            if new.len() > old.len() { -long } else { long }
        });
        for (new, source, old) in all {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute(
                "UPDATE pages SET notebook = ?3 WHERE source_path = ?1 AND notebook = ?2",
                params![source, old, new],
            )?;
            move_name(&tx, (&old, &source), (&new, &source))?;
            tx.commit()?;
        }
        Ok(())
    }

    /// What a course is called whose notebooks were last seen moving to another folder.
    pub fn new_name_of(&self, course: &str) -> Result<Option<String>> {
        self.kept(&renamed(course))
    }

    /// Forget a file, except when its pages were studied: that is kept for a while. If another file has the same pages, it
    /// is the new name of this one, and gets the history right away.
    pub fn remove_file(&self, source: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM gone WHERE source_path = ?1
             AND EXISTS (SELECT 1 FROM pages WHERE source_path = ?1)",
            params![source],
        )?;
        tx.execute(
            "INSERT INTO gone SELECT source_path, notebook, page, hash, revisions,
                first_seen, last_changed,
                (SELECT COALESCE(group_concat(at, ' '), '') FROM events WHERE page_id = pages.id), ?2
             FROM pages WHERE source_path = ?1",
            params![source, Utc::now().to_rfc3339()],
        )?;
        tx.execute("DELETE FROM pages WHERE source_path = ?1", params![source])?;
        tx.execute("DELETE FROM files WHERE source_path = ?1", params![source])?;
        if let Some(copy) = same_notebook_here(&tx, source)? {
            hand_over(&tx, source, &copy)?;
        }
        Ok(tx.commit()?)
    }
}

/// The page numbers and hashes of a file, in `pages` or in `gone`.
fn pages_of(conn: &Connection, table: &str, source: &str) -> Result<Vec<(i64, String)>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT page, hash FROM {table} WHERE source_path = ?1 ORDER BY page"
    ))?;
    let rows = stmt.query_map(params![source], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Which files in `table` have a page with this hash.
fn with_hash(conn: &Connection, table: &str, hash: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT DISTINCT source_path FROM {table} WHERE hash = ?1 LIMIT 20"
    ))?;
    let rows = stmt.query_map(params![hash], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The most frequent file, with how many times it is there.
fn most(files: Vec<String>) -> Option<(String, usize)> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for f in files {
        *counts.entry(f).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|a, b| (a.1, &b.0).cmp(&(b.1, &a.0)))
}

fn different(pages: Vec<(i64, String)>) -> HashSet<String> {
    pages.into_iter().map(|(_, hash)| hash).collect()
}

/// The file that is gone and had these pages. Pages that other notebooks have too, such as empty ones, say nothing.
fn same_notebook_gone(conn: &Connection, new: &[String]) -> Result<Option<String>> {
    let any: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM gone)", [], |r| r.get(0))?;
    if !any {
        return Ok(None);
    }
    let mut found = vec![];
    for hash in new.iter().collect::<HashSet<_>>() {
        if with_hash(conn, "pages", hash)?.is_empty() {
            found.extend(with_hash(conn, "gone", hash)?);
        }
    }
    let Some((source, same)) = most(found) else {
        return Ok(None);
    };
    let before = different(pages_of(conn, "gone", &source)?).len();
    let now = new.iter().collect::<HashSet<_>>().len();
    Ok(is_same(same, before, now).then_some(source))
}

/// The other way around: the file in the index that has the pages of one that is gone.
fn same_notebook_here(conn: &Connection, gone: &str) -> Result<Option<String>> {
    let hashes = different(pages_of(conn, "gone", gone)?);
    let mut found = vec![];
    for hash in &hashes {
        let files = with_hash(conn, "pages", hash)?;
        if files.len() == 1 {
            found.extend(files);
        }
    }
    let Some((source, same)) = most(found) else {
        return Ok(None);
    };
    let now = different(pages_of(conn, "pages", &source)?).len();
    Ok(is_same(same, hashes.len(), now).then_some(source))
}

/// Two files are one notebook when most of the pages of both are the same. Less could be a
/// template: many notebooks begin with the same cover and an empty page.
fn is_same(same: usize, before: usize, now: usize) -> bool {
    same * 2 > before.max(now)
}

/// Put the pages of a file that is gone back under a new name. Their text follows, because
/// whoever calls this is about to store it.
fn bring_back(conn: &Connection, gone: &str, source: &str, notebook: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO pages (notebook, source_path, page, text, hash, revisions, first_seen,
                            last_changed)
         SELECT ?3, ?2, page, '', hash, revisions, first_seen, last_changed FROM gone
         WHERE source_path = ?1",
        params![gone, source, notebook],
    )?;
    for (page, hash) in pages_of(conn, "gone", gone)? {
        let id = conn.query_row(
            "SELECT id FROM pages WHERE source_path = ?1 AND page = ?2 AND hash = ?3",
            params![source, page, hash],
            |r| r.get(0),
        )?;
        restore_events(conn, gone, page, id)?;
    }
    rename_notebook(conn, gone, source, notebook)
}

/// Give the pages of `source` the history of the same pages in a file that is gone.
fn hand_over(conn: &Connection, gone: &str, source: &str) -> Result<()> {
    for (page, hash) in pages_of(conn, "gone", gone)? {
        // Only a page that hasn't changed since eru first saw it has no history of its own.
        let id: Option<i64> = conn
            .query_row(
                "SELECT id FROM pages WHERE source_path = ?1 AND hash = ?2 AND revisions = 1
                 ORDER BY abs(page - ?3) LIMIT 1",
                params![source, hash, page],
                |r| r.get(0),
            )
            .optional()?;
        let Some(id) = id else { continue };
        conn.execute(
            "UPDATE pages SET (revisions, first_seen, last_changed) =
                (SELECT revisions, first_seen, last_changed FROM gone
                 WHERE source_path = ?1 AND page = ?2) WHERE id = ?3",
            params![gone, page, id],
        )?;
        conn.execute("DELETE FROM events WHERE page_id = ?1", params![id])?;
        restore_events(conn, gone, page, id)?;
    }
    let notebook: String = conn.query_row(
        "SELECT notebook FROM pages WHERE source_path = ?1 LIMIT 1",
        params![source],
        |r| r.get(0),
    )?;
    rename_notebook(conn, gone, source, &notebook)
}

fn restore_events(conn: &Connection, gone: &str, page: i64, id: i64) -> Result<()> {
    let events: String = conn.query_row(
        "SELECT events FROM gone WHERE source_path = ?1 AND page = ?2",
        params![gone, page],
        |r| r.get(0),
    )?;
    for at in events.split_whitespace() {
        conn.execute(
            "INSERT INTO events (page_id, at) VALUES (?1, ?2)",
            params![id, at],
        )?;
    }
    Ok(())
}

/// Does another file have a notebook with this name? eru can't tell whose scores are whose then.
fn others_named(conn: &Connection, notebook: &str, source: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM pages WHERE notebook = ?1 AND source_path != ?2)",
        params![notebook, source],
        |r| r.get(0),
    )?)
}

/// Move what is stored under a notebook's name, and forget that its file is gone.
fn rename_notebook(conn: &Connection, gone: &str, source: &str, new: &str) -> Result<()> {
    let old: String = conn.query_row(
        "SELECT notebook FROM gone WHERE source_path = ?1 LIMIT 1",
        params![gone],
        |r| r.get(0),
    )?;
    conn.execute("DELETE FROM gone WHERE source_path = ?1", params![gone])?;
    move_name(conn, (&old, gone), (new, source))
}

/// Move what is stored under a notebook's name to its new one. Both come with their file.
fn move_name(
    conn: &Connection,
    (old, gone): (&str, &str),
    (new, source): (&str, &str),
) -> Result<()> {
    if old != new && !others_named(conn, old, gone)? {
        for table in ["reviews", "recalls", "lessons", "questions"] {
            conn.execute(
                &format!("UPDATE OR REPLACE {table} SET notebook = ?2 WHERE notebook = ?1"),
                params![old, new],
            )?;
        }
    }
    // The courses to study and their exams are in the settings, by name.
    let (from, to) = (course_of(old, gone), course_of(new, source));
    if from.to_lowercase() != to.to_lowercase() {
        conn.execute(
            "UPDATE OR IGNORE lessons SET course = ?3 WHERE notebook = ?1 AND course = ?2",
            params![new, from, to],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO kept (name, value) VALUES (?1, ?2)",
            params![renamed(&from), to],
        )?;
        move_planned(conn, source, &from, &to)?;
    }
    Ok(())
}

/// Lessons that were planned without any notes follow when the whole course has another name. One
/// note that moves to another course doesn't take them along.
fn move_planned(conn: &Connection, source: &str, from: &str, to: &str) -> Result<()> {
    let planned: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM lessons WHERE course = ?1 AND notebook IS NULL)",
        params![from],
        |r| r.get(0),
    )?;
    if !planned {
        return Ok(());
    }
    let mut stmt =
        conn.prepare("SELECT DISTINCT notebook, source_path FROM pages WHERE source_path != ?1")?;
    let others = stmt.query_map(params![source], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for other in others {
        let (notebook, path) = other?;
        let course = course_of(&notebook, &path).to_lowercase();
        if course == from.to_lowercase() || course == to.to_lowercase() {
            return Ok(());
        }
    }
    conn.execute(
        "UPDATE OR IGNORE lessons SET course = ?2 WHERE course = ?1 AND notebook IS NULL",
        params![from, to],
    )?;
    Ok(())
}

/// Under which name `kept` has what a course is called now.
fn renamed(course: &str) -> String {
    format!("renamed course: {}", course.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::PageInput;

    #[test]
    fn pages_that_build_up_stay_in_order() {
        let much = |old: &[&str], new: &[&str]| {
            in_order(old.len(), new.len(), |i, j| {
                in_common(&words_of(old[i]), &words_of(new[j]))
            })
        };
        // A slide was put in front of three that are nearly the same.
        let slides = ["heat sort insert", "heat sort insert merge", "trees"];
        let now = ["graphs", slides[0], slides[1], slides[2]];
        assert_eq!(much(&slides, &now), [(0, 1), (1, 2), (2, 3)]);
        assert_eq!(much(&now, &slides), [(1, 0), (2, 1), (3, 2)]);
        assert_eq!(much(&["cells and enzymes"], &["waves and light"]), []);
        assert_eq!(much(&[], &["x"]), []);
    }

    fn follow(old: &str, new: &str) -> Vec<(i64, i64)> {
        let old: Vec<_> = (1..).zip(old.chars().map(String::from)).collect();
        let new: Vec<_> = new.chars().map(String::from).collect();
        moves(&old, &new)
    }

    #[test]
    fn follows_pages_to_their_new_place() {
        assert_eq!(follow("abc", "abcd"), [(1, 1), (2, 2), (3, 3)]);
        assert_eq!(follow("abc", "xabc"), [(1, 2), (2, 3), (3, 4)]);
        assert_eq!(follow("abc", "ac"), [(1, 1), (3, 2)]);
        assert_eq!(follow("abc", "cab"), [(1, 2), (2, 3), (3, 1)]);
        // B is a changed b, also when it moved.
        assert_eq!(follow("abc", "aBc"), [(1, 1), (2, 2), (3, 3)]);
        assert_eq!(follow("abc", "xaBc"), [(1, 2), (2, 3), (3, 4)]);
        assert_eq!(follow("abc", "xAbc"), [(1, 2), (2, 3), (3, 4)]);
        // Everything changed, or there are equal empty pages.
        assert_eq!(follow("ab", "ABC"), [(1, 1), (2, 2)]);
        assert_eq!(follow("a__b", "a_x_b"), [(1, 1), (2, 2), (3, 4), (4, 5)]);
        assert_eq!(follow("abc", ""), []);
    }

    #[test]
    fn forgets_the_handwriting_of_notes_that_are_gone() -> Result<()> {
        let db = Db::open_in_memory()?;
        let store = |picture: &str| -> Result<()> {
            db.store_read(picture, "builtin", "my notes")?;
            let page = PageInput {
                notebook: "Maths",
                source_path: "/n/Maths.pdf",
                page: 1,
                text: "my notes",
                image_path: None,
                flagged: false,
                handwritten: true,
                fingerprint: picture,
            };
            db.upsert_page(&page, Utc::now())?;
            Ok(())
        };
        let kept = |picture: &str| db.cached_read(picture, "builtin").unwrap().is_some();
        store("a")?;
        db.forget_long_gone()?;
        assert!(kept("a"));

        // The student wrote more: the page has another picture now.
        store("b")?;
        db.forget_long_gone()?;
        assert!(!kept("a") && kept("b"));

        // It may only have been renamed.
        db.remove_file("/n/Maths.pdf")?;
        db.forget_long_gone()?;
        assert!(kept("b"));
        db.conn.execute(
            "UPDATE gone SET since = ?1",
            params![(Utc::now() - Duration::days(REMEMBER_DAYS + 1)).to_rfc3339()],
        )?;
        db.forget_long_gone()?;
        assert!(!kept("b"));
        Ok(())
    }
}
