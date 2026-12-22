//! eru: turns your notes into context your AI assistant can look up.

mod config;
mod db;
mod ingest;
mod reader;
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
            };
            let path = cfg.save()?;
            println!("Saved settings to {}", path.display());
            println!("Next: run `eru index` (or `eru watch` to keep it up to date).");
        }
        Command::Index => {
            let cfg = Config::load()?;
            let db = db::Db::open(&cfg.db_path())?;
            let changed = ingest::index_all(&cfg, &db)?;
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
        Command::Status => {
            let cfg = Config::load()?;
            let db = db::Db::open(&cfg.db_path())?;
            println!("Settings:   {}", Config::path()?.display());
            println!("Database:   {}", cfg.db_path().display());
            for f in &cfg.folders {
                println!("Folder:     {}", f.display());
            }
            println!("Pages:      {}", db.page_count()?);
            println!("Handwriting reader: {}", reader::active_backend());
        }
    }
    Ok(())
}
