//! Google Drive: sign in once, then download the PDFs from your Goodnotes (or other) backup
//! folder straight into eru, with no Google Drive desktop app needed.
//!
//! Files are mirrored into `<data_dir>/drive/<folder name>/`, which eru indexes like any
//! other notes folder. Only PDF, Word, PowerPoint, LibreOffice, Markdown and Obsidian Canvas
//! files are downloaded, and only when they change. Google Docs and Slides aren't files, so Google makes a Word or PowerPoint file.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, TryLockError};
use std::time::{Duration, Instant};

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
/// What Google's own documents, slides, shortcuts and so on are.
const GOOGLE_MIME: &str = "application/vnd.google-apps.";
/// What Google says about a file.
const FIELDS: &str =
    "id, name, mimeType, md5Checksum, modifiedTime, createdTime, shortcutDetails(targetId)";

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
    #[serde(default)]
    pub created_time: Option<String>,
    /// Only for a shortcut.
    #[serde(default)]
    pub shortcut_details: Option<Shortcut>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Shortcut {
    /// The file or folder it leads to.
    pub target_id: String,
}

impl RemoteFile {
    /// For Google Docs and Slides: the file to ask for instead, and its ending.
    fn export(&self) -> Option<(&'static str, &'static str)> {
        match self.mime_type.strip_prefix(GOOGLE_MIME)? {
            "document" => Some((
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                ".docx",
            )),
            "presentation" => Some((
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
                ".pptx",
            )),
            _ => None,
        }
    }
}

/// Google makes files of up to 10 MB from its documents.
#[derive(Debug)]
struct TooBig;

impl std::fmt::Display for TooBig {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Google can't make a file of more than 10 MB from it")
    }
}

impl std::error::Error for TooBig {}

/// In front of the version of a document that is too big. Asking again helps only after a change.
const TOO_BIG: &str = "too big: ";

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

