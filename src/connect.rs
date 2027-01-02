//! `eru connect`: register eru with an AI app, by adding it to the app's own settings file.

mod comments;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

use crate::config::full_path;
use crate::store::is_program;

pub struct App {
    pub id: &'static str,
    pub name: &'static str,
    /// What to do after connecting.
    next: &'static str,
    /// How the user makes the app create its settings file, when eru can't.
    first: &'static str,
}

pub const APPS: &[App] = &[
    App {
        id: "claude-desktop",
        name: "Claude Desktop",
        next: "Quit Claude Desktop completely (on Windows, also from the tray by the clock) and reopen it.",
        first: "In Claude Desktop, open Settings > Developer and click Edit Config. Then connect again.",
    },
    App {
        id: "chatgpt",
        name: "ChatGPT desktop app and Codex",
        next: "Quit ChatGPT completely and reopen it, then check Settings > MCP servers.",
        first: "Open it once, then connect again.",
    },
    App {
        id: "cursor",
        name: "Cursor",
        next: "Restart Cursor, then check that eru is turned on in its MCP settings.",
        first: "Open it once, then connect again.",
    },
    App {
        id: "claude-code",
        name: "Claude Code",
        next: "Start a new Claude Code session to use it.",
        first: "Open it once, then connect again.",
    },
    App {
        id: "vscode",
        name: "VS Code (Copilot)",
        next: "Reload VS Code, then allow eru when Copilot asks.",
        first: "In VS Code, press Ctrl+Shift+P and run \"MCP: Open User Configuration\". Then connect again.",
    },
    App {
        id: "gemini-cli",
        name: "Gemini CLI",
        next: "Start a new Gemini CLI session. If it asks whether you trust the folder, say yes: it only uses eru in folders you trust.",
        first: "Open it once, then connect again.",
    },
    App {
        id: "grok",
        name: "Grok Build",
        next: "Start a new Grok Build session to use it.",
        first: "Open it once, then connect again.",
    },
    App {
        id: "muse-code",
        name: "Muse Code",
        next: "Start a new Muse Code session. If it asks whether you trust the folder, say yes: it only uses eru in folders you trust.",
        first: "Open it once, then connect again.",
    },
    App {
        id: "openclaw",
        name: "OpenClaw",
        next: "Start a new OpenClaw chat to use it. Everyone you let message your OpenClaw can then ask about your notes.",
        first: "Set it up first, then connect again.",
    },
];

