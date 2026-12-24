//! The built-in handwriting reader: a small vision model (Qwen3-VL 2B) run inside eru with
//! llama.cpp. No Ollama or other install: eru downloads the model once (about 1.9 GB).

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::mtmd::{
    MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText, mtmd_default_marker,
};
use llama_cpp_2::sampling::LlamaSampler;

/// Where the model files come from (Apache-2.0, published by the Qwen team).
const REPO: &str = "https://huggingface.co/Qwen/Qwen3-VL-2B-Instruct-GGUF/resolve/main";
const MODEL_FILE: &str = "Qwen3VL-2B-Instruct-Q4_K_M.gguf";
const PROJECTOR_FILE: &str = "mmproj-Qwen3VL-2B-Instruct-F16.gguf";
/// The longest transcription of one page, in tokens.
const MAX_OUTPUT: usize = 1500;
/// Caps how many tokens one page image becomes: keeps reading fast on laptops.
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
        let part = dir.join(format!("{name}.part"));
        let mut resp = agent
            .get(format!("{REPO}/{name}"))
            .call()
            .with_context(|| format!("download of {name} failed"))?;
        let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
        let mut file = std::fs::File::create(&part)?;
        let mut buf = vec![0u8; 1 << 20];
        let mut last = std::time::Instant::now();
        loop {
            let n = std::io::Read::read(&mut reader, &mut buf)?;
            if n == 0 {
                break;
            }
            std::io::Write::write_all(&mut file, &buf[..n])?;
            done += n as u64;
            if last.elapsed() > Duration::from_millis(250) {
                progress(done, total);
                last = std::time::Instant::now();
            }
        }
        file.sync_all()?;
        drop(file);
        std::fs::rename(&part, &dest)?;
        progress(done, total);
    }
    Ok(())
}

struct Loaded {
    backend: LlamaBackend,
    model: LlamaModel,
    mtmd: Mutex<MtmdContext>,
}

static LOADED: OnceLock<std::result::Result<Loaded, String>> = OnceLock::new();

fn threads() -> i32 {
    std::thread::available_parallelism()
        .map(|n| n.get() as i32)
        .unwrap_or(4)
        .clamp(1, 16)
}

fn load(data_dir: &Path) -> Result<&'static Loaded> {
    let loaded = LOADED.get_or_init(|| {
        (|| -> Result<Loaded> {
            let (model_path, projector_path) = files(data_dir);
            if !model_path.is_file() || !projector_path.is_file() {
                bail!("the handwriting model isn't downloaded yet");
            }
            let mut backend = LlamaBackend::init()?;
            backend.void_logs();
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

/// Transcribe one page image (PNG bytes).
pub fn read(data_dir: &Path, png: &[u8], prompt: &str) -> Result<String> {
    let l = load(data_dir)?;
    let mut mtmd = l.mtmd.lock().map_err(|_| anyhow!("reader is busy"))?;
    let ctx_params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(8192))
        .with_n_batch(2048)
        .with_n_threads(threads())
        .with_n_threads_batch(threads());
    let mut ctx = l
        .model
        .new_context(&l.backend, ctx_params)
        .map_err(|e| anyhow!("{e}"))?;

    let bitmap = MtmdBitmap::from_buffer(&mtmd, png, false)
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
    let mut n_past = chunks
        .eval_chunks(&mut mtmd, &mut ctx, 0, 0, 2048, true)
        .map_err(|e| anyhow!("{e}"))?;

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
        out.extend(vocab.token_to_piece(token, false, None));
        batch.clear();
        batch.add(token, n_past, &[0], true)?;
        ctx.decode(&mut batch).map_err(|e| anyhow!("{e}"))?;
        n_past += 1;
    }
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}
