//! What the two models inside eru share: llama.cpp itself, and downloading model files.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use llama_cpp_2::LogOptions;
use llama_cpp_2::llama_backend::LlamaBackend;

pub fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("models")
}

/// llama.cpp can only be started once per process.
pub fn backend() -> Result<&'static LlamaBackend> {
    static BACKEND: OnceLock<std::result::Result<LlamaBackend, String>> = OnceLock::new();
    BACKEND
        .get_or_init(|| {
            // Through tracing, where eru's filter hides them: `void_logs` misses the vision part,
            // which prints hundreds of lines.
            llama_cpp_2::send_logs_to_tracing(LogOptions::default());
            LlamaBackend::init().map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| anyhow!("{e}"))
}

/// Download `names` from `repo` into the models folder, reporting (bytes done, bytes total).
pub fn download(
    data_dir: &Path,
    repo: &str,
    names: &[&str],
    progress: &dyn Fn(u64, u64),
) -> Result<()> {
    let dir = models_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build()
        .into();
    // Ask for both sizes first so the progress bar covers the whole download.
    let mut sizes = vec![];
    for name in names {
        let resp = agent
            .head(format!("{repo}/{name}"))
            .call()
            .with_context(|| format!("could not reach the model server for {name}"))?;
        let len = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        sizes.push(len);
    }
    let total: u64 = sizes.iter().sum();
    let mut done = 0u64;
    for name in names {
        let dest = dir.join(name);
        if dest.is_file() {
            done += std::fs::metadata(&dest)?.len();
            progress(done, total);
            continue;
        }
        let before = done;
        fetch(
            &agent,
            &format!("{repo}/{name}"),
            &dir.join(format!("{name}.part")),
            &dest,
            &|n| progress(before + n, total),
        )
        .with_context(|| format!("download of {name} failed"))?;
        done += std::fs::metadata(&dest)?.len();
    }
    Ok(())
}

/// How many times in a row a download may break off without getting any further.
const TRIES: u32 = 5;

/// Download `url` to `dest` by way of `part`. A dropped connection continues where it stopped,
/// and so does a later call, because `part` stays on disk.
fn fetch(
    agent: &ureq::Agent,
    url: &str,
    part: &Path,
    dest: &Path,
    progress: &dyn Fn(u64),
) -> Result<()> {
    let mut failed = 0;
    loop {
        let before = std::fs::metadata(part).map_or(0, |m| m.len());
        match fetch_rest(agent, url, part, before, progress) {
            Ok(()) => return Ok(std::fs::rename(part, dest)?),
            Err(e) => {
                let got_further = std::fs::metadata(part).map_or(0, |m| m.len()) > before;
                failed = if got_further { 1 } else { failed + 1 };
                if failed >= TRIES {
                    return Err(e);
                }
                std::thread::sleep(Duration::from_secs(1 << failed.min(4)));
            }
        }
    }
}

fn fetch_rest(
    agent: &ureq::Agent,
    url: &str,
    part: &Path,
    have: u64,
    progress: &dyn Fn(u64),
) -> Result<()> {
    let mut request = agent.get(url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let mut resp = match request.call() {
        // Nothing is left to send, or the file on the server changed: start over.
        Err(ureq::Error::StatusCode(416)) => {
            std::fs::remove_file(part)?;
            bail!("the partial download didn't fit the file");
        }
        r => r?,
    };
    let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok());
    // A server that ignores the range sends the whole file again.
    let resumed = resp.status().as_u16() == 206;
    let mut done = if resumed { have } else { 0 };
    let total = if resumed {
        header("content-range").and_then(|v| v.rsplit('/').next()?.parse().ok())
    } else {
        header("content-length").and_then(|v| v.parse::<u64>().ok())
    };
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(part)?;
    file.set_len(done)?;
    std::io::Seek::seek(&mut file, std::io::SeekFrom::End(0))?;
    let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
    let mut buf = vec![0u8; 1 << 20];
    let mut last = Instant::now();
    loop {
        let n = std::io::Read::read(&mut reader, &mut buf)?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut file, &buf[..n])?;
        done += n as u64;
        if last.elapsed() > Duration::from_millis(250) {
            progress(done);
            last = Instant::now();
        }
    }
    file.sync_all()?;
    if total.is_some_and(|t| t != done) {
        bail!("the connection closed early");
    }
    progress(done);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// A server whose first connection breaks off halfway. Returns its address and the
    /// "Range" header of each request.
    fn flaky_server(content: Vec<u8>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut ranges = vec![];
            for turn in 0..2 {
                let (mut s, _) = listener.accept().unwrap();
                let mut request = String::new();
                while !request.ends_with("\r\n\r\n") {
                    let mut byte = [0];
                    s.read_exact(&mut byte).unwrap();
                    request.push(byte[0] as char);
                }
                let range = request
                    .lines()
                    .find_map(|l| l.to_lowercase().strip_prefix("range: ").map(str::to_string))
                    .unwrap_or_default();
                let len = content.len();
                if turn == 0 {
                    write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n\r\n").unwrap();
                    s.write_all(&content[..len / 2]).unwrap();
                } else {
                    let from: usize = range[6..range.len() - 1].parse().unwrap();
                    write!(
                        s,
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{len}\r\n\r\n",
                        len - from,
                        len - 1
                    )
                    .unwrap();
                    s.write_all(&content[from..]).unwrap();
                }
                ranges.push(range);
            }
            ranges
        });
        (url, server)
    }

    #[test]
    fn continues_a_broken_download() -> Result<()> {
        let content: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        let (url, server) = flaky_server(content.clone());
        let dir = tempfile::tempdir()?;
        let (part, dest) = (dir.path().join("m.part"), dir.path().join("m"));
        let agent = ureq::Agent::config_builder().proxy(None).build().into();
        fetch(&agent, &url, &part, &dest, &|_| {})?;
        assert!(std::fs::read(&dest)? == content);
        assert!(!part.exists());
        assert_eq!(server.join().unwrap(), ["", "bytes=1500000-"]);
        Ok(())
    }
}