/// Set when eru starts a copy of itself only to see whether it answers.
pub const CHECK_ENV: &str = "ERU_CHECK";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Format {
    /// JSON with the servers under this key. A dot means a key inside a key.
    Json(&'static str),
    /// Codex's config.toml, shared by the ChatGPT desktop app.
    Toml,
    /// Grok Build's config.toml: Codex's layout, plus a list of servers that are turned off.
    Grok,
    /// Meta's Muse Code: JSON that also has a version, and an older name for the servers.
    Muse,
}

/// VS Code's own file, which it calls the older way.
const VSCODE: Format = Format::Json("servers");

/// What Muse Code called its servers before. It starts no server at all when a file has both names.
const MUSE_OLD: &str = "mcp_servers";

/// Grok Build also uses the servers of Claude Code and Cursor, unless they are in this list.
const GROK_OFF: &str = "disabled_mcp_servers";

struct Dirs {
    home: PathBuf,
    config: PathBuf,
    local: PathBuf,
}

impl Dirs {
    fn new() -> Result<Self> {
        let base = directories::BaseDirs::new().context("no home folder")?;
        Ok(Dirs {
            home: base.home_dir().into(),
            // macOS: ~/Library/Application Support, Windows: %APPDATA%, Linux: ~/.config
            config: base.config_dir().into(),
            local: base.data_local_dir().into(),
        })
    }

    /// Folders of Microsoft Store apps whose name starts like this.
    fn store_apps(&self, prefix: &str) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(self.local.join("Packages")) else {
            return vec![];
        };
        entries
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
            .map(|e| e.path())
            .collect()
    }

    /// The settings files of an app. There can be more than one: Claude Desktop from the
    /// Microsoft Store reads a private copy, not the file its own "Edit Config" button opens.
    fn files(&self, app: &str) -> Result<(Vec<PathBuf>, Format)> {
        let json = Format::Json("mcpServers");
        let (mut files, format) = match app {
            "claude-desktop" => {
                let file = |dir: PathBuf| dir.join("Claude").join("claude_desktop_config.json");
                let mut files = vec![file(self.config.clone())];
                for package in self.store_apps("Claude_") {
                    files.push(file(package.join("LocalCache").join("Roaming")));
                }
                (files, json)
            }
            "chatgpt" => {
                let dir = env_dir("CODEX_HOME").unwrap_or_else(|| self.home.join(".codex"));
                (vec![dir.join("config.toml")], Format::Toml)
            }
            "cursor" => (vec![self.home.join(".cursor").join("mcp.json")], json),
            "claude-code" => (vec![self.home.join(".claude.json")], json),
            "vscode" => match self.moved_in_vscode() {
                Some(file) => (vec![file], json),
                None => (vec![self.vscode()], VSCODE),
            },
            "gemini-cli" => {
                let home = env_dir("GEMINI_CLI_HOME").unwrap_or_else(|| self.home.clone());
                (vec![home.join(".gemini").join("settings.json")], json)
            }
            "grok" => {
                let dir = env_dir("GROK_HOME").unwrap_or_else(|| self.home.join(".grok"));
                (vec![dir.join("config.toml")], Format::Grok)
            }
            // The same place on every system, also Windows.
            "muse-code" => {
                let dir = env_dir("XDG_CONFIG_HOME").unwrap_or_else(|| self.home.join(".config"));
                (vec![dir.join("muse").join("settings.json")], Format::Muse)
            }
            "openclaw" => {
                let file = env_dir("OPENCLAW_CONFIG_PATH").unwrap_or_else(|| {
                    env_dir("OPENCLAW_STATE_DIR")
                        .unwrap_or_else(|| self.home.join(".openclaw"))
                        .join("openclaw.json")
                });
                (vec![file], Format::Json("mcp.servers"))
            }
            other => bail!(
                "unknown app `{other}`: use {}",
                APPS.iter().map(|a| a.id).collect::<Vec<_>>().join(", ")
            ),
        };
        if crate::store::command().is_some() && files.iter().any(|f| f.exists()) {
            files.retain(|f| f.exists());
        }
        Ok((files, format))
    }

    fn vscode(&self) -> PathBuf {
        self.config.join("Code").join("User").join("mcp.json")
    }

    /// VS Code can move its servers to the file of Copilot, and takes them out of its own. None
    /// when eru isn't in there. Older versions of VS Code don't read that file.
    fn moved_in_vscode(&self) -> Option<PathBuf> {
        let dir = env_dir("COPILOT_HOME").unwrap_or_else(|| self.home.join(".copilot"));
        let file = dir.join("mcp-config.json");
        let text = std::fs::read_to_string(&file).ok()?;
        let settings = parse_with_comments(text.trim_start_matches('\u{feff}')).ok()?;
        settings["mcpServers"]["eru"].is_object().then_some(file)
    }

    /// VS Code would show eru twice if it stayed in the old file as well.
    fn take_out_of_old_vscode(&self) -> Result<()> {
        let old = self.vscode();
        if self.moved_in_vscode().is_some() && command_in(&old, VSCODE).is_some() {
            edit(&old, VSCODE, None)
                .with_context(|| format!("Couldn't change {}", old.display()))?;
        }
        Ok(())
    }

    /// Would Windows put this file in a private copy that only eru sees? It does that with files
    /// the Microsoft Store version of eru creates in AppData, but not with ones it changes.
    fn hidden_if_created(&self, file: &Path) -> bool {
        crate::store::command().is_some()
            && !file.exists()
            && (file.starts_with(&self.config) || file.starts_with(&self.local))
    }

    /// Is this app on this computer, as far as eru can tell?
    fn installed(&self, app: &str) -> bool {
        match app {
            "claude-desktop" => {
                self.config.join("Claude").is_dir() || !self.store_apps("Claude_").is_empty()
            }
            "chatgpt" => {
                self.home.join(".codex").is_dir()
                    || !self.store_apps("OpenAI.").is_empty()
                    || ["/Applications", "Applications"]
                        .iter()
                        .any(|d| self.home.join(d).join("ChatGPT.app").is_dir())
            }
            "cursor" => self.home.join(".cursor").is_dir(),
            "claude-code" => {
                self.home.join(".claude.json").is_file() || crate::setup::which("claude")
            }
            "vscode" => self.config.join("Code").join("User").is_dir(),
            // Other Google apps use ~/.gemini too, so the folder alone says nothing.
            "gemini-cli" => {
                let dir = self.home.join(".gemini");
                dir.join("settings.json").is_file()
                    || dir.join("projects.json").is_file()
                    || crate::setup::which("gemini")
            }
            "grok" => self.home.join(".grok").is_dir() || crate::setup::which("grok"),
            "muse-code" => {
                self.home.join(".config").join("muse").is_dir() || crate::setup::which("muse")
            }
            "openclaw" => self.home.join(".openclaw").is_dir() || crate::setup::which("openclaw"),
            _ => false,
        }
    }

    /// How each settings file of an app starts eru. None where it doesn't.
    fn commands(&self, app: &str) -> Result<Vec<Option<Start>>> {
        let (files, format) = self.files(app)?;
        let mut found: Vec<_> = files.iter().map(|f| command_in(f, format)).collect();
        if format == Format::Grok && found[0].is_none() {
            found[0] = self.borrowed_by_grok(&files[0]);
        }
        Ok(found)
    }

    /// The eru that Grok Build takes from Claude Code or Cursor when it has none of its own.
    fn borrowed_by_grok(&self, config: &Path) -> Option<Start> {
        let text = std::fs::read_to_string(config).unwrap_or_default();
        let config: Value = toml::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        if grok_turned_off(&config) || !config["mcp_servers"]["eru"].is_null() {
            return None;
        }
        [("claude", "claude-code"), ("cursor", "cursor")]
            .iter()
            .filter(|(vendor, _)| config["compat"][vendor]["mcps"] != json!(false))
            .find_map(|(_, app)| {
                let (files, format) = self.files(app).ok()?;
                command_in(&files[0], format)
            })
    }
}

