//! `eru setup`: one guided command from download to working.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::config::{Config, full_path};
use crate::db::Db;
use crate::drive::{self, DriveConfig, percent_decode};
use crate::{connect, detect, ingest, reader};

/// Google OAuth client baked in at build time (set as a CI secret for releases), if any.
pub fn builtin_google_client() -> Option<(String, String)> {
    let id = option_env!("ERU_GOOGLE_CLIENT_ID")
        .map(str::to_string)
        .or_else(|| std::env::var("ERU_GOOGLE_CLIENT_ID").ok())?;
    let secret = option_env!("ERU_GOOGLE_CLIENT_SECRET")
        .map(str::to_string)
        .or_else(|| std::env::var("ERU_GOOGLE_CLIENT_SECRET").ok())
        .unwrap_or_default();
    Some((id, secret))
}

struct Prompt {
    yes: bool,
}

impl Prompt {
    fn line(&self, question: &str) -> String {
        if self.yes {
            return String::new();
        }
        print!("{question} ");
        let _ = std::io::stdout().flush();
        let mut s = String::new();
        let _ = std::io::stdin().lock().read_line(&mut s);
        s.trim().to_string()
    }

    fn confirm(&self, question: &str, default: bool) -> bool {
        let hint = if default { "[Y/n]" } else { "[y/N]" };
        match self
            .line(&format!("{question} {hint}"))
            .to_lowercase()
            .as_str()
        {
            "" => default,
            a => a.starts_with('y'),
        }
    }

    /// Ask for numbers from a list until the answer makes sense. Empty when they just press Enter.
    fn pick(&self, question: &str, count: usize) -> Vec<usize> {
        loop {
            match numbers(&self.line(question), count) {
                Some(picked) => return picked,
                None => println!("  Type numbers from the list, for example: 1 3"),
            }
        }
    }
}

/// The numbers in an answer like "1 3" or "1, 3". `None` when something in it isn't a number from
/// the list. 0 stands for none of them.
fn numbers(answer: &str, count: usize) -> Option<Vec<usize>> {
    answer
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|n| !n.is_empty())
        .map(|n| n.parse().ok().filter(|n| *n <= count))
        .collect()
}

/// A terminal puts \ in front of a space, ~, bracket or apostrophe. The character after it is real.
fn dropped_backslashes(answer: &str) -> String {
    let mut out = String::with_capacity(answer.len());
    let mut chars = answer.chars();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(next) = chars.next()
        {
            out.push(next);
        } else {
            out.push(c);
        }
    }
    out
}

/// "/" or "C:\", which has programs and settings on it. A USB stick or "G:\" has not.
pub fn is_whole_computer(path: &Path, home: &Path) -> bool {
    path.parent().is_none() && home.starts_with(path)
}

/// What is wrong with a path that eru can't open, in words that help to fix it.
pub fn what_is_wrong(answer: &str, path: &Path) -> String {
    let answer = answer.trim();
    if answer.is_empty() {
        return "Paste the path of a folder first.".into();
    }
    if answer.starts_with("https://") || answer.starts_with("http://") {
        return "That's a web address, and eru reads folders on this computer. For notes in Google Drive, install its desktop app or sign in under Settings.".into();
    }
    if path.is_file()
        && let Some(folder) = path.parent()
    {
        return format!(
            "That's a file. Add the folder it is in: {}",
            folder.display()
        );
    }
    // Where the path stops being right, which shows a word that was mistyped.
    let there = path.ancestors().skip(1).find(|p| p.is_dir());
    match there.filter(|p| p.parent().is_some()) {
        Some(there) => {
            let missing = path.strip_prefix(there).ok().and_then(|r| r.iter().next());
            format!(
                "That folder doesn't exist on this computer. There is no \"{}\" in {}",
                missing.unwrap_or_default().to_string_lossy(),
                there.display()
            )
        }
        None => "That folder doesn't exist on this computer.".into(),
    }
}

