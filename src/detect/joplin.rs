//! Notes from Joplin's desktop app. Joplin keeps them in one database on this computer, so eru
//! writes them as Markdown files into its own data folder and reads those like any other notes.
//! It only ever reads from Joplin.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, Row};
use tracing::warn;

use crate::config::{Config, full_path};
use crate::detect::Found;
use crate::drive::{free_name, safe_name};

/// Joplin's name for notes that are written in HTML, such as saved web pages.
const HTML: i64 = 2;
/// Titles can be whole sentences, but Windows stops at 260 letters for the full path.
const LONGEST_NAME: usize = 80;

/// Where Joplin keeps its notes. The help pages name the first one; the other is Flathub's.
fn profile(home: &Path) -> Option<PathBuf> {
    [
        ".config/joplin-desktop",
        ".var/app/net.cozic.joplin_desktop/config/joplin-desktop",
    ]
    .map(|p| home.join(p))
    .into_iter()
    .find(|p| p.join("database.sqlite").is_file())
}

fn mirror_root(data_dir: &Path) -> PathBuf {
    data_dir.join("joplin")
}

/// Offer Joplin's notes when it's on this computer.
pub fn find(home: &Path, data_dir: &Path) -> Option<Found> {
    profile(home)?;
    // Only a folder that exists can be added.
    let root = mirror_root(data_dir);
    std::fs::create_dir_all(&root).ok()?;
    Some(Found {
        path: full_path(&root).ok()?,
        label: "Joplin".into(),
    })
}

/// Did the user add Joplin's notes?
pub fn is_added(cfg: &Config) -> bool {
    full_path(&mirror_root(&cfg.data_dir)).is_ok_and(|root| cfg.folders.contains(&root))
}

/// Bring eru's copy up to date, or remove it when the user removed the folder. Returns how many
/// files changed.
pub fn sync(cfg: &Config) -> Result<usize> {
    let root = mirror_root(&cfg.data_dir);
    if !root.is_dir() {
        return Ok(0);
    }
    if !is_added(cfg) {
        return mirror(&root, &[]);
    }
    let home = directories::BaseDirs::new().context("no home folder")?;
    // Joplin may be on a drive that isn't there right now. The copy stays.
    let Some(profile) = profile(home.home_dir()) else {
        return Ok(0);
    };
    mirror(&root, &everything(&profile)?)
}

struct Note {
    folder: PathBuf,
    title: String,
    text: String,
    changed: SystemTime,
}

/// The notes of every profile. Those beyond the first are in a folder with the profile's name.
fn everything(profile: &Path) -> Result<Vec<Note>> {
    let mut all = notes(&profile.join("database.sqlite"), Path::new(""))?;
    let list: serde_json::Value = std::fs::read_to_string(profile.join("profiles.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    for p in list["profiles"].as_array().into_iter().flatten() {
        let (Some(id), Some(name)) = (p["id"].as_str(), p["name"].as_str()) else {
            continue;
        };
        let database = profile.join(format!("profile-{id}/database.sqlite"));
        if database.is_file() {
            all.extend(notes(&database, &file_name(name))?);
        }
    }
    Ok(all)
}

fn notes(database: &Path, below: &Path) -> Result<Vec<Note>> {
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    // Joplin may be writing.
    db.busy_timeout(Duration::from_secs(5))?;
    // Newer versions have more columns, so take what is there.
    let mut folders: HashMap<String, (String, String)> = HashMap::new();
    let mut stmt = db.prepare("SELECT * FROM folders")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        if number(r, "deleted_time") == 0 {
            folders.insert(r.get("id")?, (r.get("title")?, r.get("parent_id")?));
        }
    }
    let mut stmt = db.prepare("SELECT * FROM notes ORDER BY created_time, id")?;
    let mut rows = stmt.query([])?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        // In the bin, a second version from syncing, not decrypted yet, or locked by the user.
        let skip = [
            "deleted_time",
            "is_conflict",
            "encryption_applied",
            "is_locked",
        ];
        if skip.iter().any(|c| number(r, c) != 0) {
            continue;
        }
        let parent: String = r.get("parent_id")?;
        // A note whose folder is in the bin is in the bin too.
        if !parent.is_empty() && !folders.contains_key(&parent) {
            continue;
        }
        let (title, body): (String, String) = (r.get("title")?, r.get("body")?);
        let body = match number(r, "markup_language") {
            HTML => plain(&body),
            _ => without_ids(&body),
        };
        let millis = number(r, "user_updated_time").max(number(r, "updated_time"));
        out.push(Note {
            folder: below.join(place(&folders, &parent)),
            text: format!("# {title}\n\n{}\n", body.trim()),
            title,
            changed: SystemTime::UNIX_EPOCH + Duration::from_millis(millis.max(0) as u64),
        });
    }
    Ok(out)
}

/// 0 for a column that this version of Joplin doesn't have.
fn number(r: &Row, column: &str) -> i64 {
    r.get(column).unwrap_or(0)
}