/// A command and its arguments.
type Start = (String, Vec<String>);

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn grok_turned_off(config: &Value) -> bool {
    let off = config[GROK_OFF].as_array();
    off.is_some_and(|names| names.contains(&json!("eru")))
}

/// Where this copy of eru is.
pub fn this_eru() -> Result<PathBuf> {
    // A Linux AppImage runs from a temporary folder; this is the file the user has.
    if let Some(image) = std::env::var_os("APPIMAGE") {
        return Ok(image.into());
    }
    if let Some(command) = crate::store::command() {
        return Ok(command);
    }
    let mut exe = std::env::current_exe()?;
    // Linux says this when an update replaced the file while eru runs. The new one is there.
    if let Some(updated) = exe.to_str().and_then(|p| p.strip_suffix(" (deleted)")) {
        exe = updated.into();
    }
    Ok(full_path(&exe)?)
}

/// Connect an app. Returns what the user should do next.
pub fn run(app: &str) -> Result<String> {
    let info = find(app)?;
    let exe = this_eru()?.to_string_lossy().to_string();
    let dirs = Dirs::new()?;
    let (files, format) = dirs.files(app)?;
    if files.iter().any(|f| dirs.hidden_if_created(f)) {
        bail!("{} has no settings file yet. {}", info.name, info.first);
    }
    if app == "vscode" {
        dirs.take_out_of_old_vscode()?;
    }
    if app != "claude-code" || !claude_code_add(&exe) {
        for file in &files {
            edit(file, format, Some(&exe))
                .with_context(|| format!("Couldn't change {}", file.display()))?;
        }
    }
    Ok(format!("Connected {}. {}", info.name, info.next))
}

pub fn disconnect(app: &str) -> Result<()> {
    let dirs = Dirs::new()?;
    let (files, format) = dirs.files(app)?;
    if app == "claude-code" {
        claude_code_remove();
    }
    if app == "vscode" {
        dirs.take_out_of_old_vscode()?;
    }
    let commands = dirs.commands(app)?;
    for (file, _) in files.iter().zip(commands).filter(|(_, c)| c.is_some()) {
        edit(file, format, None).with_context(|| format!("Couldn't change {}", file.display()))?;
    }
    Ok(())
}