/// A path pasted into setup or the window: quotes off, `~` is the home folder, and on a Mac or Linux without the
/// backslashes of a dragged folder.
pub fn folder_path(answer: &str, home: &Path) -> PathBuf {
    let answer = answer.trim();
    let (answer, quoted) = match answer
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| answer.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
    {
        Some(inner) => (inner, true),
        None => (answer, false),
    };
    // What some file managers and browsers copy, such as file:///C:/My%20Notes.
    if let Some(address) = answer.strip_prefix("file://") {
        let path = percent_decode(&address.replace('+', "%2B"));
        let drive = cfg!(windows) && path.starts_with('/') && path.get(2..3) == Some(":");
        return PathBuf::from(if drive { &path[1..] } else { &path });
    }
    let owned;
    let answer = if cfg!(windows) || quoted {
        answer
    } else {
        owned = dropped_backslashes(answer);
        &owned
    };
    if answer == "~" {
        return home.to_path_buf();
    }
    match answer.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(answer),
    }
}

pub fn run(yes: bool) -> Result<()> {
    let p = Prompt { yes };
    let home = directories::BaseDirs::new()
        .map(|b| b.home_dir().to_path_buf())
        .unwrap_or_default();
    let mut cfg = Config::load_or_new()?;

    println!("\n== 1. Your notes ==\n");
    let found: Vec<_> = detect::find(&home)
        .into_iter()
        .filter(|f| !cfg.folders.contains(&f.path))
        .collect();
    if found.is_empty() {
        println!("No note folders found automatically.");
    } else {
        println!("Found these note folders:");
        for (i, f) in found.iter().enumerate() {
            println!("  {}. {}\n     {}", i + 1, f.label, f.path.display());
        }
        let picked = p.pick(
            "\nPress Enter to use all of them, or type the numbers to use (e.g. 1 3), or 0 for none:",
            found.len(),
        );
        for (i, f) in found.iter().enumerate() {
            if picked.is_empty() || picked.contains(&(i + 1)) {
                cfg.folders.push(f.path.clone());
            }
        }
    }
    loop {
        let extra = p.line("Add another folder (paste its path, or press Enter to continue):");
        if extra.is_empty() {
            break;
        }
        let path = folder_path(&extra, &home);
        match full_path(&path) {
            Ok(path) if cfg.folders.contains(&path) => println!("  That folder is chosen already."),
            Ok(path) if is_whole_computer(&path, &home) => {
                println!("  That's the whole computer. Choose the folder your notes are in.");
            }
            Ok(path) if path.is_dir() => cfg.folders.push(path),
            _ => println!("  {}", what_is_wrong(&extra, &path)),
        }
    }

    println!("\n== 2. Google Drive (optional) ==\n");
    setup_drive(&p, &mut cfg)?;

    if cfg.folders.is_empty() {
        println!(
            "\nNo folders chosen, so there's nothing to index yet. Run `eru setup` again any time."
        );
    }
    cfg.save()?;
    detect::sync_apps(&cfg);

    println!("\n== 3. Your AI apps ==\n");
    let mut any = false;
    for app in connect::APPS {
        if connect::is_installed(app.id) {
            any = true;
            if p.confirm(&format!("Connect eru to {}?", app.name), true) {
                match connect::run(app.id) {
                    Ok(next) => println!("  {next}"),
                    Err(e) => println!("  Couldn't connect {}: {e}", app.name),
                }
            }
        }
    }
    if !any {
        println!(
            "No AI apps found. Later, run `eru connect claude-desktop` (or chatgpt, cursor, claude-code, vscode, gemini-cli, grok, muse-code, openclaw)."
        );
    }

    println!("\n== 4. First index ==\n");
    if let Some(d) = &cfg.drive {
        match drive::sync(d, &cfg.data_dir, &|| true) {
            Ok(s) if s.changed > 0 => {
                println!("Downloaded {} files from Google Drive.", s.changed)
            }
            Ok(_) => {}
            Err(e) => println!("Google Drive: {e}"),
        }
    }
    let reader = reader::Reader::detect(&cfg.reader, &cfg.data_dir);
    println!("Handwriting reader: {}", reader.describe());
    println!(
        "Indexing. Handwritten pages can take a while the first time. Your notes are ready to use \
         before that, and if you stop with Ctrl+C, eru continues later."
    );
    let db = Db::open(&cfg.db_path())?;
    ingest::index_all(&cfg, &db, &reader, crate::watch::settings_time(), &|p| {
        println!("{}", p.message())
    })?;
    let (hw, unread) = db.handwriting_counts()?;
    println!(
        "\nDone: {} pages indexed ({hw} handwritten, {unread} not readable yet).",
        db.page_count()?
    );
    println!("Restart your AI app and ask it something like \"What have I studied this week?\"");
    Ok(())
}