/// The folder a note is in, with the folders around it.
fn place(folders: &HashMap<String, (String, String)>, id: &str) -> PathBuf {
    let (mut names, mut id) = (vec![], id);
    // Damaged data could lead in a circle.
    while let Some((title, parent)) = folders.get(id).filter(|_| names.len() < 20) {
        names.push(file_name(title));
        id = parent;
    }
    names.iter().rev().collect()
}

fn file_name(title: &str) -> PathBuf {
    let short: String = title.trim().chars().take(LONGEST_NAME).collect();
    let name = safe_name(&short);
    // Files that start with a dot are hidden, and eru leaves those alone.
    match name.strip_prefix('.') {
        Some(rest) => format!("_{rest}").into(),
        None => name.into(),
    }
}

/// Pictures and links to other notes look like `](:/0123…)`. The number means nothing outside Joplin.
fn without_ids(body: &str) -> String {
    let mut parts = body.split("](:/");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        out.push(']');
        match part.split_once(')') {
            Some((id, rest)) if !id.contains(char::is_whitespace) => out.push_str(rest),
            _ => {
                out.push_str("(:/");
                out.push_str(part);
            }
        }
    }
    out
}

/// The words of an HTML page.
fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some((text, tag)) = rest.split_once('<') {
        out.push_str(text);
        // What is inside these isn't for reading.
        let lower = tag.get(..7).unwrap_or(tag).to_ascii_lowercase();
        let end = ["script", "style"]
            .into_iter()
            .find(|t| lower.starts_with(t))
            .map_or(">".to_string(), |t| format!("</{t}>"));
        let Some((name, after)) = tag.split_once(end.as_str()) else {
            rest = "";
            break;
        };
        let name = name.trim_start_matches('/').to_ascii_lowercase();
        let name = name.split(|c: char| !c.is_alphanumeric()).next();
        let block = [
            "p", "div", "br", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "pre", "table",
        ];
        if name.is_some_and(|n| block.contains(&n)) {
            out.push('\n');
        }
        rest = after;
    }
    out.push_str(rest);
    let out = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let lines = out.lines().map(str::trim).filter(|l| !l.is_empty());
    lines.collect::<Vec<_>>().join("\n")
}

/// Make the files under `root` say what `notes` say.
fn mirror(root: &Path, notes: &[Note]) -> Result<usize> {
    let mut changed = 0;
    let (mut taken, mut keep) = (HashSet::new(), HashSet::new());
    for n in notes {
        let name = file_name(&n.title).to_string_lossy().to_string();
        let rel = free_name(&mut taken, |i| match i {
            1 => n.folder.join(format!("{name}.md")),
            i => n.folder.join(format!("{name} ({i}).md")),
        });
        let path = root.join(&rel);
        // Written first: a note that got other capitals is still the same file on Windows and Mac.
        keep.insert(rel.to_string_lossy().to_lowercase());
        if std::fs::read_to_string(&path).is_ok_and(|old| old == n.text) {
            continue;
        }
        if let Err(e) = write(&path, n) {
            warn!(note = %rel.display(), error = %e, "could not copy a note from Joplin");
            continue;
        }
        changed += 1;
    }
    // The deepest first, so that folders are empty when it's their turn.
    for entry in walkdir::WalkDir::new(root)
        .min_depth(1)
        .contents_first(true)
    {
        let Ok(entry) = entry else { continue };
        let rel = entry.path().strip_prefix(root).unwrap_or(entry.path());
        if entry.file_type().is_dir() {
            // Only works for empty ones.
            let _ = std::fs::remove_dir(entry.path());
        } else if !keep.contains(&rel.to_string_lossy().to_lowercase())
            && std::fs::remove_file(entry.path()).is_ok()
        {
            changed += 1;
        }
    }
    Ok(changed)
}

