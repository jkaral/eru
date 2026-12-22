//! eru: turns your notes into context your AI assistant can look up.

mod config;
mod connect;
mod db;
mod ingest;
mod reader;
mod render;
mod server;
mod watch;

use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};

use config::Config;

#[derive(Parser)]
#[command(
    name = "eru",
    version,
    about = "Your notes, available to your AI assistant"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Choose the folders that hold your notes (Goodnotes backup, Obsidian vault, ...).
    Init {
        /// One or more notes folders.
        #[arg(required = true)]
        folders: Vec<PathBuf>,
    },
    /// Index all notes once, then exit.
    Index,
    /// Index, then keep watching the folders for changes.
    Watch,
    /// Run the MCP server for Claude Code, Cursor or Claude Desktop (stdio).
    Serve,
    /// Show settings and how many pages are indexed.
    Status,
    /// Register eru with an AI app: claude-desktop, cursor or claude-code.
    Connect {
        /// claude-desktop | cursor | claude-code
        app: String,
    },
}

fn main() -> Result<()> {
    // Logs go to stderr: stdout belongs to the MCP protocol when serving.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_target(false)
        .init();

    match Cli::parse().command {
        Command::Init { folders } => {
            let mut resolved = vec![];
            for f in folders {
                if !f.is_dir() {
                    bail!("{} is not a folder", f.display());
                }
                resolved.push(f.canonicalize()?);
            }
            let cfg = Config {
                folders: resolved,
                data_dir: Config::default_data_dir()?,
                session_gap_minutes: 30,
                reader: Default::default(),
            };
            let path = cfg.save()?;
            println!("Saved settings to {}", path.display());
            println!("Next: `eru connect claude-desktop` (or cursor / claude-code).");
            println!(
                "eru indexes your notes whenever an AI app has it running. To index now: `eru index`."
            );
        }
        Command::Index => {
            let cfg = Config::load()?;
            let db = db::Db::open(&cfg.db_path())?;
            let reader = reader::Reader::detect(&cfg.reader);
            eprintln!("Handwriting reader: {}", reader.describe());
            let changed = ingest::index_all(&cfg, &db, &reader)?;
            println!(
                "{changed} pages changed, {} pages indexed in total.",
                db.page_count()?
            );
        }
        Command::Watch => watch::run(&Config::load()?)?,
        Command::Serve => {
            let cfg = Config::load()?;
            tokio::runtime::Runtime::new()?.block_on(server::serve_stdio(cfg))?;
        }
        Command::Connect { app } => connect::run(&app)?,
        Command::Status => {
            let cfg = Config::load()?;
            let db = db::Db::open(&cfg.db_path())?;
            println!("Settings:   {}", Config::path()?.display());
            println!("Database:   {}", cfg.db_path().display());
            for f in &cfg.folders {
                println!("Folder:     {}", f.display());
            }
            let (hw, unread) = db.handwriting_counts()?;
            println!(
                "Pages:      {} ({hw} handwritten, {unread} with no text yet)",
                db.page_count()?
            );
            println!(
                "Reader:     {}",
                reader::Reader::detect(&cfg.reader).describe()
            );
        }
    }
    Ok(())
}