/// The same from the terminal. Says what to do next.
pub fn stop(app: &str) -> Result<String> {
    let name = find(app)?.name;
    disconnect(app)?;
    Ok(format!("Removed eru from {name}. Restart it to finish."))
}

fn find(app: &str) -> Result<&'static App> {
    APPS.iter().find(|a| a.id == app).ok_or_else(|| {
        let ids: Vec<_> = APPS.iter().map(|a| a.id).collect();
        anyhow!("unknown app `{app}`: use {}", ids.join(", "))
    })
}

pub fn is_installed(app: &str) -> bool {
    Dirs::new().is_ok_and(|d| d.installed(app))
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Off,
    Connected,
    /// The app still points at a copy of eru that isn't there anymore.
    Moved,
}

pub fn status(app: &str) -> Status {
    let Ok(commands) = Dirs::new().and_then(|d| d.commands(app)) else {
        return Status::Off;
    };
    if commands.iter().any(|c| c.is_none()) {
        Status::Off
    } else if commands
        .iter()
        .flatten()
        .any(|(command, _)| !current(command))
    {
        Status::Moved
    } else {
        Status::Connected
    }
}

/// Does this command still start the right eru? The Store version has its own notes, so there an
/// AI app that starts another copy would look in the wrong place.
fn current(command: &str) -> bool {
    let path = Path::new(command);
    match crate::store::command() {
        Some(store) => path == store,
        None => !path.is_absolute() || is_program(path),
    }
}

/// The command an app's settings file starts eru with.
fn command_in(file: &Path, format: Format) -> Option<Start> {
    let text = std::fs::read_to_string(file).ok()?;
    let text = text.trim_start_matches('\u{feff}');
    let (settings, key) = match format {
        Format::Json(key) => (parse_with_comments(text).ok()?, key),
        Format::Muse => {
            let settings = serde_json::from_str::<Value>(text).ok()?;
            let old = settings["mcpServers"].is_null();
            (settings, if old { MUSE_OLD } else { "mcpServers" })
        }
        Format::Toml | Format::Grok => (toml::from_str::<Value>(text).ok()?, "mcp_servers"),
    };
    let servers = key.split('.').fold(&settings, |v, name| &v[name]);
    let entry = &servers["eru"];
    if entry["enabled"] == json!(false) || (format == Format::Grok && grok_turned_off(&settings)) {
        return None;
    }
    let args = entry["args"].as_array().map(|a| {
        a.iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect()
    });
    Some((entry["command"].as_str()?.into(), args.unwrap_or_default()))
}

/// How apps note that a server is turned off. Connecting turns it on again.
const OFF: [&str; 2] = ["enabled", "disabled"];

/// Add eru to a settings file, or take it out (`exe` = None). Everything else in the file stays,
/// also what the user set for eru itself, such as tools they turned off. A copy of how it
/// was is kept next to it.
fn edit(path: &Path, format: Format, exe: Option<&str>) -> Result<()> {
    let old = if path.exists() {
        std::fs::read_to_string(path)?
    } else {
        String::new()
    };
    let text = old.trim_start_matches('\u{feff}');
    let new = match format {
        Format::Json(key) => edit_json(text, key, exe)?,
        Format::Toml => edit_toml(text, exe)?,
        Format::Grok => grok_turn_off(&edit_toml(text, exe)?, exe.is_none())?,
        Format::Muse => edit_json(&muse_settings(text)?, "mcpServers", exe)?,
    };
    if new == text {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if !old.is_empty() {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".bak");
        std::fs::write(backup, &old)?;
    }
    std::fs::write(path, new)?;
    Ok(())
}

/// Muse Code's settings with the servers under the new name, as its own `muse mcp add` does it.
fn muse_settings(text: &str) -> Result<String> {
    let mut root = parse_json(text)?;
    let settings = root
        .as_object_mut()
        .context("the settings are not a JSON object")?;
    settings.entry("schema_version").or_insert_with(|| json!(1));
    if !settings.contains_key("mcpServers")
        && let Some(servers) = settings.remove(MUSE_OLD)
    {
        settings.insert("mcpServers".into(), servers);
    }
    Ok(root.to_string())
}

fn parse_with_comments(text: &str) -> Result<Value> {
    parse_json(&comments::blanked(text))
}