/// The file gets the date of the note, because that is when the user studied.
fn write(path: &Path, n: &Note) -> Result<()> {
    std::fs::create_dir_all(path.parent().context("no folder")?)?;
    // Under another name first, so that eru never reads half a note.
    let new = path.with_extension("new");
    std::fs::write(&new, &n.text)?;
    std::fs::File::options()
        .write(true)
        .open(&new)?
        .set_modified(n.changed)?;
    Ok(std::fs::rename(&new, path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database like Joplin 3 makes, with only the columns eru looks at.
    fn joplin(home: &Path) -> Connection {
        let dir = home.join(".config/joplin-desktop");
        std::fs::create_dir_all(&dir).unwrap();
        let db = Connection::open(dir.join("database.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TABLE folders (id TEXT, title TEXT, parent_id TEXT, deleted_time INT DEFAULT 0);
             CREATE TABLE notes (id TEXT, parent_id TEXT, title TEXT, body TEXT, created_time INT DEFAULT 0,
                updated_time INT DEFAULT 0, user_updated_time INT DEFAULT 1700000000000,
                is_conflict INT DEFAULT 0, encryption_applied INT DEFAULT 0, is_locked INT DEFAULT 0,
                markup_language INT DEFAULT 1, deleted_time INT DEFAULT 0);
             INSERT INTO folders (id, title, parent_id) VALUES ('b', 'Biology', ''), ('w', 'Week 1/2', 'b');
             INSERT INTO notes (id, parent_id, title, body) VALUES
                ('1', 'w', 'Cells', 'ATP ![cell.png](:/0123) and [this](https://a.b)'),
                ('2', 'w', 'cells', 'The same name'),
                ('3', 'b', '.hidden?', 'Not hidden');",
        )
        .unwrap();
        db
    }

    fn files(root: &Path) -> Vec<String> {
        let mut all: Vec<String> = walkdir::WalkDir::new(root)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| {
                e.path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        all.sort();
        all
    }

    #[test]
    fn copies_notes_and_follows_changes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (home, root) = (dir.path().join("home"), dir.path().join("data/joplin"));
        assert!(find(&home, &dir.path().join("data")).is_none());
        let db = joplin(&home);
        assert_eq!(
            find(&home, &dir.path().join("data")).unwrap().label,
            "Joplin"
        );
        let copy = || mirror(&root, &everything(&profile(&home).unwrap())?);
        assert_eq!(copy()?, 3);
        let names = [
            "Biology/Week 1_2/Cells.md",
            "Biology/Week 1_2/cells (2).md",
            "Biology/_hidden_.md",
        ];
        assert_eq!(files(&root), names);
        let first = root.join(names[0]);
        let text = std::fs::read_to_string(&first)?;
        assert_eq!(text, "# Cells\n\nATP ![cell.png] and [this](https://a.b)\n");
        let day = SystemTime::UNIX_EPOCH + Duration::from_millis(1_700_000_000_000);
        assert_eq!(std::fs::metadata(&first)?.modified()?, day);
        // Nothing changed, so nothing is written.
        assert_eq!(copy()?, 0);

        db.execute_batch(
            "UPDATE notes SET body = 'New' WHERE id = '1'; UPDATE notes SET deleted_time = 5 WHERE id = '2';
             UPDATE folders SET title = 'Bio' WHERE id = 'b';",
        )?;
        copy()?;
        assert_eq!(files(&root), ["Bio/Week 1_2/Cells.md", "Bio/_hidden_.md"]);
        assert!(!root.join("Biology").exists());
        // Removed from eru: nothing of it stays behind.
        assert_eq!(mirror(&root, &[])?, 2);
        assert_eq!(std::fs::read_dir(&root)?.count(), 0);
        Ok(())
    }

    #[test]
    fn leaves_out_what_the_user_cannot_see() -> Result<()> {
        let home = tempfile::tempdir()?;
        let db = joplin(home.path());
        for column in [
            "deleted_time",
            "is_conflict",
            "encryption_applied",
            "is_locked",
        ] {
            db.execute_batch(&format!("UPDATE notes SET {column} = 1 WHERE id = '1'"))?;
            assert_eq!(
                everything(&profile(home.path()).unwrap())?.len(),
                2,
                "{column}"
            );
            db.execute_batch(&format!("UPDATE notes SET {column} = 0"))?;
        }
        // A folder in the bin takes its notes along.
        db.execute_batch("UPDATE folders SET deleted_time = 1 WHERE id = 'w'")?;
        assert_eq!(everything(&profile(home.path()).unwrap())?.len(), 1);
        // Older versions have no bin and no locks.
        db.execute_batch("ALTER TABLE notes DROP COLUMN is_locked; ALTER TABLE notes DROP COLUMN deleted_time; ALTER TABLE folders DROP COLUMN deleted_time")?;
        assert_eq!(everything(&profile(home.path()).unwrap())?.len(), 3);
        Ok(())
    }

    #[test]
    fn a_second_profile_gets_its_own_folder() -> Result<()> {
        let home = tempfile::tempdir()?;
        joplin(home.path());
        let dir = home.path().join(".config/joplin-desktop");
        std::fs::create_dir(dir.join("profile-x1"))?;
        std::fs::copy(
            dir.join("database.sqlite"),
            dir.join("profile-x1/database.sqlite"),
        )?;
        let list =
            r#"{"profiles": [{"name": "Default", "id": "default"}, {"name": "Work", "id": "x1"}]}"#;
        std::fs::write(dir.join("profiles.json"), list)?;
        let all = everything(&dir)?;
        assert_eq!(all.len(), 6);
        assert!(all[3].folder.starts_with("Work/Biology"));
        Ok(())
    }

    #[test]
    fn keeps_only_the_words_of_a_web_page() {
        let html = "<style>p{a:b}</style><h1>Cells &amp; more</h1><p>ATP is <b>energy</b>.<br/>2 &lt; 3<script>if (a<b) x()</script>";
        assert_eq!(plain(html), "Cells & more\nATP is energy.\n2 < 3");
        assert_eq!(without_ids("a](:/ not a link"), "a](:/ not a link");
    }
}
