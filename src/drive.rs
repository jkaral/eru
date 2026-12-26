//! Google Drive: sign in once, then download the PDFs from your Goodnotes (or other) backup
//! folder straight into eru, with no Google Drive desktop app needed.
//!
//! Files are mirrored into `<data_dir>/drive/<folder name>/`, which eru indexes like any
//! other notes folder. Only PDFs and Markdown files are downloaded, and only when they change.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::{info, warn};

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const FILES_URL: &str = "https://www.googleapis.com/drive/v3/files";
const SCOPE: &str = "https://www.googleapis.com/auth/drive.readonly";
const FOLDER_MIME: &str = "application/vnd.google-apps.folder";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DriveConfig {
    /// OAuth client for a "Desktop app", from Google Cloud Console.
    pub client_id: String,
    pub client_secret: String,
    /// Drive folders to download.
    #[serde(default)]
    pub folders: Vec<DriveFolder>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DriveFolder {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFile {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    #[serde(default)]
    pub md5_checksum: Option<String>,
    #[serde(default)]
    pub modified_time: Option<String>,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into()
}

fn random_token(bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| anyhow::anyhow!("no randomness available: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

/// PKCE (RFC 7636): the challenge sent with the sign-in link.
fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn token_path(data_dir: &Path) -> PathBuf {
    data_dir.join("google-token.json")
}

#[derive(Serialize, Deserialize)]
struct StoredToken {
    refresh_token: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
}

pub fn is_signed_in(data_dir: &Path) -> bool {
    token_path(data_dir).exists()
}

/// Open Google's sign-in page in the browser and wait for the user to approve.
pub fn login(cfg: &DriveConfig, data_dir: &Path) -> Result<()> {
    if cfg.client_id.is_empty() {
        bail!("no Google client id set - see \"Google Drive sign-in\" in the README");
    }
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let verifier = random_token(48)?;
    let state = random_token(16)?;
    let params = [
        ("client_id", cfg.client_id.as_str()),
        ("redirect_uri", redirect.as_str()),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("code_challenge", &pkce_challenge(&verifier)),
        ("code_challenge_method", "S256"),
        ("access_type", "offline"),
        ("prompt", "consent"),
        ("state", state.as_str()),
    ];
    let url = format!("{AUTH_URL}?{}", encode_query(&params));
    println!("Opening Google sign-in in your browser. If it doesn't open, visit:\n\n{url}\n");
    let _ = webbrowser::open(&url);

    let code = wait_for_code(&listener, &state)?;
    let resp: TokenResponse = agent()
        .post(TOKEN_URL)
        .send_form([
            ("code", code.as_str()),
            ("client_id", cfg.client_id.as_str()),
            ("client_secret", cfg.client_secret.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("grant_type", "authorization_code"),
            ("code_verifier", verifier.as_str()),
        ])
        .context("Google refused the sign-in")?
        .body_mut()
        .read_json()?;
    let refresh_token = resp
        .refresh_token
        .context("Google sent no refresh token; try signing in again")?;
    save_token(data_dir, &refresh_token)?;
    Ok(())
}

fn save_token(data_dir: &Path, refresh_token: &str) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let path = token_path(data_dir);
    std::fs::write(
        &path,
        serde_json::to_string(&StoredToken {
            refresh_token: refresh_token.into(),
        })?,
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Accept the browser's redirect and pull the code out of it.
fn wait_for_code(listener: &TcpListener, state: &str) -> Result<String> {
    loop {
        let (mut stream, _) = listener.accept()?;
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line)?;
        let query = line
            .split_whitespace()
            .nth(1)
            .and_then(|p| p.split_once('?'))
            .map(|(_, q)| q);
        let Some(query) = query else {
            continue; // e.g. a favicon request
        };
        let params = parse_query(query);
        let (ok, message) = match (params.get("code"), params.get("state"), params.get("error")) {
            (_, _, Some(err)) => (
                Err(anyhow::anyhow!("sign-in was cancelled ({err})")),
                "Sign-in was cancelled.",
            ),
            (Some(code), Some(s), _) if s == state => (
                Ok(code.clone()),
                "eru is connected to Google Drive. You can close this tab.",
            ),
            _ => (
                Err(anyhow::anyhow!("unexpected reply from the browser")),
                "Something went wrong. Please try again.",
            ),
        };
        let body = format!(
            "<html><body style=\"font-family:sans-serif;padding:3em\"><h2>{message}</h2></body></html>"
        );
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        return ok;
    }
}

fn access_token(cfg: &DriveConfig, data_dir: &Path) -> Result<String> {
    let stored: StoredToken = serde_json::from_str(
        &std::fs::read_to_string(token_path(data_dir))
            .context("not signed in to Google Drive - run `eru drive login`")?,
    )?;
    let resp: TokenResponse = agent()
        .post(TOKEN_URL)
        .send_form([
            ("client_id", cfg.client_id.as_str()),
            ("client_secret", cfg.client_secret.as_str()),
            ("refresh_token", stored.refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ])
        .context("could not refresh the Google sign-in - run `eru drive login` again")?
        .body_mut()
        .read_json()?;
    Ok(resp.access_token)
}

/// Did Google say that the saved sign-in no longer counts?
pub fn is_signed_out(e: &anyhow::Error) -> bool {
    e.chain().any(|c| {
        matches!(
            c.downcast_ref::<ureq::Error>(),
            Some(ureq::Error::StatusCode(400 | 401))
        )
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileList {
    files: Vec<RemoteFile>,
    #[serde(default)]
    next_page_token: Option<String>,
}

fn list(token: &str, q: &str) -> Result<Vec<RemoteFile>> {
    let mut out = vec![];
    let mut page: Option<String> = None;
    loop {
        let mut req = agent()
            .get(FILES_URL)
            .header("Authorization", &format!("Bearer {token}"))
            .query("q", q)
            .query(
                "fields",
                "nextPageToken, files(id, name, mimeType, md5Checksum, modifiedTime)",
            )
            .query("pageSize", "1000");
        if let Some(p) = &page {
            req = req.query("pageToken", p);
        }
        let resp: FileList = req.call()?.body_mut().read_json()?;
        out.extend(resp.files);
        match resp.next_page_token {
            Some(p) => page = Some(p),
            None => return Ok(out),
        }
    }
}

/// Drive folders whose name contains `hint` (case-insensitive), e.g. "goodnotes".
pub fn find_folders(cfg: &DriveConfig, data_dir: &Path, hint: &str) -> Result<Vec<DriveFolder>> {
    let token = access_token(cfg, data_dir)?;
    let q = format!(
        "mimeType = '{FOLDER_MIME}' and trashed = false and name contains '{}'",
        hint.replace('\\', "\\\\").replace('\'', "\\'")
    );
    Ok(list(&token, &q)?
        .into_iter()
        .map(|f| DriveFolder {
            id: f.id,
            name: f.name,
        })
        .collect())
}

/// What one sync of a folder needs to do.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// (file id, local path relative to the folder mirror)
    pub download: Vec<(String, PathBuf)>,
    /// Local paths whose Drive file is gone.
    pub delete: Vec<PathBuf>,
}

/// Compare Drive's listing with what was downloaded last time.
pub fn plan(
    remote: &[(PathBuf, RemoteFile)],
    previous: &HashMap<String, String>,
) -> (Plan, HashMap<String, String>) {
    let mut plan = Plan::default();
    let mut next = HashMap::new();
    for (rel, f) in remote {
        let version = f
            .md5_checksum
            .clone()
            .or_else(|| f.modified_time.clone())
            .unwrap_or_default();
        let key = rel.to_string_lossy().to_string();
        if previous.get(&key) != Some(&version) {
            plan.download.push((f.id.clone(), rel.clone()));
        }
        next.insert(key, version);
    }
    for key in previous.keys() {
        if !next.contains_key(key) {
            plan.delete.push(PathBuf::from(key));
        }
    }
    plan.delete.sort();
    (plan, next)
}

fn wanted(f: &RemoteFile) -> bool {
    let n = f.name.to_lowercase();
    f.mime_type == "application/pdf" || n.ends_with(".pdf") || n.ends_with(".md")
}

/// Every wanted file below a folder, with its path relative to that folder.
fn walk(
    token: &str,
    folder_id: &str,
    prefix: &Path,
    out: &mut Vec<(PathBuf, RemoteFile)>,
) -> Result<()> {
    let q = format!("'{folder_id}' in parents and trashed = false");
    for f in list(token, &q)? {
        let rel = prefix.join(safe_name(&f.name));
        if f.mime_type == FOLDER_MIME {
            walk(token, &f.id, &rel, out)?;
        } else if wanted(&f) {
            out.push((rel, f));
        }
    }
    Ok(())
}

/// Drive allows characters in names that file systems don't.
fn safe_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

pub fn mirror_root(data_dir: &Path) -> PathBuf {
    data_dir.join("drive")
}

/// Download new and changed files from every configured Drive folder. Returns files changed.
pub fn sync(cfg: &DriveConfig, data_dir: &Path) -> Result<usize> {
    if cfg.folders.is_empty() || !is_signed_in(data_dir) {
        return Ok(0);
    }
    let token = access_token(cfg, data_dir)?;
    let state_path = data_dir.join("drive-state.json");
    let mut state: HashMap<String, HashMap<String, String>> = std::fs::read_to_string(&state_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut changed = 0;
    for folder in &cfg.folders {
        let local = mirror_root(data_dir).join(safe_name(&folder.name));
        let mut remote = vec![];
        walk(&token, &folder.id, Path::new(""), &mut remote)?;
        let previous = state.remove(&folder.id).unwrap_or_default();
        let (plan, mut next) = plan(&remote, &previous);
        for (id, rel) in &plan.download {
            let dest = local.join(rel);
            if let Some(dir) = dest.parent() {
                std::fs::create_dir_all(dir)?;
            }
            info!(file = %rel.display(), "downloading from Google Drive");
            match download(&token, id, &dest) {
                Ok(()) => changed += 1,
                Err(e) => {
                    warn!(file = %rel.display(), error = %e, "download failed, will retry");
                    next.remove(&rel.to_string_lossy().to_string());
                }
            }
        }
        for rel in &plan.delete {
            let _ = std::fs::remove_file(local.join(rel));
            changed += 1;
        }
        state.insert(folder.id.clone(), next);
    }
    std::fs::write(&state_path, serde_json::to_string(&state)?)?;
    Ok(changed)
}

fn download(token: &str, id: &str, dest: &Path) -> Result<()> {
    let mut resp = agent()
        .get(format!("{FILES_URL}/{id}"))
        .header("Authorization", &format!("Bearer {token}"))
        .query("alt", "media")
        .call()?;
    // Write to a temporary file first so the watcher never sees half a PDF.
    let tmp = dest.with_extension("eru-download");
    let mut file = std::fs::File::create(&tmp)?;
    std::io::copy(&mut resp.body_mut().as_reader(), &mut file)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

fn encode_query(params: &[(&str, &str)]) -> String {
    params
        .iter()
        .map(|(k, v)| format!("{}={}", percent(k), percent(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn percent(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_query(q: &str) -> HashMap<String, String> {
    q.split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (percent_decode(k), percent_decode(v)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc_7636_example() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn query_round_trip() {
        let q = encode_query(&[("code", "4/0Ab_x y"), ("state", "a+b")]);
        let p = parse_query(&q);
        assert_eq!(p["code"], "4/0Ab_x y");
        assert_eq!(p["state"], "a+b");
    }

    fn file(id: &str, md5: &str) -> RemoteFile {
        RemoteFile {
            id: id.into(),
            name: format!("{id}.pdf"),
            mime_type: "application/pdf".into(),
            md5_checksum: Some(md5.into()),
            modified_time: None,
        }
    }

    #[test]
    fn plans_only_changed_and_deleted_files() {
        let previous: HashMap<String, String> = [
            ("a.pdf".into(), "1".into()),
            ("b.pdf".into(), "1".into()),
            ("gone.pdf".into(), "1".into()),
        ]
        .into();
        let remote = vec![
            (PathBuf::from("a.pdf"), file("a", "1")), // unchanged
            (PathBuf::from("b.pdf"), file("b", "2")), // changed
            (PathBuf::from("c.pdf"), file("c", "1")), // new
        ];
        let (plan, next) = plan(&remote, &previous);
        let ids: Vec<_> = plan.download.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["b", "c"]);
        assert_eq!(plan.delete, [PathBuf::from("gone.pdf")]);
        assert_eq!(next.len(), 3);
    }

    #[test]
    fn receives_the_code_from_the_browser_redirect() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let browser = std::thread::spawn(move || {
            use std::io::Read;
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(b"GET /?state=xyz&code=4%2F0Abc&scope=drive HTTP/1.1\r\nHost: x\r\n\r\n")
                .unwrap();
            let mut page = String::new();
            s.read_to_string(&mut page).unwrap();
            page
        });
        assert_eq!(wait_for_code(&listener, "xyz").unwrap(), "4/0Abc");
        assert!(
            browser
                .join()
                .unwrap()
                .contains("connected to Google Drive")
        );
    }

    #[test]
    fn tells_a_lost_sign_in_from_being_offline() {
        let refused = |code| {
            Err::<(), _>(ureq::Error::StatusCode(code))
                .context("could not refresh the Google sign-in")
                .unwrap_err()
        };
        assert!(is_signed_out(&refused(400)));
        assert!(!is_signed_out(&refused(503)));
        assert!(!is_signed_out(&anyhow::anyhow!("no network")));
    }

    #[test]
    fn makes_names_safe() {
        assert_eq!(safe_name("Week 1: Graphs?"), "Week 1_ Graphs_");
    }
}