fn parse_json(text: &str) -> Result<Value> {
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(text).context(
        "its settings file isn't plain JSON, so eru left it alone. Add eru by hand instead",
    )
}

fn edit_json(text: &str, key: &str, exe: Option<&str>) -> Result<String> {
    let mut root = parse_with_comments(text)?;
    let mut servers = root
        .as_object_mut()
        .context("the settings are not a JSON object")?;
    for name in key.split('.') {
        servers = servers
            .entry(name)
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .with_context(|| format!("{name} is not a JSON object"))?;
    }
    match exe {
        Some(exe) => {
            let entry = servers.entry("eru").or_insert_with(|| json!({}));
            if !entry.is_object() {
                *entry = json!({});
            }
            entry["command"] = json!(exe);
            entry["args"] = json!(["serve"]);
            if key == "servers" {
                entry["type"] = json!("stdio");
            }
            if let Some(entry) = entry.as_object_mut() {
                entry.retain(|name, _| !OFF.contains(&name.as_str()));
            }
        }
        None => {
            servers.remove("eru");
        }
    }
    if text.trim().is_empty() || serde_json::from_str::<Value>(text).is_ok() {
        return Ok(serde_json::to_string_pretty(&root)? + "\n");
    }
    // It has comments, so only the part about eru changes.
    let keys: Vec<&str> = key.split('.').collect();
    let entry = keys.iter().fold(&root, |v, name| &v[*name]).get("eru");
    let same = |new: &String| {
        let new = parse_with_comments(new).unwrap_or_default();
        let servers = keys.iter().fold(&new, |v, name| &v[*name]);
        new == root || (exe.is_none() && servers.is_null())
    };
    comments::change(text, &keys, "eru", entry)
        .filter(same)
        .context("eru can't change its settings file, and left it alone. Add eru by hand instead")
}

fn edit_toml(text: &str, exe: Option<&str>) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse().context("its config.toml has a mistake")?;
    let implicit = || {
        let mut t = toml_edit::Table::new();
        t.set_implicit(true);
        toml_edit::Item::Table(t)
    };
    let servers = doc
        .entry("mcp_servers")
        .or_insert_with(implicit)
        .as_table_like_mut()
        .context("mcp_servers is not a table")?;
    match exe {
        Some(exe) => {
            if servers.get("eru").is_none_or(|e| !e.is_table_like()) {
                servers.insert("eru", toml_edit::table());
            }
            let entry = servers
                .get_mut("eru")
                .and_then(|e| e.as_table_like_mut())
                .context("eru is not a table")?;
            for name in OFF {
                entry.remove(name);
            }
            entry.insert("command", toml_edit::value(exe));
            let args = toml_edit::Array::from_iter(["serve"]);
            entry.insert("args", toml_edit::value(args));
            // Virus scanners can hold up the first start.
            entry
                .entry("startup_timeout_sec")
                .or_insert(toml_edit::value(30));
        }
        None => {
            servers.remove("eru");
        }
    }
    Ok(doc.to_string())
}

/// Put eru in Grok Build's list of servers that are turned off, or take it out. Without this, Grok
/// would go on using the eru of Claude Code or Cursor after the user disconnected it.
fn grok_turn_off(text: &str, off: bool) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    if off {
        let names = doc
            .entry(GROK_OFF)
            .or_insert(toml_edit::value(toml_edit::Array::new()))
            .as_array_mut()
            .with_context(|| format!("{GROK_OFF} is not a list"))?;
        if !names.iter().any(|n| n.as_str() == Some("eru")) {
            names.push("eru");
        }
    } else if let Some(names) = doc.get_mut(GROK_OFF).and_then(|n| n.as_array_mut()) {
        names.retain(|n| n.as_str() != Some("eru"));
        if names.is_empty() {
            doc.remove(GROK_OFF);
        }
    }
    Ok(doc.to_string())
}

