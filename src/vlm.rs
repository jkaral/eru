//! The built-in handwriting reader: a small vision model (Qwen3-VL 2B) run inside eru with
//! llama.cpp. No Ollama or other install: eru downloads the model once (about 1.9 GB).

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::mtmd::{
    MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText, mtmd_default_marker,
};
use llama_cpp_2::sampling::LlamaSampler;

use crate::{llama, prep};

/// A model that can read page pictures.
pub struct Model {
    /// Where its files come from.
    repo: &'static str,
    file: &'static str,
    projector: &'static str,
    /// What goes before and after the picture and the question.
    template: [&'static str; 2],
    loaded: OnceLock<std::result::Result<Loaded, String>>,
}

/// The reader eru uses (Apache-2.0, published by the Qwen team).
pub static QWEN: Model = Model {
    repo: "https://huggingface.co/Qwen/Qwen3-VL-2B-Instruct-GGUF/resolve/main",
    file: "Qwen3VL-2B-Instruct-Q4_K_M.gguf",
    projector: "mmproj-Qwen3VL-2B-Instruct-F16.gguf",
    template: ["<|im_start|>user\n", "<|im_end|>\n<|im_start|>assistant\n"],
    loaded: OnceLock::new(),
};

/// Only for `eru reader test --model glm-ocr`, to compare (MIT, by Z.ai, 1.4 GB). It answers
/// fixed questions, and doesn't describe diagrams.
pub static GLM_OCR: Model = Model {
    repo: "https://huggingface.co/ggml-org/GLM-OCR-GGUF/resolve/main",
    file: "GLM-OCR-Q8_0.gguf",
    projector: "mmproj-GLM-OCR-Q8_0.gguf",
    template: ["[gMASK]<sop><|user|>\n", "<|assistant|>\n"],
    loaded: OnceLock::new(),
};
pub const GLM_OCR_PROMPT: &str = "Text Recognition:";

/// The longest transcription of one page, in tokens.
const MAX_OUTPUT: usize = 1500;
/// Caps how many tokens one page image becomes. `prep` normally sends well under this.
const IMAGE_MAX_TOKENS: i32 = 1280;

impl Model {
    fn files(&self, data_dir: &Path) -> (PathBuf, PathBuf) {
        let dir = llama::models_dir(data_dir);
        (dir.join(self.file), dir.join(self.projector))
    }

    /// Download what's missing, reporting (bytes done, bytes total).
    pub fn download(&self, data_dir: &Path, progress: &dyn Fn(u64, u64)) -> Result<()> {
        llama::download(data_dir, self.repo, &[self.file, self.projector], progress)
    }

    pub fn is_installed(&self, data_dir: &Path) -> bool {
        let (m, p) = self.files(data_dir);
        m.is_file() && p.is_file()
    }
}

/// Has the model been downloaded?
pub fn is_installed(data_dir: &Path) -> bool {
    QWEN.is_installed(data_dir)
}

/// Download the model files, reporting (bytes done, bytes total).
pub fn download(data_dir: &Path, progress: &dyn Fn(u64, u64)) -> Result<()> {
    QWEN.download(data_dir, progress)
}

struct Loaded {
    model: LlamaModel,
    mtmd: Mutex<MtmdContext>,
}

/// One thread per physical core: the model keeps each core's math units busy, so a second
/// thread on the same core only gets in the way. `ERU_READER_THREADS` overrides it.
fn threads() -> i32 {
    std::env::var("ERU_READER_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| num_cpus::get_physical().min(16) as i32)
        .max(1)
}

fn load(which: &'static Model, data_dir: &Path) -> Result<&'static Loaded> {
    let loaded = which.loaded.get_or_init(|| {
        (|| -> Result<Loaded> {
            let (model_path, projector_path) = which.files(data_dir);
            if !model_path.is_file() || !projector_path.is_file() {
                bail!("the handwriting model isn't downloaded yet");
            }
            let model = LlamaModel::load_from_file(
                llama::backend()?,
                &model_path,
                &LlamaModelParams::default(),
            )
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
pub fn read(
    which: &'static Model,
    data_dir: &Path,
    png: &[u8],
    prompt: &str,
) -> Result<(String, Stats)> {
    let mut stats = Stats {
        threads: threads(),
        ..Default::default()
    };
    let Some(image) = prep::prepare(png).context("could not open page image")? else {
        return Ok((String::new(), stats));
    };
    let started = Instant::now();
    let l = load(which, data_dir)?;
    stats.load = started.elapsed();
    let mut mtmd = l.mtmd.lock().map_err(|_| anyhow!("reader is busy"))?;
    let ctx_params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(8192))
        .with_n_batch(2048)
        .with_n_threads(stats.threads)
        .with_n_threads_batch(stats.threads);
    let mut ctx = l
        .model
        .new_context(llama::backend()?, ctx_params)
        .map_err(|e| anyhow!("{e}"))?;

    let bitmap = MtmdBitmap::from_image_data(image.width as u32, image.height as u32, &image.data)
        .map_err(|e| anyhow!("could not open page image: {e}"))?;
    let [before, after] = which.template;
    let text = format!("{before}{}{prompt}{after}", mtmd_default_marker());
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