/// Did Google say that a folder doesn't exist, at least not for this user?
fn is_gone(e: &anyhow::Error) -> bool {
    matches!(e.downcast_ref(), Some(ureq::Error::StatusCode(404)))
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
            .query("fields", format!("nextPageToken, files({FIELDS})"))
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

/// A folder to choose from.
#[derive(Debug, Serialize, PartialEq)]
pub struct Choice {
    pub id: String,
    pub name: String,
    /// Someone else shared it, such as a teacher.
    pub shared: bool,
}

/// The folders inside one, or the ones at the top of the user's Drive and those others shared.
pub fn folders_in(cfg: &DriveConfig, data_dir: &Path, inside: Option<&str>) -> Result<Vec<Choice>> {
    let token = access_token(cfg, data_dir)?;
    let find = |wanted: &str, shared: bool| -> Result<Vec<Choice>> {
        let q = format!("mimeType = '{FOLDER_MIME}' and trashed = false and {wanted}");
        let mut found: Vec<Choice> = list(&token, &q)?
            .into_iter()
            .map(|f| Choice {
                id: f.id,
                name: f.name,
                shared,
            })
            .collect();
        found.sort_by_key(|f| f.name.to_lowercase());
        Ok(found)
    };
    let Some(id) = inside else {
        let mut all = find("'root' in parents", false)?;
        all.extend(find("sharedWithMe = true", true)?);
        return Ok(all);
    };
    // It goes into a question to Google.
    if !is_id(id) {
        bail!("that isn't a Google Drive folder");
    }
    find(&format!("'{id}' in parents"), false)
}

pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// What one sync of a folder needs to do.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Each with its local path relative to the folder mirror.
    pub download: Vec<(RemoteFile, PathBuf)>,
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
        let had = previous.get(&key).map(String::as_str);
        if had.map(|v| v.strip_prefix(TOO_BIG).unwrap_or(v)) != Some(version.as_str()) {
            plan.download.push((f.clone(), rel.clone()));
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

fn has_note_ending(name: &str) -> bool {
    let name = name.to_lowercase();
    // "~$" is the small file next to one that is open in Office.
    [".pdf", ".md", ".canvas"].iter().any(|e| name.ends_with(e))
        || (!name.starts_with("~$")
            && [".docx", ".pptx", ".odt", ".odp"]
                .iter()
                .any(|e| name.ends_with(e)))
}

fn wanted(f: &RemoteFile) -> bool {
    // Nothing can be downloaded for a form or a shortcut, whatever its name ends with.
    if f.mime_type.starts_with(GOOGLE_MIME) {
        return f.export().is_some();
    }
    f.mime_type == "application/pdf" || has_note_ending(&f.name)
}

/// Every wanted file below a folder, with its path relative to that folder. Notes and folders that
/// a shortcut leads to come last, so that a note that is in the folder itself keeps its place.
/// `chosen` are the folders the user chose, which bring their own notes.
fn walk(
    drive: &dyn Drive,
    folder_id: &str,
    chosen: &[DriveFolder],
    out: &mut Vec<(PathBuf, RemoteFile)>,
) -> Result<()> {
    let mut seen = HashSet::new();
    let mut shortcuts = VecDeque::new();
    look_in(
        drive,
        folder_id,
        Path::new(""),
        &mut seen,
        &mut shortcuts,
        out,
    )?;
    while let Some((prefix, shortcut, target)) = shortcuts.pop_front() {
        if seen.contains(&target) || chosen.iter().any(|c| c.id == target) {
            continue;
        }
        let mut f = match drive.find(&target) {
            Ok(f) => f,
            Err(e) if is_gone(&e) => {
                info!(name = %shortcut.name, "this shortcut leads nowhere");
                continue;
            }
            Err(e) => return Err(e),
        };
        // It is called what the user called it, as long as that still says what it is.
        let any_name = f.mime_type == FOLDER_MIME || f.export().is_some();
        if any_name || Path::new(&f.name).extension() == Path::new(&shortcut.name).extension() {
            f.name = shortcut.name;
        }
        f.created_time = shortcut.created_time;
        if f.mime_type == FOLDER_MIME {
            let inside = prefix.join(safe_name(&f.name));
            look_in(drive, &f.id, &inside, &mut seen, &mut shortcuts, out)?;
        } else {
            out.extend(note(&prefix, f));
        }
    }
    Ok(())
}

/// A folder and those in it. `seen` are the folders that don't have to be looked at any more: a
/// shortcut can lead back to where it is.
fn look_in(
    drive: &dyn Drive,
    folder_id: &str,
    prefix: &Path,
    seen: &mut HashSet<String>,
    shortcuts: &mut VecDeque<(PathBuf, RemoteFile, String)>,
    out: &mut Vec<(PathBuf, RemoteFile)>,
) -> Result<()> {
    if !seen.insert(folder_id.to_string()) {
        return Ok(());
    }
    for f in drive.files_in(folder_id)? {
        if f.mime_type == FOLDER_MIME {
            let inside = prefix.join(safe_name(&f.name));
            look_in(drive, &f.id, &inside, seen, shortcuts, out)?;
        } else if let Some(Shortcut { target_id }) = f.shortcut_details.clone() {
            shortcuts.push_back((prefix.to_path_buf(), f, target_id));
        } else {
            out.extend(note(prefix, f));
        }
    }
    Ok(())
}

/// Where a file goes, if it is one eru can read.
fn note(prefix: &Path, f: RemoteFile) -> Option<(PathBuf, RemoteFile)> {
    if !wanted(&f) {
        return None;
    }
    let mut name = safe_name(&f.name);
    // Or eru wouldn't see that it's a note.
    if let Some((_, ending)) = f.export() {
        // Google keeps "Essay.docx" as the name of a Word file it turned into a document.
        if !name.to_lowercase().ends_with(ending) {
            name.push_str(ending);
        }
    } else if !has_note_ending(&name) {
        name.push_str(".pdf");
    }
    Some((prefix.join(name), f))
}

/// Drive lets files share a name. Here the oldest keeps it, and the next ones get a number.
fn tell_apart(files: &mut [(PathBuf, RemoteFile)]) {
    files.sort_by(|(_, a), (_, b)| (&a.created_time, &a.id).cmp(&(&b.created_time, &b.id)));
    let mut taken = HashSet::new();
    for (path, _) in files {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let ext = path.extension().unwrap_or_default().to_string_lossy();
        *path = free_name(&mut taken, |n| match n {
            1 => path.clone(),
            n => path.with_file_name(format!("{stem} ({n}).{ext}")),
        });
    }
}

/// The first of these names that isn't taken. Windows and Mac don't tell capitals apart.
pub fn free_name(taken: &mut HashSet<String>, name: impl Fn(usize) -> PathBuf) -> PathBuf {
    let mut n = 1;
    while !taken.insert(name(n).to_string_lossy().to_lowercase()) {
        n += 1;
    }
    name(n)
}

/// Drive allows names that file systems don't, and "..", which means the folder above.
pub fn safe_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    match name.trim_end_matches(['.', ' ']) {
        "" => "_".into(),
        name => name.into(),
    }
}

pub fn mirror_root(data_dir: &Path) -> PathBuf {
    data_dir.join("drive")
}

/// What a sync did.
#[derive(Debug, Default, PartialEq)]
pub struct Synced {
    /// Files that changed on this computer.
    pub changed: usize,
    /// The ids of folders that Google can't find: deleted, or no longer shared. Their notes stay here.
    pub gone: Vec<String>,
}

/// Download new and changed files from every configured Drive folder, for as long as `go_on` says so.
pub fn sync(cfg: &DriveConfig, data_dir: &Path, go_on: &dyn Fn() -> bool) -> Result<Synced> {
    // Two at once would download everything twice.
    static BUSY: Mutex<()> = Mutex::new(());
    let _busy = loop {
        match BUSY.try_lock() {
            Ok(busy) => break busy,
            Err(TryLockError::Poisoned(busy)) => break busy.into_inner(),
            Err(TryLockError::WouldBlock) if go_on() => {
                std::thread::sleep(Duration::from_millis(500));
            }
            Err(TryLockError::WouldBlock) => return Ok(Synced::default()),
        }
    };
    let removed = remove_others(&cfg.folders, data_dir)?;
    if cfg.folders.is_empty() || !is_signed_in(data_dir) {
        return Ok(Synced {
            changed: removed,
            gone: vec![],
        });
    }
    let google = Google {
        token: Token::new(|| access_token(cfg, data_dir))?,
    };
    let mut synced = mirror(&google, &cfg.folders, data_dir, go_on)?;
    synced.changed += removed;
    Ok(synced)
}

/// What was downloaded: for each folder in Drive, its files and their versions.
type State = HashMap<String, HashMap<String, String>>;

/// In the state, next to the folders: the name that each has on this computer.
const NAMES: &str = "names";

fn state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("drive-state.json")
}

