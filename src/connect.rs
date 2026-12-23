//! `eru connect`: register eru with an AI app.

use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

pub fn run(app: &str) -> Result<()> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let exe_str = exe.to_string_lossy().to_string();
    match app {
        "claude-desktop" => {
            let path = claude_desktop_config()?;
            add_to_json(&path, &exe_str)?;
            println!("Added eru to Claude Desktop ({}).", path.display());
            println!("Quit and reopen Claude Desktop to load it.");
        }
        "cursor" => {
            let path = home()?.join(".cursor").join("mcp.json");
            add_to_json(&path, &exe_str)?;
            println!("Added eru to Cursor ({}).", path.display());
            println!("Restart Cursor, then check Settings > MCP.");
        }
        "claude-code" => {
            let status = Command::new("claude")
                .args([
                    "mcp", "add", "--scope", "user", "eru", "--", &exe_str, "serve",
                ])
                .status();
            match status {
                Ok(s) if s.success() => println!("Added eru to Claude Code for all your projects."),
                _ => {
                    println!("Couldn't run the `claude` command. Run this yourself:");
                    println!("  claude mcp add --scope user eru -- \"{exe_str}\" serve");
                }
            }
        }
        other => bail!("unknown app `{other}`: use claude-desktop, cursor or claude-code"),
    }
    Ok(())
}

/// Is eru already registered with this app?
pub fn is_connected(app: &str) -> bool {
    let path = match app {
        "claude-desktop" => claude_desktop_config().ok(),
        "cursor" => home().ok().map(|h| h.join(".cursor").join("mcp.json")),
        "claude-code" => home().ok().map(|h| h.join(".claude.json")),
        _ => None,
    };
    let Some(text) = path.and_then(|p| std::fs::read_to_string(p).ok()) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    v["mcpServers"]["eru"].is_object()
}

/// Is this app installed on this computer (as far as eru can tell)?
pub fn is_installed(app: &str) -> bool {
    match app {
        "claude-desktop" => claude_desktop_config()
            .ok()
            .and_then(|p| p.parent().map(|d| d.is_dir()))
            .unwrap_or(false),
        "cursor" => home().is_ok_and(|h| h.join(".cursor").is_dir()),
        "claude-code" => crate::setup::which("claude"),
        _ => false,
    }
}

fn home() -> Result<PathBuf> {
    Ok(directories::BaseDirs::new()
        .context("no home folder")?
        .home_dir()
        .to_path_buf())
}

fn claude_desktop_config() -> Result<PathBuf> {
    let base = directories::BaseDirs::new().context("no home folder")?;
    // macOS: ~/Library/Application Support/Claude, Windows: %APPDATA%\Claude, Linux: ~/.config/Claude
    let dir = base.config_dir().join("Claude");
    Ok(dir.join("claude_desktop_config.json"))
}

/// Add or update `mcpServers.eru` in a JSON config, keeping everything else and a backup.
fn add_to_json(path: &PathBuf, exe: &str) -> Result<()> {
    let mut root: Value = if path.exists() {
        let text = std::fs::read_to_string(path)?;
        std::fs::write(path.with_extension("json.bak"), &text)?;
        if text.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&text).context("existing config is not valid JSON")?
        }
    } else {
        json!({})
    };
    let obj = root
        .as_object_mut()
        .context("config is not a JSON object")?;
    let servers = obj.entry("mcpServers").or_insert_with(|| json!({}));
    servers
        .as_object_mut()
        .context("mcpServers is not a JSON object")?
        .insert("eru".into(), json!({ "command": exe, "args": ["serve"] }));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&root)? + "\n")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_existing_servers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("c.json");
        std::fs::write(
            &path,
            r#"{"mcpServers":{"other":{"command":"x"}},"theme":"dark"}"#,
        )?;
        add_to_json(&path, "/bin/eru")?;
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["mcpServers"]["eru"]["args"][0], "serve");
        assert_eq!(v["theme"], "dark");
        assert!(path.with_extension("json.bak").exists());
        Ok(())
    }
}