/// Claude Code changes its settings file while it runs, so its own command is the safer way in.
/// False when the command isn't there or didn't work.
fn claude_code(args: &[&str]) -> bool {
    let names: &[&str] = if cfg!(windows) {
        &["claude.exe", "claude.cmd"]
    } else {
        &["claude"]
    };
    names.iter().any(|name| {
        Command::new(name)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

fn claude_code_remove() -> bool {
    claude_code(&["mcp", "remove", "--scope", "user", "eru"])
}

fn claude_code_add(exe: &str) -> bool {
    claude_code_remove();
    claude_code(&["mcp", "add", "--scope", "user", "eru", "--", exe, "serve"])
}

/// The settings to paste into any other app that speaks MCP.
pub fn snippet() -> Result<String> {
    let exe = this_eru()?.to_string_lossy().to_string();
    Ok(serde_json::to_string_pretty(
        &json!({ "mcpServers": { "eru": { "command": exe, "args": ["serve"] } } }),
    )?)
}

/// Start eru exactly the way this app does and ask what it offers. Returns the tool names.
pub fn check(app: &str) -> Result<Vec<String>> {
    let commands = Dirs::new()?.commands(app)?;
    let (command, args) = commands
        .into_iter()
        .flatten()
        .next()
        .context("eru isn't connected to this app yet.")?;
    let mut child = Command::new(&command)
        .args(args)
        .env(CHECK_ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("Couldn't start {command}. Connect the app again"))?;
    let mut input = child.stdin.take().context("no input")?;
    let output = child.stdout.take().context("no output")?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(|l| l.ok()) {
            let _ = tx.send(line);
        }
    });
    let result = (|| {
        let mut ask = |message: Value| -> Result<()> {
            writeln!(input, "{message}")?;
            Ok(input.flush()?)
        };
        let answer = |id: i64| -> Result<Value> {
            loop {
                let line = rx
                    .recv_timeout(Duration::from_secs(20))
                    .map_err(|_| anyhow!("eru started but didn't answer."))?;
                let v: Value = serde_json::from_str(&line)
                    .context("eru answered with something that isn't MCP")?;
                if v["id"] == json!(id) {
                    return Ok(v);
                }
            }
        };
        ask(
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": { "name": "eru-check", "version": env!("CARGO_PKG_VERSION") } } }),
        )?;
        answer(1)?;
        ask(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        ask(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }))?;
        let tools = answer(2)?;
        Ok(tools["result"]["tools"]
            .as_array()
            .context("eru has no tools")?
            .iter()
            .filter_map(|t| t["name"].as_str().map(String::from))
            .collect())
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_existing_servers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("c.json");
        let json = Format::Json("mcpServers");
        // Starts with the invisible mark some Windows editors add.
        std::fs::write(
            &path,
            "\u{feff}{\"theme\":\"dark\",\"mcpServers\":{\"other\":{\"command\":\"x\"}}}",
        )?;
        edit(&path, json, Some("/bin/eru"))?;
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["theme"], "dark");
        assert!(dir.path().join("c.json.bak").exists());
        let (command, args) = command_in(&path, json).unwrap();
        assert_eq!((command.as_str(), args[0].as_str()), ("/bin/eru", "serve"));
        edit(&path, json, None)?;
        assert!(command_in(&path, json).is_none());
        assert!(std::fs::read_to_string(&path)?.contains("other"));
        Ok(())
    }

    /// People turn single tools off in their AI app. Connecting again must not turn them back on.
    #[test]
    fn connecting_again_keeps_what_the_user_set() -> Result<()> {
        let json = r#"{"mcpServers":{"eru":{"command":"/old","args":["x"],"env":{"A":"1"},"disabled":true}}}"#;
        let v: Value = serde_json::from_str(&edit_json(json, "mcpServers", Some("/new"))?)?;
        assert_eq!(
            v["mcpServers"]["eru"],
            json!({ "command": "/new", "args": ["serve"], "env": { "A": "1" } })
        );

        let toml = "[mcp_servers.eru]\ncommand = \"/old\"\nargs = [\"x\"]\nenabled = false\nstartup_timeout_sec = 90\n\
                    disabled_tools = [\"read_notes\"] # mine\n\n[mcp_servers.eru.env]\nA = \"1\"\n";
        assert_eq!(
            edit_toml(toml, Some("/new"))?,
            toml.replace("/old", "/new")
                .replace("[\"x\"]", "[\"serve\"]")
                .replace("enabled = false\n", "")
        );
        Ok(())
    }

    #[test]
    fn leaves_a_broken_settings_file_alone() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("mcp.json");
        for broken in ["{ // my servers\n", "{ servers: {} }", "[1]", "{} {}"] {
            std::fs::write(&path, broken)?;
            assert!(edit(&path, Format::Json("servers"), Some("/bin/eru")).is_err());
            assert_eq!(std::fs::read_to_string(&path)?, broken);
        }
        Ok(())
    }

    #[test]
    fn adds_to_json_settings_without_losing_comments() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("mcp.json");
        let old = "{\n  // my servers\n  \"servers\": {\n    \"git\": { \"command\": \"git\" },\n  },\n}\n";
        std::fs::write(&path, old)?;
        let format = Format::Json("servers");
        edit(&path, format, Some("/bin/eru"))?;
        let text = std::fs::read_to_string(&path)?;
        assert!(text.contains("// my servers") && text.contains("\"git\""));
        let start = command_in(&path, format);
        assert_eq!(start, Some(("/bin/eru".into(), vec!["serve".into()])));
        edit(&path, format, None)?;
        assert_eq!(command_in(&path, format), None);
        assert!(std::fs::read_to_string(&path)?.contains("// my servers"));
        Ok(())
    }

    #[test]
    fn adds_to_codex_settings_without_losing_comments() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("new/config.toml");
        let exe = r"C:\Users\me\eru.exe";
        edit(&path, Format::Toml, Some(exe))?;
        assert_eq!(command_in(&path, Format::Toml).unwrap().0, exe);

        let before =
            "# mine\nmodel = \"x\"\n\n[mcp_servers.docs]\nurl = \"https://e.com\" # keep\n";
        std::fs::write(&path, before)?;
        edit(&path, Format::Toml, Some(exe))?;
        let text = std::fs::read_to_string(&path)?;
        assert!(text.starts_with(before), "{text}");
        assert!(text.contains("[mcp_servers.eru]"), "{text}");
        edit(&path, Format::Toml, None)?;
        assert_eq!(std::fs::read_to_string(&path)?.trim(), before.trim());
        Ok(())
    }

    #[test]
    fn finds_claude_from_the_microsoft_store() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dirs = Dirs {
            home: dir.path().into(),
            config: dir.path().join("Roaming"),
            local: dir.path().join("Local"),
        };
        assert!(!dirs.installed("claude-desktop"));
        std::fs::create_dir_all(dirs.local.join("Packages/Claude_pzs8sxrjxfjjc"))?;
        assert!(dirs.installed("claude-desktop"));
        let (files, _) = dirs.files("claude-desktop")?;
        assert_eq!(files.len(), 2);
        assert!(files[1].ends_with(
            "Packages/Claude_pzs8sxrjxfjjc/LocalCache/Roaming/Claude/claude_desktop_config.json"
        ));
        Ok(())
    }

    /// Grok Build also uses what Claude Code and Cursor have. Disconnecting must stop that too.
    #[test]
    fn grok_shows_and_stops_using_the_eru_of_other_apps() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dirs = Dirs {
            home: dir.path().into(),
            config: dir.path().join("Roaming"),
            local: dir.path().join("Local"),
        };
        let start = |app| Some(dirs.commands(app).unwrap()[0].clone()?.0);
        let grok = dir.path().join(".grok").join("config.toml");
        assert_eq!(start("grok"), None);

        let claude = dir.path().join(".claude.json");
        edit(&claude, Format::Json("mcpServers"), Some("/claudes"))?;
        assert_eq!(start("grok").as_deref(), Some("/claudes"));
        edit(&grok, Format::Grok, None)?;
        assert_eq!(start("grok"), None);
        assert_eq!(start("claude-code").as_deref(), Some("/claudes"));

        edit(&grok, Format::Grok, Some("/own"))?;
        assert_eq!(start("grok").as_deref(), Some("/own"));
        assert!(!std::fs::read_to_string(&grok)?.contains(GROK_OFF));

        std::fs::write(&grok, "[compat.claude]\nmcps = false\n")?;
        assert_eq!(start("grok"), None);
        // Turned off by the user in Grok itself, next to another server.
        std::fs::write(&grok, "disabled_mcp_servers = [\"x\", \"eru\"]\n")?;
        assert_eq!(start("grok"), None);
        edit(&grok, Format::Grok, Some("/own"))?;
        let text = std::fs::read_to_string(&grok)?;
        assert!(
            text.starts_with("disabled_mcp_servers = [\"x\"]\n"),
            "{text}"
        );
        Ok(())
    }

    #[test]
    fn follows_eru_to_copilots_own_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dirs = Dirs {
            home: dir.path().into(),
            config: dir.path().join("Roaming"),
            local: dir.path().join("Local"),
        };
        let start = || Some(dirs.commands("vscode").unwrap()[0].clone()?.0);
        let (old, new) = (dirs.vscode(), dir.path().join(".copilot/mcp-config.json"));
        std::fs::create_dir_all(new.parent().unwrap())?;
        let other = r#"{"mcpServers":{"git":{"command":"git"}}}"#;

        // In neither file, also when Copilot's has other servers: the one every version knows.
        std::fs::write(&new, other)?;
        assert_eq!(start(), None);
        assert_eq!(dirs.files("vscode")?.0, std::slice::from_ref(&old));

        // Only in the old one.
        edit(&old, VSCODE, Some("/old"))?;
        dirs.take_out_of_old_vscode()?;
        assert_eq!(start().as_deref(), Some("/old"));

        // In both: the old one goes, and the other servers stay.
        let moved = r#"{"mcpServers":{"git":{"command":"git"},"eru":{"type":"stdio","command":"/new","args":["serve"],"tools":["*"]}}}"#;
        std::fs::write(&new, moved)?;
        assert_eq!(start().as_deref(), Some("/new"));
        dirs.take_out_of_old_vscode()?;
        assert_eq!(command_in(&old, VSCODE), None);

        // Only in the new one: connecting again keeps the rest, disconnecting takes it out.
        let (files, format) = dirs.files("vscode")?;
        assert_eq!(files, std::slice::from_ref(&new));
        edit(&new, format, Some("/newer"))?;
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&new)?)?;
        assert_eq!(
            now,
            serde_json::from_str::<Value>(&moved.replace("/new", "/newer"))?
        );
        edit(&new, format, None)?;
        assert_eq!(start(), None);
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&new)?)?;
        assert_eq!(now, serde_json::from_str::<Value>(other)?);

        // Turned off there, so it isn't connected. Connecting must still use that file.
        std::fs::write(
            &new,
            moved.replace("\"tools\"", "\"enabled\":false,\"tools\""),
        )?;
        assert_eq!(start(), None);
        assert_eq!(dirs.files("vscode")?.0, [new]);
        Ok(())
    }

    /// Muse Code refuses every server when a file has both the old and the new name for them.
    #[test]
    fn adds_to_muse_code_settings_old_and_new() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("muse").join("settings.json");
        let read =
            || -> Result<Value> { Ok(serde_json::from_str(&std::fs::read_to_string(&path)?)?) };
        edit(&path, Format::Muse, Some("/eru"))?;
        let eru = json!({ "command": "/eru", "args": ["serve"] });
        assert_eq!(
            read()?,
            json!({ "schema_version": 1, "mcpServers": { "eru": eru } })
        );

        let docs = json!({ "transport": "stdio", "command": "x" });
        let old = json!({ "schema_version": 1, "mcp_servers": { "docs": docs, "eru": { "command": "/old" } } });
        std::fs::write(&path, old.to_string())?;
        assert_eq!(command_in(&path, Format::Muse).unwrap().0, "/old");
        edit(&path, Format::Muse, Some("/eru"))?;
        assert_eq!(
            read()?,
            json!({ "schema_version": 1, "mcpServers": { "docs": docs, "eru": eru } })
        );
        edit(&path, Format::Muse, None)?;
        assert!(command_in(&path, Format::Muse).is_none());
        assert_eq!(read()?["mcpServers"], json!({ "docs": docs }));
        Ok(())
    }

    #[test]
    fn adds_to_openclaw_settings_inside_mcp() -> Result<()> {
        let json = r#"{"agents":{"a":1},"mcp":{"servers":{"docs":{"command":"x"}},"apps":true}}"#;
        let v: Value = serde_json::from_str(&edit_json(json, "mcp.servers", Some("/eru"))?)?;
        assert_eq!(
            v,
            json!({ "agents": { "a": 1 }, "mcp": { "apps": true, "servers": {
                "docs": { "command": "x" }, "eru": { "command": "/eru", "args": ["serve"] } } } })
        );
        Ok(())
    }
}
// Only to try out which checks start. Not for merging.