fn setup_drive(p: &Prompt, cfg: &mut Config) -> Result<()> {
    let mut d = cfg.drive.clone().unwrap_or_default();
    if d.client_id.is_empty()
        && let Some((id, secret)) = builtin_google_client()
    {
        d.client_id = id;
        d.client_secret = secret;
    }
    if d.client_id.is_empty() {
        println!(
            "eru can download your notes straight from Google Drive, without the Google Drive app."
        );
        println!(
            "This needs a Google sign-in key first: see \"Google Drive sign-in\" in the README."
        );
        let id = p.line("Paste your Google client ID (or press Enter to skip):");
        if id.is_empty() {
            return Ok(());
        }
        d.client_id = id;
        d.client_secret = p.line("Paste your Google client secret:");
    } else if !d.folders.is_empty() && drive::is_signed_in(&cfg.data_dir) {
        let names: Vec<_> = d.folders.iter().map(|f| f.name.as_str()).collect();
        println!("Google Drive is connected ({}).", names.join(", "));
        cfg.drive = Some(d);
        return Ok(());
    } else if !p.confirm(
        "Connect Google Drive directly (no Google Drive app needed)?",
        false,
    ) {
        return Ok(());
    }

    drive::login(&d, &cfg.data_dir)?;
    println!("Signed in. Looking for note backup folders...");
    let mut candidates = vec![];
    for hint in ["goodnotes", "notability", "notes"] {
        for f in drive::find_folders(&d, &cfg.data_dir, hint)? {
            if !candidates.contains(&f) {
                candidates.push(f);
            }
        }
    }
    if candidates.is_empty() {
        println!("No folder named like Goodnotes or Notability on your Drive yet.");
        println!(
            "Turn on automatic backup (PDF) in your note app and keep it open until the first one is done. Then run `eru setup` again."
        );
    } else {
        for (i, f) in candidates.iter().enumerate() {
            println!("  {}. {}", i + 1, f.name);
        }
        let picked = p.pick(
            "Press Enter to use the first, or type the numbers to use (e.g. 1 3), or 0 for none:",
            candidates.len(),
        );
        for (i, f) in candidates.into_iter().enumerate() {
            if (picked.is_empty() && i == 0) || picked.contains(&(i + 1)) {
                println!("  Using {}", f.name);
                if !d.folders.contains(&f) {
                    d.folders.push(f);
                }
            }
        }
    }
    let mirror = drive::mirror_root(&cfg.data_dir);
    std::fs::create_dir_all(&mirror)?;
    if !cfg.folders.contains(&mirror) {
        cfg.folders.push(mirror);
    }
    cfg.drive = Some(DriveConfig { ..d });
    Ok(())
}

