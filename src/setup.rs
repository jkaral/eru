//! `eru setup`: one guided command from download to working.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use anyhow::Result;

use crate::config::Config;
use crate::db::Db;
use crate::drive::{self, DriveConfig};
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
}

pub fn run(yes: bool) -> Result<()> {
    let p = Prompt { yes };
    let home = directories::BaseDirs::new()
        .map(|b| b.home_dir().to_path_buf())
        .unwrap_or_default();
    let mut cfg = Config::load().or_else(|_| Config::new(vec![]))?;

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
        let answer =
            p.line("\nPress Enter to use all of them, or type the numbers to use (e.g. 1 3):");
        let picked: Vec<usize> = answer
            .split_whitespace()
            .filter_map(|n| n.parse::<usize>().ok())
            .collect();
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
        let path = PathBuf::from(extra.trim_matches('"'));
        match path.canonicalize() {
            Ok(path) if path.is_dir() => cfg.folders.push(path),
            _ => println!("  That isn't a folder on this computer."),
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

    println!("\n== 3. Your AI apps ==\n");
    let base = directories::BaseDirs::new();
    let apps = [
        (
            "claude-desktop",
            "Claude Desktop",
            base.as_ref()
                .is_some_and(|b| b.config_dir().join("Claude").is_dir()),
        ),
        ("cursor", "Cursor", home.join(".cursor").is_dir()),
        ("claude-code", "Claude Code", which("claude")),
    ];
    let mut any = false;
    for (id, name, installed) in apps {
        if installed {
            any = true;
            if p.confirm(&format!("Connect eru to {name}?"), true)
                && let Err(e) = connect::run(id)
            {
                println!("  Couldn't connect {name}: {e}");
            }
        }
    }
    if !any {
        println!(
            "No AI apps found. Later, run `eru connect claude-desktop` (or cursor / claude-code)."
        );
    }

    println!("\n== 4. First index ==\n");
    if let Some(d) = &cfg.drive {
        match drive::sync(d, &cfg.data_dir) {
            Ok(n) if n > 0 => println!("Downloaded {n} files from Google Drive."),
            Ok(_) => {}
            Err(e) => println!("Google Drive: {e}"),
        }
    }
    let reader = reader::Reader::detect(&cfg.reader, &cfg.data_dir);
    println!("Handwriting reader: {}", reader.describe());
    println!("Indexing (handwritten pages take a few seconds each the first time)...");
    let db = Db::open(&cfg.db_path())?;
    ingest::index_all(&cfg, &db, &reader)?;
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
        println!("Turn on Auto-Backup (PDF) in your note app, then run `eru setup` again.");
    } else {
        for (i, f) in candidates.iter().enumerate() {
            println!("  {}. {}", i + 1, f.name);
        }
        let answer = p.line("Press Enter to use the first, or type the numbers to use:");
        let picked: Vec<usize> = answer
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        for (i, f) in candidates.into_iter().enumerate() {
            if (picked.is_empty() && i == 0) || picked.contains(&(i + 1)) {
                println!("  Using {}", f.name);
                d.folders.push(f);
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
