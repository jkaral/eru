//! eru: turns your notes into context your AI assistant can look up.

mod added;
#[cfg_attr(not(feature = "builtin-reader"), allow(dead_code))]
mod balance;
mod canvas;
mod config;
mod connect;
mod corrections;
mod db;
mod detect;
mod drive;
mod embed;
mod exams;
mod finding;
mod history;
mod http;
mod idle;
mod ingest;
mod lessons;
#[cfg(feature = "builtin-reader")]
mod llama;
mod office;
mod pdfscan;
mod pdftext;
mod practise;
#[cfg_attr(not(feature = "builtin-reader"), allow(dead_code))]
mod prep;
mod reader;
mod render;
mod review;
mod second;
mod server;
mod setup;
mod spelling;
mod store;
#[cfg_attr(not(feature = "builtin-reader"), allow(dead_code))]
mod sums;
mod typed;
mod ui;
mod update;
#[cfg(feature = "builtin-reader")]
mod vlm;
mod watch;

use std::io::IsTerminal;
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
        /// Used by the desktop app: don't open the browser, and stop when the app does.
        #[arg(long, hide = true)]
        app: bool,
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
    /// Run the MCP server. AI apps start this themselves (stdio).
    Serve,
    /// Show settings and how many pages are indexed.
    Status,
    /// Register eru with an AI app.
    Connect {
        /// claude-desktop | chatgpt | cursor | claude-code | vscode | gemini-cli | grok | muse-code | openclaw
        app: String,
    },
    /// Remove eru from an AI app.
    Disconnect {
        /// claude-desktop | chatgpt | cursor | claude-code | vscode | gemini-cli | grok | muse-code | openclaw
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
    /// Download the handwriting model (about 1 GB, once).
    Download,
    /// Read one page with the built-in reader and show the text and how long it took.
    Test {
        /// A PDF with handwriting, or a PNG image of a page.
        file: PathBuf,
        /// Which page of the PDF to read.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Another model to compare with (downloads 1.4 to 1.9 GB the first time).
        #[arg(long, value_parser = ["lighton", "qwen3-vl", "glm-ocr"], default_value = "lighton")]
        model: String,
    },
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
    // Someone who types a command gets its answer, so there only what goes wrong is said.
    let command = Cli::parse().command.unwrap_or(Command::Ui {
        port: None,
        no_open: false,
        app: false,
    });
    let stays = matches!(
        command,
        Command::Ui { .. } | Command::Watch | Command::Serve
    );
    let usual = if stays {
        "eru=info,off"
    } else {
        "eru=warn,off"
    };
    let filter = tracing_subscriber::EnvFilter::try_from_env("ERU_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(usual));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        // An AI app keeps these lines in a file, where colours are only strange signs.
        .with_ansi(std::io::stderr().is_terminal())
        .init();

    match command {
        Command::Ui { port, no_open, app } => {
            if app {
                update::listen();
            }
            ui::run(port, !no_open && !app, app)?
        }
        Command::Init { folders } => {
            let mut resolved = vec![];
            for f in folders {
                if !f.is_dir() {
                    bail!("{} is not a folder", f.display());
                }
                resolved.push(config::full_path(&f)?);
            }
            let mut cfg = Config::load_or_new()?;
            cfg.folders = resolved;
            let path = cfg.save()?;
            println!("Saved settings to {}", path.display());
            println!("Next: `eru connect claude-desktop` (or cursor / claude-code).");
            println!(
                "eru indexes your notes whenever an AI app has it running. To index now: `eru index`."
            );
        }
        Command::Index => {
            // Whoever types this wants it now.
            ingest::read_now();
            let settings = watch::settings_time();
            let cfg = Config::load()?;
            let db = db::Db::open(&cfg.db_path())?;
            let reader = reader::Reader::detect(&cfg.reader, &cfg.data_dir);
            eprintln!("Handwriting reader: {}", reader.describe());
            let changed = ingest::index_all(&cfg, &db, &reader, settings, &|p| {
                if p.total > 0 {
                    eprintln!("{}", p.message())
                }
            })?;
            println!(
                "{} changed, {} in total.",
                counted(changed, "page"),
                counted(db.page_count()? as usize, "page")
            );
        }
        Command::Watch => {
            Config::load()?;
            watch::keep_up_to_date();
        }
        Command::Serve => {
            let cfg = Config::load_or_new()?;
            tokio::runtime::Runtime::new()?.block_on(server::serve_stdio(cfg))?;
        }
        Command::Connect { app } => println!("{}", connect::run(&app)?),
        Command::Disconnect { app } => {
            println!("{}", connect::stop(&app)?);
        }
        Command::Setup { yes } => setup::run(yes)?,
        Command::Reader {
            action: ReaderAction::Download,
        } => {
            let cfg = Config::load_or_new()?;
            download_reader(&cfg)?;
            println!("\nDone. Run `eru index` to read your handwritten pages.");
        }
        Command::Reader {
            action: ReaderAction::Test { file, page, model },
        } => {
            let cfg = Config::load_or_new()?;
            test_reader(&cfg, &file, page, &model)?;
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
                    let synced = drive::sync(&d, &cfg.data_dir, &|| true)?;
                    println!("{} changed.", counted(synced.changed, "file"));
                    if !drive::is_signed_in(&cfg.data_dir) {
                        println!(
                            "eru isn't signed in to Google Drive. Run `eru drive login` first."
                        );
                    } else if d.folders.is_empty() {
                        println!("No Google Drive folder is chosen. Choose one in eru's Settings.");
                    }
                    for f in d.folders.iter().filter(|f| synced.gone.contains(&f.id)) {
                        println!("eru can't find \"{}\" in Google Drive any more.", f.name);
                    }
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

/// "1 page" or "12 pages".
fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

#[cfg(feature = "builtin-reader")]
fn download_reader(cfg: &Config) -> Result<()> {
    vlm::download(&cfg.data_dir, &show_download)
}

#[cfg(feature = "builtin-reader")]
fn show_download(done: u64, total: u64) {
    let pct = (done * 100).checked_div(total).unwrap_or(0);
    eprint!(
        "\rDownloading handwriting reader: {pct}% ({} of {} MB)   ",
        done >> 20,
        total >> 20
    );
}

#[cfg(not(feature = "builtin-reader"))]
fn download_reader(_: &Config) -> Result<()> {
    bail!("this copy of eru was built without the handwriting reader")
}

#[cfg(feature = "builtin-reader")]
fn test_reader(cfg: &Config, file: &std::path::Path, page: usize, model: &str) -> Result<()> {
    let bytes = std::fs::read(file)?;
    let png = if bytes.starts_with(b"\x89PNG") {
        bytes
    } else {
        let Some(index) = page.checked_sub(1) else {
            bail!("pages are numbered from 1");
        };
        let dir = std::env::temp_dir().join(format!("eru-reader-test-{}", std::process::id()));
        let pages = render::render_pages(bytes, &dir, Some(&[index]));
        let _ = std::fs::remove_dir_all(&dir);
        match pages?.into_iter().nth(index).flatten() {
            Some(p) => p.png,
            None => bail!("{} has no page {page}", file.display()),
        }
    };
    let model = match model {
        "qwen3-vl" => &vlm::QWEN,
        "glm-ocr" => &vlm::GLM_OCR,
        _ => &vlm::LIGHTON,
    };
    if !model.is_installed(&cfg.data_dir) {
        model.download(&cfg.data_dir, &show_download)?;
        eprintln!();
    }
    // Two readers at once can bring the whole computer to a halt.
    let lock = ingest::index_lock(cfg)?;
    if lock.try_lock().is_err() {
        bail!(
            "eru is reading your notes in the background right now. Close eru and your AI apps, \
             then try again."
        );
    }
    eprintln!("Reading with {}...", model.name);
    let (text, s) = vlm::read(model, &cfg.data_dir, &png)?;
    if s.input_tokens == 0 {
        println!("This page is blank, so there was nothing to read.");
        return Ok(());
    }
    println!("{text}\n");
    println!(
        "Loading the model:   {:.1} s (once per run)",
        s.load.as_secs_f32()
    );
    println!(
        "Looking at the page: {:.1} s ({} tokens)",
        s.looking.as_secs_f32(),
        s.input_tokens
    );
    println!(
        "Writing the text:    {:.1} s ({} tokens, {:.1} per second)",
        s.writing.as_secs_f32(),
        s.output_tokens,
        s.output_tokens as f32 / s.writing.as_secs_f32().max(0.001)
    );
    println!("Threads:             {}", s.threads);
    Ok(())
}

#[cfg(not(feature = "builtin-reader"))]
fn test_reader(_: &Config, _: &std::path::Path, _: usize, _: &str) -> Result<()> {
    bail!("this copy of eru was built without the handwriting reader")
}
// Only to try out which checks start. Not for merging.
