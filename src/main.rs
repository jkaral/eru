//! eru: turns your notes into context your AI assistant can look up.

mod config;
mod connect;
mod db;
mod detect;
mod drive;
mod ingest;
mod pdfscan;
mod reader;
mod render;
mod server;
mod setup;
mod ui;
#[cfg(feature = "builtin-reader")]
mod vlm;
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
    /// With no command, eru opens its window (`eru ui`).
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Open eru's window in your browser: setup, study stats and search.
    Ui {
        /// Port to use (default: any free port).
        #[arg(long)]
        port: Option<u16>,
        /// Don't open the browser automatically.
        #[arg(long)]
        no_open: bool,
    },
    /// Guided setup: find your note folders, connect Google Drive and your AI apps, index.
    Setup {
        /// Accept all defaults without asking.
        #[arg(long)]
        yes: bool,
    },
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
    /// The built-in handwriting reader.
    Reader {
        #[command(subcommand)]
        action: ReaderAction,
    },
    /// Google Drive: sign in, choose folders, or download changes now.
    Drive {
        #[command(subcommand)]
        action: DriveAction,
    },
}

#[derive(Subcommand)]
enum ReaderAction {
    /// Download the handwriting model (about 1.9 GB, once).
    Download,
}

#[derive(Subcommand)]
enum DriveAction {
    /// Sign in to Google Drive (opens your browser).
    Login,
    /// Download new and changed notes from Drive now.
    Sync,
}

fn main() -> Result<()> {
    // Logs go to stderr: stdout belongs to the MCP protocol when serving.
    // Only eru's own messages: the PDF libraries' internal warnings aren't useful to users.
    let filter = tracing_subscriber::EnvFilter::try_from_env("ERU_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("eru=info,off"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .init();

    match Cli::parse().command.unwrap_or(Command::Ui {
        port: None,
        no_open: false,
    }) {
        Command::Ui { port, no_open } => ui::run(port, !no_open)?,
        Command::Init { folders } => {
            let mut resolved = vec![];
            for f in folders {
                if !f.is_dir() {
                    bail!("{} is not a folder", f.display());
                }
                resolved.push(f.canonicalize()?);
            }
            let mut cfg = Config::load().or_else(|_| Config::new(vec![]))?;
            cfg.folders = resolved;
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
            let reader = reader::Reader::detect(&cfg.reader, &cfg.data_dir);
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
        Command::Setup { yes } => setup::run(yes)?,
        Command::Reader {
            action: ReaderAction::Download,
        } => {
            let cfg = Config::load().or_else(|_| Config::new(vec![]))?;
            download_reader(&cfg)?;
            println!("\nDone. Run `eru index` to read your handwritten pages.");
        }
        Command::Drive { action } => {
            let cfg = Config::load()?;
            let d = cfg.drive.clone().unwrap_or_default();
            match action {
                DriveAction::Login => {
                    drive::login(&d, &cfg.data_dir)?;
                    println!("Signed in to Google Drive.");
                }
                DriveAction::Sync => {
                    let n = drive::sync(&d, &cfg.data_dir)?;
                    println!("{n} files changed.");
                }
            }
        }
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
                reader::Reader::detect(&cfg.reader, &cfg.data_dir).describe()
            );
        }
    }
    Ok(())
}

#[cfg(feature = "builtin-reader")]
fn download_reader(cfg: &Config) -> Result<()> {
    vlm::download(&cfg.data_dir, &|done, total| {
        let pct = (done * 100).checked_div(total).unwrap_or(0);
        eprint!(
            "\rDownloading handwriting reader: {pct}% ({} of {} MB)   ",
            done >> 20,
            total >> 20
        );
    })
}

#[cfg(not(feature = "builtin-reader"))]
fn download_reader(_: &Config) -> Result<()> {
    bail!("this copy of eru was built without the handwriting reader")
}
