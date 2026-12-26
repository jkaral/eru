//! `eru connect`: register eru with an AI app, by adding it to the app's own settings file.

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
];

/// Set when eru starts a copy of itself only to see whether it answers.
pub const CHECK_ENV: &str = "ERU_CHECK";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Format {
    /// JSON with the servers under this key.
    Json(&'static str),
    /// Codex's config.toml, shared by the ChatGPT desktop app.
    Toml,
}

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
                let dir = std::env::var_os("CODEX_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.home.join(".codex"));
                (vec![dir.join("config.toml")], Format::Toml)
            }
            "cursor" => (vec![self.home.join(".cursor").join("mcp.json")], json),
            "claude-code" => (vec![self.home.join(".claude.json")], json),
            "vscode" => (
                vec![self.config.join("Code").join("User").join("mcp.json")],
                Format::Json("servers"),
            ),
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
            _ => false,
        }
    }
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
    Ok(full_path(&std::env::current_exe()?)?)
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
    if app != "claude-code" || !claude_code_add(&exe) {
        for file in &files {
            edit(file, format, Some(&exe))
                .with_context(|| format!("Couldn't change {}", file.display()))?;
        }
    }
    Ok(format!("Connected {}. {}", info.name, info.next))
}

pub fn disconnect(app: &str) -> Result<()> {
    let (files, format) = Dirs::new()?.files(app)?;
    if app == "claude-code" {
        claude_code_remove();
    }
    for file in files.iter().filter(|f| command_in(f, format).is_some()) {
        edit(file, format, None).with_context(|| format!("Couldn't change {}", file.display()))?;
    }
    Ok(())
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
    let Ok((files, format)) = Dirs::new().and_then(|d| d.files(app)) else {
        return Status::Off;
    };
    let commands: Vec<_> = files.iter().map(|f| command_in(f, format)).collect();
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
fn command_in(file: &Path, format: Format) -> Option<(String, Vec<String>)> {
    let text = std::fs::read_to_string(file).ok()?;
    let text = text.trim_start_matches('\u{feff}');
    let (servers, key) = match format {
        Format::Json(key) => (serde_json::from_str::<Value>(text).ok()?, key),
        Format::Toml => (toml::from_str::<Value>(text).ok()?, "mcp_servers"),
    };
    let entry = &servers[key]["eru"];
    if entry["enabled"] == json!(false) {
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

fn edit_json(text: &str, key: &str, exe: Option<&str>) -> Result<String> {
    let mut root: Value = if text.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(text).context(
            "its settings file isn't plain JSON, so eru left it alone. Add eru by hand instead",
        )?
    };
    let servers = root
        .as_object_mut()
        .context("the settings are not a JSON object")?
        .entry(key)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .with_context(|| format!("{key} is not a JSON object"))?;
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
    Ok(serde_json::to_string_pretty(&root)? + "\n")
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
    let (files, format) = Dirs::new()?.files(app)?;
    let (command, args) = files
        .iter()
        .find_map(|f| command_in(f, format))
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
        std::fs::write(&path, "{ // my servers\n}")?;
        assert!(edit(&path, Format::Json("servers"), Some("/bin/eru")).is_err());
        assert_eq!(std::fs::read_to_string(&path)?, "{ // my servers\n}");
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
}