fn load_state(data_dir: &Path) -> State {
    std::fs::read_to_string(state_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// The folders on this computer. Two with the same name in Drive get different ones here.
fn local_names(folders: &[DriveFolder]) -> Vec<String> {
    let mut taken = HashSet::new();
    let names = folders.iter().map(|folder| {
        let name = safe_name(&folder.name);
        let free = free_name(&mut taken, |n| match n {
            1 => name.clone().into(),
            n => format!("{name} ({n})").into(),
        });
        free.to_string_lossy().into_owned()
    });
    names.collect()
}

/// Bring this computer in line with the folders that are chosen now, before asking Google anything.
/// Copies from the others are removed here. In Google Drive nothing changes.
fn remove_others(folders: &[DriveFolder], data_dir: &Path) -> Result<usize> {
    let mut state = load_state(data_dir);
    let before = state.clone();
    let mut names = state.remove(NAMES).unwrap_or_default();
    let root = mirror_root(data_dir);
    let mut removed = 0;
    let mut remove = |files: HashMap<String, String>, name: &str| {
        let local = root.join(name);
        for path in files.keys().map(|rel| local.join(rel)) {
            removed += usize::from(std::fs::remove_file(&path).is_ok());
            // And the folders that are empty now.
            let mut inside = path
                .ancestors()
                .skip(1)
                .take_while(|d| d.starts_with(&local));
            while inside
                .next()
                .is_some_and(|d| std::fs::remove_dir(d).is_ok())
            {}
        }
    };
    let chosen: HashSet<&str> = folders.iter().map(|f| f.id.as_str()).collect();
    let ids: Vec<String> = state.keys().cloned().collect();
    for id in ids.iter().filter(|id| !chosen.contains(id.as_str())) {
        if let (Some(files), Some(name)) = (state.remove(id), names.remove(id)) {
            remove(files, &name);
        }
    }
    names.retain(|id, _| chosen.contains(id.as_str()));
    for (folder, name) in folders.iter().zip(local_names(folders)) {
        // "Notes (2)" is called "Notes" when the other one is gone.
        if let Some(old) = names.insert(folder.id.clone(), name.clone())
            && old != name
            && (root.join(&name).exists()
                || std::fs::rename(root.join(&old), root.join(&name)).is_err())
        {
            remove(state.remove(&folder.id).unwrap_or_default(), &old);
        }
    }
    if !names.is_empty() {
        state.insert(NAMES.into(), names);
    }
    if state != before {
        std::fs::create_dir_all(data_dir)?;
        save_state(&state_path(data_dir), &state)?;
    }
    Ok(removed)
}

/// What eru asks of Google Drive, so that tests can answer instead.
trait Drive {
    /// Fails with 404 when a file or folder isn't there, or is in the bin.
    fn find(&self, id: &str) -> Result<RemoteFile>;
    fn files_in(&self, folder_id: &str) -> Result<Vec<RemoteFile>>;
    fn download(&self, file: &RemoteFile, dest: &Path) -> Result<()>;
}

/// Google's keys work for an hour, and the first download can take longer.
const KEY_LASTS: Duration = Duration::from_secs(45 * 60);

/// A key for Google, and how to get the next one.
struct Token<F> {
    ask: F,
    lasts: Duration,
    now: RefCell<(String, Instant)>,
}

impl<F: Fn() -> Result<String>> Token<F> {
    fn new(ask: F) -> Result<Self> {
        let now = RefCell::new((ask()?, Instant::now()));
        Ok(Self {
            ask,
            lasts: KEY_LASTS,
            now,
        })
    }

    fn get(&self) -> Result<String> {
        let mut now = self.now.borrow_mut();
        if now.1.elapsed() >= self.lasts {
            *now = ((self.ask)()?, Instant::now());
        }
        Ok(now.0.clone())
    }
}

struct Google<F> {
    token: Token<F>,
}

impl<F: Fn() -> Result<String>> Drive for Google<F> {
    fn find(&self, id: &str) -> Result<RemoteFile> {
        find(FILES_URL, &self.token.get()?, id)
    }

    fn files_in(&self, folder_id: &str) -> Result<Vec<RemoteFile>> {
        let q = format!("'{folder_id}' in parents and trashed = false");
        list(&self.token.get()?, &q)
    }

    fn download(&self, file: &RemoteFile, dest: &Path) -> Result<()> {
        download(FILES_URL, &self.token.get()?, file, dest)
    }
}

fn mirror(
    drive: &dyn Drive,
    folders: &[DriveFolder],
    data_dir: &Path,
    go_on: &dyn Fn() -> bool,
) -> Result<Synced> {
    let root = mirror_root(data_dir);
    let state_path = state_path(data_dir);
    let mut state = load_state(data_dir);
    let names = local_names(folders);
    let mut synced = Synced::default();
    // A folder can be inside another one. Its notes are needed only once.
    let mut seen = HashSet::new();
    let mut used = HashMap::new();
    for (folder, name) in folders.iter().zip(&names) {
        if !go_on() {
            break;
        }
        let local = root.join(name);
        let mut remote = vec![];
        let mut result = walk(drive, &folder.id, folders, &mut remote);
        // Google can also list a folder that is gone as an empty one. That must not empty it here.
        let had = state.get(&folder.id).is_some_and(|files| !files.is_empty());
        if result.is_ok() && remote.is_empty() && had {
            result = drive.find(&folder.id).map(|_| ());
        }
        if let Err(e) = result {
            if !is_gone(&e) {
                // What arrived from the folders before this one must not be downloaded again.
                save_state(&state_path, &state)?;
                return Err(e);
            }
            // The other folders still get their notes.
            warn!(folder = %folder.name, "Google Drive can't find this folder");
            synced.gone.push(folder.id.clone());
            used.extend(state.get(&folder.id).into_iter().flat_map(|files| {
                files.keys().map(|rel| {
                    let path = local.join(rel);
                    (path.to_string_lossy().to_lowercase(), path)
                })
            }));
            continue;
        }
        remote.retain(|(_, f)| seen.insert(f.id.clone()));
        tell_apart(&mut remote);
        // What is here now. A file that disappeared from this computer is downloaded again.
        let mut here = state.remove(&folder.id).unwrap_or_default();
        let shared = root.join(safe_name(&folder.name));
        if local != shared {
            // Folders with the same name used to share one here. Clean up what this one left in it.
            let old = here.keys().map(|rel| shared.join(rel));
            // "GoodNotes" and "Goodnotes" are one folder on Windows and Mac, and two on Linux.
            let real = |p: &Path| p.canonicalize().ok();
            let is_used = |p: &PathBuf| {
                let other: Option<&PathBuf> = used.get(&p.to_string_lossy().to_lowercase());
                other.is_some_and(|o| real(o).is_some() && real(o) == real(p))
            };
            for path in old.filter(|p| !is_used(p)) {
                let _ = std::fs::remove_file(path);
            }
        }
        used.extend(remote.iter().map(|(rel, _)| {
            let path = local.join(rel);
            (path.to_string_lossy().to_lowercase(), path)
        }));
        here.retain(|rel, version| local.join(rel).exists() || version.starts_with(TOO_BIG));
        new_capitals(&local, &remote, &mut here);
        let (plan, next) = plan(&remote, &here);
        let mut saved = Instant::now();
        for (file, rel) in &plan.download {
            if !go_on() {
                break;
            }
            info!(file = %rel.display(), "downloading from Google Drive");
            let dest = local.join(rel);
            let dir = dest.parent().unwrap_or(&local);
            let result = std::fs::create_dir_all(dir)
                .map_err(Into::into)
                .and_then(|_| drive.download(file, &dest));
            let key = rel.to_string_lossy().to_string();
            if let Err(e) = result {
                if e.is::<TooBig>() {
                    warn!(file = %rel.display(), error = %e, "skipped until it changes");
                    here.insert(key.clone(), format!("{TOO_BIG}{}", next[&key]));
                } else {
                    warn!(file = %rel.display(), error = %e, "download failed, will retry");
                }
                continue;
            }
            synced.changed += 1;
            here.insert(key.clone(), next[&key].clone());
            // The first time can take hours. Don't start over when it's interrupted.
            if saved.elapsed() > Duration::from_secs(10) {
                state.insert(folder.id.clone(), here.clone());
                save_state(&state_path, &state)?;
                saved = Instant::now();
            }
        }
        for rel in &plan.delete {
            let _ = std::fs::remove_file(local.join(rel));
            here.remove(&*rel.to_string_lossy());
            synced.changed += 1;
        }
        state.insert(folder.id.clone(), here);
    }
    save_state(&state_path, &state)?;
    Ok(synced)
}

/// Rename files whose name only got other capitals. To Windows and Mac they are the same file, so
/// removing the old name after downloading the new one would remove the note.
fn new_capitals(
    local: &Path,
    remote: &[(PathBuf, RemoteFile)],
    here: &mut HashMap<String, String>,
) {
    let old: HashMap<String, String> = here.keys().map(|k| (k.to_lowercase(), k.clone())).collect();
    let names: HashSet<_> = remote
        .iter()
        .map(|(rel, _)| rel.to_string_lossy())
        .collect();
    for (rel, _) in remote {
        let key = rel.to_string_lossy().to_string();
        let Some(old) = old.get(&key.to_lowercase()) else {
            continue;
        };
        if here.contains_key(&key) || names.contains(old.as_str()) {
            continue;
        }
        let to = local.join(rel);
        let _ = std::fs::create_dir_all(to.parent().unwrap_or(local));
        if std::fs::rename(local.join(old), to).is_ok()
            && let Some(version) = here.remove(old)
        {
            here.insert(key, version);
        }
    }
}

/// Written next to it first, so that it's never half there.
fn save_state(path: &Path, state: &State) -> Result<()> {
    let new = path.with_extension("new");
    std::fs::write(&new, serde_json::to_string(state)?)?;
    Ok(std::fs::rename(new, path)?)
}

fn find(files_url: &str, token: &str, id: &str) -> Result<RemoteFile> {
    #[derive(Deserialize)]
    struct Found {
        #[serde(default)]
        trashed: bool,
        #[serde(flatten)]
        file: RemoteFile,
    }
    let mut resp = agent()
        .get(format!("{files_url}/{id}"))
        .header("Authorization", &format!("Bearer {token}"))
        .query("fields", format!("trashed, {FIELDS}"))
        .config()
        // The answer says what is wrong.
        .http_status_as_error(false)
        .build()
        .call()?;
    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        let why = resp.body_mut().read_to_string().unwrap_or_default();
        // Not for this user, unless eru only asked too often.
        let refused = status == 403 && !why.contains("ateLimitExceeded");
        return Err(ureq::Error::StatusCode(if refused { 404 } else { status }).into());
    }
    let found: Found = resp.body_mut().read_json()?;
    if found.trashed {
        return Err(ureq::Error::StatusCode(404).into());
    }
    Ok(found.file)
}

fn download(files_url: &str, token: &str, file: &RemoteFile, dest: &Path) -> Result<()> {
    // A big notebook on a slow connection needs far longer than an answer.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_recv_body(Some(Duration::from_secs(3600)))
        .build()
        .into();
    let url = format!("{files_url}/{}", file.id);
    let request = match file.export() {
        None => agent.get(url).query("alt", "media"),
        Some((kind, _)) => agent.get(format!("{url}/export")).query("mimeType", kind),
    };
    let mut resp = request
        .header("Authorization", &format!("Bearer {token}"))
        .config()
        // The answer says what is wrong.
        .http_status_as_error(false)
        .build()
        .call()?;
    let status = resp.status();
    if !status.is_success() {
        let why = resp.body_mut().read_to_string().unwrap_or_default();
        if why.contains("exportSizeLimitExceeded") {
            return Err(TooBig.into());
        }
        return Err(ureq::Error::StatusCode(status.as_u16()).into());
    }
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

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let code = s.get(i + 1..i + 3).unwrap_or_default();
                if let Ok(b) = u8::from_str_radix(code, 16) {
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
            created_time: None,
            shortcut_details: None,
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
        let ids: Vec<_> = plan.download.iter().map(|(f, _)| f.id.as_str()).collect();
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

    /// Google Drive with these files: (folder, id, name, content). Remembers what was downloaded.
    #[derive(Default)]
    struct Fake {
        files: Vec<(&'static str, &'static str, &'static str, &'static str)>,
        broken: &'static str,
        /// Folders that Google lists as empty, although they are gone.
        gone: Vec<&'static str>,
        /// Folders that Google answers with this instead.
        refused: Vec<(&'static str, u16)>,
        downloaded: std::cell::RefCell<Vec<String>>,
    }

    impl Drive for Fake {
        fn find(&self, id: &str) -> Result<RemoteFile> {
            if self.gone.contains(&id) {
                return Err(ureq::Error::StatusCode(404).into());
            }
            let known = self.files.iter().find(|f| f.1 == id);
            Ok(remote(known.unwrap_or(&("", "", "", "folder"))))
        }

        fn files_in(&self, folder: &str) -> Result<Vec<RemoteFile>> {
            if let Some((_, status)) = self.refused.iter().find(|r| r.0 == folder) {
                return Err(ureq::Error::StatusCode(*status).into());
            }
            Ok(self
                .files
                .iter()
                .filter(|f| f.0 == folder)
                .map(remote)
                .collect())
        }

        fn download(&self, file: &RemoteFile, dest: &Path) -> Result<()> {
            let id = file.id.as_str();
            if self.broken == "too big" {
                self.downloaded.borrow_mut().push(id.into());
                return Err(TooBig.into());
            }
            if id == self.broken {
                bail!("no network");
            }
            let file = self.files.iter().find(|f| f.1 == id).unwrap();
            self.downloaded.borrow_mut().push(id.into());
            Ok(std::fs::write(dest, file.3)?)
        }
    }

    /// What Google says about a file of `Fake`. The content of a shortcut is "to:" and an id.
    fn remote(
        (_, id, name, content): &(&'static str, &'static str, &'static str, &'static str),
    ) -> RemoteFile {
        let target = content.strip_prefix("to:");
        RemoteFile {
            name: name.to_string(),
            mime_type: match *content {
                "folder" => FOLDER_MIME.into(),
                _ if target.is_some() => format!("{GOOGLE_MIME}shortcut"),
                _ if id.starts_with(GOOGLE_MIME) => id.to_string(),
                _ => "application/pdf".into(),
            },
            shortcut_details: target.map(|t| Shortcut {
                target_id: t.into(),
            }),
            ..file(id, content)
        }
    }

    fn folder(id: &str, name: &str) -> DriveFolder {
        DriveFolder {
            id: id.into(),
            name: name.into(),
        }
    }

    /// Everything in the data folder's copy of Drive: path and content.
    fn copied(data_dir: &Path) -> Vec<(String, String)> {
        let root = mirror_root(data_dir);
        let mut files: Vec<_> = walkdir::WalkDir::new(&root)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
            .map(|e| {
                let path = e.path().strip_prefix(&root).unwrap().to_string_lossy();
                let content = std::fs::read_to_string(e.path()).unwrap();
                (path.replace('\\', "/"), content)
            })
            .collect();
        files.sort();
        files
    }

    fn pairs(files: &[(&str, &str)]) -> Vec<(String, String)> {
        let own = |f: &(&str, &str)| (f.0.to_string(), f.1.to_string());
        files.iter().map(own).collect()
    }

    /// Drive lets two files in a folder have the same name, and computers don't.
    #[test]
    fn keeps_both_notes_with_the_same_name() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("g", "Goodnotes")];
        let drive = Fake {
            files: vec![
                ("g", "1", "Physics.pdf", "waves"),
                ("g", "2", "Physics.pdf", "forces"),
                ("g", "3", "physics.pdf", "heat"),
            ],
            ..Default::default()
        };
        mirror(&drive, &folders, dir.path(), &|| true)?;
        assert_eq!(
            copied(dir.path()),
            pairs(&[
                ("Goodnotes/Physics (2).pdf", "forces"),
                ("Goodnotes/Physics.pdf", "waves"),
                ("Goodnotes/physics (3).pdf", "heat"),
            ])
        );
        // Nothing changed in Drive, so nothing is downloaded again.
        assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 0);
        assert_eq!(drive.downloaded.borrow().len(), 3);
        Ok(())
    }

    /// Signing in picks every folder with "goodnotes" in its name, also one inside another.
    #[test]
    fn keeps_folders_with_the_same_name_apart() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [
            folder("a", "GoodNotes"),
            folder("b", "Goodnotes"),
            folder("c", "Old Goodnotes"),
        ];
        let mut drive = Fake {
            files: vec![
                ("a", "1", "Physics.pdf", "new"),
                ("a", "c", "Old Goodnotes", "folder"),
                ("b", "2", "Physics.pdf", "old"),
                ("c", "3", "Maths.pdf", "sums"),
            ],
            ..Default::default()
        };
        mirror(&drive, &folders, dir.path(), &|| true)?;
        let all = [
            ("GoodNotes/Old Goodnotes/Maths.pdf", "sums"),
            ("GoodNotes/Physics.pdf", "new"),
            ("Goodnotes (2)/Physics.pdf", "old"),
        ];
        assert_eq!(copied(dir.path()), pairs(&all));
        assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 0);
        // Deleting a note in one folder leaves the other's alone.
        drive.files.remove(2);
        mirror(&drive, &folders, dir.path(), &|| true)?;
        assert_eq!(copied(dir.path()), pairs(&all[..2]));
        Ok(())
    }

    #[test]
    fn a_note_missing_on_this_computer_is_downloaded_again() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("g", "Goodnotes")];
        let drive = Fake {
            files: vec![("g", "1", "Physics.pdf", "waves")],
            ..Default::default()
        };
        mirror(&drive, &folders, dir.path(), &|| true)?;
        std::fs::remove_file(mirror_root(dir.path()).join("Goodnotes/Physics.pdf"))?;
        mirror(&drive, &folders, dir.path(), &|| true)?;
        assert_eq!(
            copied(dir.path()),
            pairs(&[("Goodnotes/Physics.pdf", "waves")])
        );
        Ok(())
    }

    /// On Windows and Mac "physics.pdf" is the same file as "Physics.pdf".
    #[test]
    fn a_folder_that_is_no_longer_chosen_leaves_nothing_here() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let drive = Fake {
            files: vec![
                ("a", "1", "Essay.pdf", "first"),
                ("a", "in", "Old", "folder"),
                ("in", "2", "Draft.pdf", "draft"),
                ("b", "3", "Essay.pdf", "second"),
            ],
            ..Default::default()
        };
        let sync = |folders: &[DriveFolder]| -> Result<usize> {
            let removed = remove_others(folders, dir.path())?;
            Ok(removed + mirror(&drive, folders, dir.path(), &|| true)?.changed)
        };
        let (a, b) = (folder("a", "English"), folder("b", "English"));
        assert_eq!(sync(&[a.clone(), b.clone()])?, 3);
        // Something the student put there stays.
        let own = mirror_root(dir.path()).join("English/Old/mine.txt");
        std::fs::write(&own, "mine")?;
        assert_eq!(sync(std::slice::from_ref(&b))?, 4);
        assert!(own.exists());
        assert_eq!(
            copied(dir.path()),
            pairs(&[
                ("English/Essay.pdf", "second"),
                ("English/Old/mine.txt", "mine")
            ])
        );
        std::fs::remove_dir_all(mirror_root(dir.path()).join("English/Old"))?;
        assert_eq!(sync(&[b, a.clone()])?, 2);
        // The first one goes, and the name is free for the other.
        assert_eq!(sync(std::slice::from_ref(&a))?, 1);
        assert_eq!(
            copied(dir.path()),
            pairs(&[
                ("English/Essay.pdf", "first"),
                ("English/Old/Draft.pdf", "draft")
            ])
        );
        assert_eq!(sync(&[a])?, 0);
        assert_eq!(remove_others(&[], dir.path())?, 2);
        assert!(copied(dir.path()).is_empty());
        Ok(())
    }

    #[test]
    fn stops_when_the_folders_change() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("g", "Goodnotes")];
        let drive = Fake {
            files: vec![("g", "1", "A.pdf", "a"), ("g", "2", "B.pdf", "b")],
            ..Default::default()
        };
        let asked = std::cell::Cell::new(0);
        let once = || asked.replace(asked.get() + 1) < 2;
        assert_eq!(mirror(&drive, &folders, dir.path(), &once)?.changed, 1);
        assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 1);
        assert_eq!(copied(dir.path()).len(), 2);
        Ok(())
    }

    #[test]
    fn a_note_with_new_capitals_is_not_deleted() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("g", "Goodnotes")];
        let mut drive = Fake {
            files: vec![("g", "1", "physics.pdf", "waves")],
            ..Default::default()
        };
        mirror(&drive, &folders, dir.path(), &|| true)?;
        drive.files[0].2 = "Physics.pdf";
        for _ in 0..2 {
            assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 0);
            assert_eq!(
                copied(dir.path()),
                pairs(&[("Goodnotes/Physics.pdf", "waves")])
            );
        }
        Ok(())
    }

    /// Before, both folders were copied into one.
    #[test]
    fn cleans_up_after_folders_that_shared_one() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let shared = mirror_root(dir.path()).join("Goodnotes");
        std::fs::create_dir_all(&shared)?;
        for name in ["Maths.pdf", "Physics.pdf"] {
            std::fs::write(shared.join(name), "sums")?;
        }
        std::fs::write(
            dir.path().join("drive-state.json"),
            r#"{"a":{"Physics.pdf":"sums"},"b":{"Physics.pdf":"old","Maths.pdf":"sums"}}"#,
        )?;
        let drive = Fake {
            files: vec![
                ("a", "1", "Physics.pdf", "sums"),
                ("b", "2", "Physics.pdf", "old"),
                ("b", "3", "Maths.pdf", "sums"),
            ],
            ..Default::default()
        };
        let folders = [folder("a", "Goodnotes"), folder("b", "Goodnotes")];
        mirror(&drive, &folders, dir.path(), &|| true)?;
        assert_eq!(
            copied(dir.path()),
            pairs(&[
                ("Goodnotes (2)/Maths.pdf", "sums"),
                ("Goodnotes (2)/Physics.pdf", "old"),
                ("Goodnotes/Physics.pdf", "sums"),
            ])
        );
        Ok(())
    }

    #[test]
    fn a_failed_download_keeps_the_old_copy_until_the_next_try() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("g", "Goodnotes")];
        let mut drive = Fake {
            files: vec![("g", "1", "Physics.pdf", "waves")],
            ..Default::default()
        };
        mirror(&drive, &folders, dir.path(), &|| true)?;
        drive.files[0].3 = "waves and light";
        drive.broken = "1";
        mirror(&drive, &folders, dir.path(), &|| true)?;
        assert_eq!(copied(dir.path())[0].1, "waves");
        // Deleted in Drive before the new version arrived: the old copy goes too.
        drive.files.clear();
        mirror(&drive, &folders, dir.path(), &|| true)?;
        assert_eq!(copied(dir.path()), pairs(&[]));
        Ok(())
    }

    #[test]
    fn a_folder_that_is_gone_does_not_hold_up_the_others() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("b", "Biology"), folder("g", "Goodnotes")];
        let mut drive = Fake {
            files: vec![("b", "1", "Cells.pdf", "cells")],
            ..Default::default()
        };
        mirror(&drive, &folders, dir.path(), &|| true)?;
        // The teacher stopped sharing Biology.
        drive.files.push(("g", "2", "Physics.pdf", "waves"));
        drive.refused = vec![("b", 404)];
        let synced = mirror(&drive, &folders, dir.path(), &|| true)?;
        assert_eq!((synced.changed, synced.gone), (1, vec!["b".to_string()]));
        let both = pairs(&[
            ("Biology/Cells.pdf", "cells"),
            ("Goodnotes/Physics.pdf", "waves"),
        ]);
        assert_eq!(copied(dir.path()), both);
        // It's shared again.
        drive.refused.clear();
        assert_eq!(
            mirror(&drive, &folders, dir.path(), &|| true)?,
            Synced::default()
        );
        assert_eq!(copied(dir.path()), both);
        Ok(())
    }

    /// Google doesn't always say 404: for some folders it lists nothing.
    #[test]
    fn a_folder_that_is_gone_is_not_an_empty_one() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("b", "Biology")];
        let mut drive = Fake {
            files: vec![("b", "1", "Cells.pdf", "cells")],
            ..Default::default()
        };
        mirror(&drive, &folders, dir.path(), &|| true)?;
        drive.files.clear();
        drive.gone = vec!["b"];
        let synced = mirror(&drive, &folders, dir.path(), &|| true)?;
        assert_eq!((synced.changed, synced.gone), (0, vec!["b".to_string()]));
        assert_eq!(copied(dir.path()), pairs(&[("Biology/Cells.pdf", "cells")]));
        // The folder is there, and somebody took the notes out of it.
        drive.gone.clear();
        assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 1);
        assert_eq!(copied(dir.path()), pairs(&[]));
        Ok(())
    }

    #[test]
    fn asks_google_whether_a_folder_is_there() -> Result<()> {
        let ask = |status: &str, body: &str| -> Result<Result<()>> {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let url = format!("http://{}/files", listener.local_addr()?);
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let google = std::thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                let mut lines = BufReader::new(&stream).lines().map_while(|l| l.ok());
                let first = lines.next().unwrap();
                lines.find(|l| l.is_empty());
                (&stream).write_all(reply.as_bytes()).unwrap();
                first
            });
            let result = find(&url, "key", "b").map(|_| ());
            let asked = google.join().unwrap();
            assert!(
                asked.starts_with("GET /files/b?fields=trashed%2C"),
                "{asked}"
            );
            Ok(result)
        };
        let body = |trashed: bool| {
            format!(
                r#"{{"trashed": {trashed}, "id": "b", "name": "B", "mimeType": "{FOLDER_MIME}"}}"#
            )
        };
        assert!(ask("200 OK", &body(false))?.is_ok());
        assert!(is_gone(&ask("200 OK", &body(true))?.unwrap_err()));
        assert!(is_gone(&ask("404 Not Found", "{}")?.unwrap_err()));
        assert!(!is_gone(&ask("503 Unavailable", "{}")?.unwrap_err()));
        assert!(is_gone(&ask("403 Forbidden", "{}")?.unwrap_err()));
        let too_often = r#"{"error": {"errors": [{"reason": "userRateLimitExceeded"}]}}"#;
        assert!(!is_gone(&ask("403 Forbidden", too_often)?.unwrap_err()));
        Ok(())
    }

    #[test]
    fn a_folder_that_fails_does_not_make_the_others_start_over() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("g", "Goodnotes"), folder("b", "Biology")];
        let drive = Fake {
            files: vec![("g", "1", "Physics.pdf", "waves")],
            refused: vec![("b", 503)],
            ..Default::default()
        };
        for _ in 0..3 {
            assert!(mirror(&drive, &folders, dir.path(), &|| true).is_err());
        }
        assert_eq!(*drive.downloaded.borrow(), ["1"]);
        Ok(())
    }

    /// Two folders with one name used to share a folder here, and what is left of that is cleaned up.
    #[test]
    fn cleaning_up_spares_the_notes_of_a_folder_that_is_gone() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("a", "Notes"), folder("b", "Notes")];
        let mut drive = Fake {
            files: vec![("a", "1", "Cells.pdf", "a"), ("b", "2", "Cells.pdf", "b")],
            ..Default::default()
        };
        mirror(&drive, &folders, dir.path(), &|| true)?;
        drive.refused = vec![("a", 404)];
        mirror(&drive, &folders, dir.path(), &|| true)?;
        let both = [("Notes (2)/Cells.pdf", "b"), ("Notes/Cells.pdf", "a")];
        assert_eq!(copied(dir.path()), pairs(&both));
        Ok(())
    }

    #[test]
    fn asks_for_a_new_key_before_the_old_one_ends() -> Result<()> {
        let asked = std::cell::Cell::new(0);
        let mut token = Token::new(|| {
            asked.set(asked.get() + 1);
            Ok(format!("key {}", asked.get()))
        })?;
        assert_eq!(
            (token.get()?, token.get()?),
            ("key 1".into(), "key 1".into())
        );
        token.lasts = Duration::ZERO;
        assert_eq!(token.get()?, "key 2");
        Ok(())
    }

    #[test]
    fn odd_names_become_notes_inside_the_folder() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let drive = Fake {
            files: vec![
                ("g", "1", "Physics week 1.2", "waves"),
                ("g", "up", "..", "folder"),
                ("up", "2", "Maths.pdf ", "sums"),
            ],
            ..Default::default()
        };
        mirror(&drive, &[folder("g", "Goodnotes")], dir.path(), &|| true)?;
        assert_eq!(
            copied(dir.path()),
            pairs(&[
                ("Goodnotes/Physics week 1.2.pdf", "waves"),
                ("Goodnotes/_/Maths.pdf", "sums"),
            ])
        );
        Ok(())
    }

    #[test]
    fn google_docs_come_as_files_eru_can_read() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("g", "School")];
        let id = |kind: &str| -> &'static str { format!("{GOOGLE_MIME}{kind}").leak() };
        let mut drive = Fake {
            files: vec![
                ("g", id("document"), "Essay 1.2", "words"),
                ("g", id("presentation"), "Cells.pptx", "slides"),
                // These have nothing to download, whatever they are called.
                ("g", id("spreadsheet"), "Marks", "numbers"),
                ("g", id("shortcut"), "Physics.pdf", "elsewhere"),
            ],
            broken: "too big",
            ..Default::default()
        };
        // Google can't make these files. eru asks once, until they change.
        for _ in 0..2 {
            assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 0);
            assert_eq!(drive.downloaded.borrow().len(), 2);
        }
        drive.broken = "";
        drive.files[0].3 = "fewer words";
        drive.files[1].3 = "fewer slides";
        assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 2);
        assert_eq!(
            copied(dir.path()),
            pairs(&[
                ("School/Cells.pptx", "fewer slides"),
                ("School/Essay 1.2.docx", "fewer words"),
            ])
        );
        assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 0);
        Ok(())
    }

    #[test]
    fn brings_the_notes_that_shortcuts_lead_to() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folders = [folder("g", "School"), folder("h", "Labs")];
        let mut drive = Fake {
            files: vec![
                ("g", "s1", "Biology 1.2", "to:bio"),
                ("g", "s2", "Week 1", "to:w1"),
                // The note itself is here too, and keeps its name.
                ("g", "s3", "Same note", "to:own"),
                ("g", "own", "Own.pdf", "mine"),
                // Leads to something that is gone, and to a folder that comes by itself.
                ("g", "s4", "Old", "to:old"),
                ("g", "s5", "Labs", "to:h"),
                ("h", "l", "Lab.pdf", "lab"),
                ("teacher", "bio", "BIO 110 (shared)", "folder"),
                ("bio", "c", "Cells.pdf", "cells"),
                // Back to where it is.
                ("bio", "s6", "Around", "to:bio"),
                ("bio", "s7", "Up", "to:g"),
                ("bio", "s8", "Renamed.pdf", "to:x"),
                ("teacher", "x", "X.pdf", "x"),
                ("teacher", "w1", "Lecture.pdf", "first week"),
            ],
            gone: vec!["old"],
            ..Default::default()
        };
        assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 5);
        let mut there = vec![
            ("Labs/Lab.pdf", "lab"),
            ("School/Biology 1.2/Cells.pdf", "cells"),
            ("School/Biology 1.2/Renamed.pdf", "x"),
            ("School/Lecture.pdf", "first week"),
            ("School/Own.pdf", "mine"),
        ];
        assert_eq!(copied(dir.path()), pairs(&there));
        assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 0);
        // The note behind a shortcut changes, although the shortcut doesn't.
        drive.files[13].3 = "first week, more";
        assert_eq!(mirror(&drive, &folders, dir.path(), &|| true)?.changed, 1);
        there[3].1 = "first week, more";
        assert_eq!(copied(dir.path()), pairs(&there));
        // Google doesn't answer: that is no reason to remove anything.
        drive.refused = vec![("bio", 503)];
        assert!(mirror(&drive, &folders, dir.path(), &|| true).is_err());
        assert_eq!(copied(dir.path()), pairs(&there));
        Ok(())
    }

    #[test]
    fn reads_what_google_says_about_a_shortcut() -> Result<()> {
        let list: FileList = serde_json::from_str(
            r#"{"files": [{"id": "1", "name": "Cells", "mimeType": "application/vnd.google-apps.shortcut",
                "shortcutDetails": {"targetId": "2"}}, {"id": "3", "name": "a.pdf", "mimeType": "application/pdf"}]}"#,
        )?;
        let target = |f: &RemoteFile| f.shortcut_details.as_ref().map(|s| s.target_id.clone());
        assert_eq!(target(&list.files[0]).as_deref(), Some("2"));
        assert_eq!(target(&list.files[1]), None);
        Ok(())
    }

    #[test]
    fn asks_google_for_the_right_thing() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dest = dir.path().join("a.docx");
        let ask = |mime: &str, status: &str, body: &str| -> Result<(String, Result<()>)> {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let url = format!("http://{}/files", listener.local_addr()?);
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let google = std::thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                let mut lines = BufReader::new(&stream).lines().map_while(|l| l.ok());
                let first = lines.next().unwrap();
                lines.find(|l| l.is_empty());
                (&stream).write_all(reply.as_bytes()).unwrap();
                first
            });
            let mut file = file("1", "");
            file.mime_type = mime.into();
            let result = download(&url, "key", &file, &dest);
            Ok((google.join().unwrap(), result))
        };
        let (asked, result) = ask("application/pdf", "200 OK", "a pdf")?;
        assert!(asked.starts_with("GET /files/1?alt=media "), "{asked}");
        result?;
        assert_eq!(std::fs::read_to_string(&dest)?, "a pdf");
        let doc = format!("{GOOGLE_MIME}document");
        let (asked, result) = ask(&doc, "200 OK", "a document")?;
        assert!(asked.starts_with("GET /files/1/export?mimeType=application"));
        assert!(asked.contains("wordprocessingml.document "), "{asked}");
        result?;
        assert_eq!(std::fs::read_to_string(&dest)?, "a document");
        let too_big = r#"{"error": {"errors": [{"reason": "exportSizeLimitExceeded"}]}}"#;
        assert!(
            ask(&doc, "403 Forbidden", too_big)?
                .1
                .unwrap_err()
                .is::<TooBig>()
        );
        let other = ask(&doc, "401 Unauthorized", "{}")?.1.unwrap_err();
        assert!(is_signed_out(&other));
        assert_eq!(std::fs::read_to_string(&dest)?, "a document");
        Ok(())
    }

    #[test]
    fn downloads_every_kind_of_file_that_eru_reads() {
        for name in [
            "a.PDF", "a.md", "a.canvas", "a.docx", "a.pptx", "a.odt", "a.ODP",
        ] {
            assert!(has_note_ending(name), "{name}");
            assert!(crate::ingest::is_supported(Path::new(name)), "{name}");
        }
        for name in ["~$a.docx", "~$a.odt", "a.xlsx", "a.png", "canvas"] {
            assert!(!has_note_ending(name), "{name}");
        }
    }
}