pub fn which(cmd: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        dir.join(cmd).is_file()
            || dir.join(format!("{cmd}.exe")).is_file()
            || dir.join(format!("{cmd}.cmd")).is_file()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_wrong_with_a_path() {
        let dir = tempfile::tempdir().unwrap();
        let bio = dir.path().join("School/Bio");
        std::fs::create_dir_all(&bio).unwrap();
        std::fs::write(bio.join("Cells.pdf"), "x").unwrap();
        let wrong = |path: PathBuf| what_is_wrong(&path.to_string_lossy(), &path);
        assert!(wrong(bio.join("Cells.pdf")).ends_with(&format!("it is in: {}", bio.display())));
        let typo = wrong(dir.path().join("Schol/Bio"));
        let here = format!("no \"Schol\" in {}", dir.path().display());
        assert!(typo.ends_with(&here), "{typo}");
        let link = "https://drive.google.com/drive/folders/abc";
        assert!(what_is_wrong(link, &dir.path().join(link)).contains("web address"));
        assert!(what_is_wrong(" ", dir.path()).contains("first"));
    }

    #[test]
    fn a_pasted_address_of_a_folder_is_the_folder() {
        let home = Path::new("/home/me");
        let (typed, meant) = if cfg!(windows) {
            ("file:///C:/My%20Notes/C++", "C:/My Notes/C++")
        } else {
            ("file:///tmp/My%20Notes/C++", "/tmp/My Notes/C++")
        };
        assert_eq!(folder_path(typed, home), PathBuf::from(meant));
        // Not a code, and not a crash either.
        assert!(folder_path("file:///tmp/100%é", home).ends_with("100%é"));
    }

    #[test]
    fn a_pasted_folder_is_the_folder() {
        let home = Path::new("/home/me");
        assert_eq!(
            folder_path("\"/tmp/notes\"", home),
            PathBuf::from("/tmp/notes")
        );
        assert_eq!(
            folder_path("'/tmp/notes'", home),
            PathBuf::from("/tmp/notes")
        );
        assert_eq!(folder_path("~/Notes", home), home.join("Notes"));
        assert_eq!(folder_path("~", home), home);
        if cfg!(windows) {
            assert_eq!(
                folder_path(r"C:\Users\me\Notes", home),
                PathBuf::from(r"C:\Users\me\Notes")
            );
        } else {
            assert_eq!(
                folder_path(r"/tmp/My\ Notes", home),
                PathBuf::from("/tmp/My Notes")
            );
        }
    }

    #[test]
    fn a_stick_is_not_the_whole_computer() {
        let (computer, home, stick) = if cfg!(windows) {
            (r"C:\", r"C:\Users\me", r"E:\")
        } else {
            ("/", "/home/me", "/media/me/stick")
        };
        let is_whole = |path| is_whole_computer(Path::new(path), Path::new(home));
        assert!(is_whole(computer));
        assert!(!is_whole(stick) && !is_whole(home));
    }

    #[test]
    fn a_dragged_folder_keeps_the_signs_in_its_name() {
        if cfg!(windows) {
            return;
        }
        let home = Path::new("/home/me");
        let row = |typed, meant| {
            assert_eq!(folder_path(typed, home), PathBuf::from(meant), "{typed}");
        };
        row(r"/tmp/iCloud\~md\~obsidian", "/tmp/iCloud~md~obsidian");
        row(r"/tmp/Bio\ \(2026\)", "/tmp/Bio (2026)");
        row(r"/tmp/Tom\'s\ notes", "/tmp/Tom's notes");
        row(r"/tmp/a\\b", r"/tmp/a\b");
        row(r"'/tmp/a\b'", r"/tmp/a\b");
    }

    #[test]
    fn a_choice_is_never_misread_as_everything() {
        assert_eq!(numbers("", 3), Some(vec![]));
        for answer in ["1 3", "1,3", " 1, 3 "] {
            assert_eq!(numbers(answer, 3), Some(vec![1, 3]), "{answer}");
        }
        assert_eq!(numbers("0", 3), Some(vec![0]));
        for answer in ["none", "4", "1 x", "1-3"] {
            assert_eq!(numbers(answer, 3), None, "{answer}");
        }
    }
}
