//! The built-in handwriting reader: a small vision model (Qwen3-VL 2B) run inside eru with
//! llama.cpp. No Ollama or other install: eru downloads the model once (about 1.9 GB).

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use llama_cpp_2::LogOptions;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::mtmd::{
    MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText, mtmd_default_marker,
};
use llama_cpp_2::sampling::LlamaSampler;

use crate::prep;

/// Where the model files come from (Apache-2.0, published by the Qwen team).
const REPO: &str = "https://huggingface.co/Qwen/Qwen3-VL-2B-Instruct-GGUF/resolve/main";
const MODEL_FILE: &str = "Qwen3VL-2B-Instruct-Q4_K_M.gguf";
const PROJECTOR_FILE: &str = "mmproj-Qwen3VL-2B-Instruct-F16.gguf";
/// The longest transcription of one page, in tokens.
const MAX_OUTPUT: usize = 1500;
/// Caps how many tokens one page image becomes. `prep` normally sends well under this.
const IMAGE_MAX_TOKENS: i32 = 1280;

pub fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("models")
}

fn files(data_dir: &Path) -> (PathBuf, PathBuf) {
    let dir = models_dir(data_dir);
    (dir.join(MODEL_FILE), dir.join(PROJECTOR_FILE))
}

/// Has the model been downloaded?
pub fn is_installed(data_dir: &Path) -> bool {
    let (m, p) = files(data_dir);
    m.is_file() && p.is_file()
}

/// Download the model files, reporting (bytes done, bytes total).
pub fn download(data_dir: &Path, progress: &dyn Fn(u64, u64)) -> Result<()> {
    let dir = models_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build()
        .into();
    // Ask for both sizes first so the progress bar covers the whole download.
    let mut sizes = vec![];
    for name in [MODEL_FILE, PROJECTOR_FILE] {
        let resp = agent
            .head(format!("{REPO}/{name}"))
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
    for name in [MODEL_FILE, PROJECTOR_FILE] {
        let dest = dir.join(name);
        if dest.is_file() {
            done += std::fs::metadata(&dest)?.len();
            progress(done, total);
            continue;
        }
        let before = done;
        fetch(
            &agent,
            &format!("{REPO}/{name}"),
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

struct Loaded {
    backend: LlamaBackend,
    model: LlamaModel,
    mtmd: Mutex<MtmdContext>,
}

static LOADED: OnceLock<std::result::Result<Loaded, String>> = OnceLock::new();

/// One thread per physical core: the model keeps each core's math units busy, so a second
/// thread on the same core only gets in the way. `ERU_READER_THREADS` overrides it.
fn threads() -> i32 {
    std::env::var("ERU_READER_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| num_cpus::get_physical().min(16) as i32)
        .max(1)
}

fn load(data_dir: &Path) -> Result<&'static Loaded> {
    let loaded = LOADED.get_or_init(|| {
        (|| -> Result<Loaded> {
            let (model_path, projector_path) = files(data_dir);
            if !model_path.is_file() || !projector_path.is_file() {
                bail!("the handwriting model isn't downloaded yet");
            }
            // Through tracing, where eru's filter hides them: `void_logs` misses the vision part,
            // which prints hundreds of lines.
            llama_cpp_2::send_logs_to_tracing(LogOptions::default());
            let backend = LlamaBackend::init()?;
            let model =
                LlamaModel::load_from_file(&backend, &model_path, &LlamaModelParams::default())
                    .map_err(|e| anyhow!("could not load the handwriting model: {e}"))?;
            let params = MtmdContextParams {
                use_gpu: false,
                print_timings: false,
                n_threads: threads(),
                media_marker: std::ffi::CString::new(mtmd_default_marker())?,
                image_min_tokens: -1,
                image_max_tokens: IMAGE_MAX_TOKENS,
            };
            let mtmd =
                MtmdContext::init_from_file(&projector_path.to_string_lossy(), &model, &params)
                    .map_err(|e| anyhow!("could not load the vision part of the model: {e}"))?;
            Ok(Loaded {
                backend,
                model,
                mtmd: Mutex::new(mtmd),
            })
        })()
        .map_err(|e| e.to_string())
    });
    loaded.as_ref().map_err(|e| anyhow!("{e}"))
}

/// How long one page took, for `eru reader test`.
#[derive(Debug, Default)]
pub struct Stats {
    pub threads: i32,
    pub load: Duration,
    /// Tokens the model had to look at (nearly all of them are the image).
    pub input_tokens: usize,
    pub looking: Duration,
    pub output_tokens: usize,
    pub writing: Duration,
}

/// Transcribe one page image (PNG bytes). Blank pages give an empty text.
pub fn read(data_dir: &Path, png: &[u8], prompt: &str) -> Result<(String, Stats)> {
    let mut stats = Stats {
        threads: threads(),
        ..Default::default()
    };
    let Some(image) = prep::prepare(png).context("could not open page image")? else {
        return Ok((String::new(), stats));
    };
    let started = Instant::now();
    let l = load(data_dir)?;
    stats.load = started.elapsed();
    let mut mtmd = l.mtmd.lock().map_err(|_| anyhow!("reader is busy"))?;
    let ctx_params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(8192))
        .with_n_batch(2048)
        .with_n_threads(stats.threads)
        .with_n_threads_batch(stats.threads);
    let mut ctx = l
        .model
        .new_context(&l.backend, ctx_params)
        .map_err(|e| anyhow!("{e}"))?;

    let bitmap = MtmdBitmap::from_image_data(image.width as u32, image.height as u32, &image.data)
        .map_err(|e| anyhow!("could not open page image: {e}"))?;
    let text = format!(
        "<|im_start|>user\n{}{prompt}<|im_end|>\n<|im_start|>assistant\n",
        mtmd_default_marker()
    );
    let chunks = mtmd
        .tokenize(
            MtmdInputText {
                text,
                add_special: true,
                parse_special: true,
            },
            &[&bitmap],
        )
        .map_err(|e| anyhow!("{e}"))?;
    stats.input_tokens = chunks.total_tokens();
    let started = Instant::now();
    let mut n_past = chunks
        .eval_chunks(&mut mtmd, &mut ctx, 0, 0, 2048, true)
        .map_err(|e| anyhow!("{e}"))?;

    stats.looking = started.elapsed();

    let started = Instant::now();
    let vocab = l.model.vocab();
    let mut sampler = LlamaSampler::greedy();
    let mut batch = LlamaBatch::new(1, 1);
    let mut out = vec![];
    #[allow(clippy::explicit_counter_loop)]
    for _ in 0..MAX_OUTPUT {
        let token = sampler.sample(&ctx, -1);
        if vocab.is_eog(token) {
            break;
        }
        let piece = vocab.token_to_piece(token, false, None);
        stats.output_tokens += 1;
        let line_done = piece.contains(&b'\n');
        out.extend(piece);
        if line_done && let Some(i) = prep::repeat_start(&String::from_utf8_lossy(&out)) {
            // Only whole lines are compared, so `out` is valid text here and `i` fits it.
            out.truncate(i);
            break;
        }
        batch.clear();
        batch.add(token, n_past, &[0], true)?;
        ctx.decode(&mut batch).map_err(|e| anyhow!("{e}"))?;
        n_past += 1;
    }
    stats.writing = started.elapsed();
    let text = String::from_utf8_lossy(&out);
    Ok((prep::trim_filler(&text).to_string(), stats))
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
