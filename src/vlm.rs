//! The built-in handwriting reader: a small vision model (LightOnOCR-3 0.8B) run inside eru
//! with llama.cpp. No Ollama or other install: eru downloads the model once (about 1 GB).

use std::num::NonZeroU32;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::context::session::LlamaStateSeqFlags;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::mtmd::{
    MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText, mtmd_default_marker,
};
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;

use crate::balance::{self, Doubt};
use crate::{idle, llama, prep, sums};

/// A model that can read page pictures.
pub struct Model {
    /// Where its files come from.
    repo: &'static str,
    file: &'static str,
    projector: &'static str,
    /// What goes before and after the picture and the question.
    template: [&'static str; 2],
    prompt: &'static str,
    size: prep::Size,
    /// Stored with cached results, so switching models reads pages again when they come up.
    /// Raise the number at the end when the prompt or the size changes.
    pub id: &'static str,
    pub name: &'static str,
    /// The model while it is in use. It takes over 1 GB, so `rest` lets go of it.
    loaded: Mutex<Option<Loaded>>,
}

/// The reader eru uses (Apache-2.0, by LightOn). It takes no question, and describes drawings.
/// On five of the owner's pages (Dec 2026) it found more words than Qwen on four and nearly as
/// many on the fifth, with 1.4 GB of memory instead of 3.9. The Q4 file is a little faster, but
/// it got stuck on a maths page.
pub static LIGHTON: Model = Model {
    repo: "https://huggingface.co/prithivMLmods/LightOnOCR-3-0.8B-GGUF/resolve/f611481b26ba00d786491c9681c33d14a21c4835",
    file: "LightOnOCR-3-0.8B.Q8_0.gguf",
    projector: "LightOnOCR-3-0.8B.mmproj-bf16.gguf",
    template: [
        "<|im_start|>user\n",
        "<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n",
    ],
    prompt: "",
    // Its vision part is small, so it can afford a sharper picture. At 864 it misread a lot more.
    size: prep::Size {
        short_side: 1152.0,
        max_tokens: 2400,
    },
    id: "builtin:lightonocr-3-0.8b:2",
    name: "LightOnOCR-3 0.8B",
    loaded: Mutex::new(None),
};

/// The reader until 0.7 (Apache-2.0, by the Qwen team). Whoever downloaded it keeps using it
/// until they download the new one.
pub static QWEN: Model = Model {
    repo: "https://huggingface.co/Qwen/Qwen3-VL-2B-Instruct-GGUF/resolve/main",
    file: "Qwen3VL-2B-Instruct-Q4_K_M.gguf",
    projector: "mmproj-Qwen3VL-2B-Instruct-F16.gguf",
    template: ["<|im_start|>user\n", "<|im_end|>\n<|im_start|>assistant\n"],
    prompt: crate::reader::SMALL_PROMPT,
    size: prep::QWEN_SIZE,
    id: "builtin:qwen3-vl-2b:2",
    name: "Qwen3-VL 2B",
    loaded: Mutex::new(None),
};

/// Only for `eru reader test --model glm-ocr`, to compare (MIT, by Z.ai, 1.4 GB). It answers
/// fixed questions, and doesn't describe diagrams.
pub static GLM_OCR: Model = Model {
    repo: "https://huggingface.co/ggml-org/GLM-OCR-GGUF/resolve/main",
    file: "GLM-OCR-Q8_0.gguf",
    projector: "mmproj-GLM-OCR-Q8_0.gguf",
    template: ["[gMASK]<sop><|user|>\n", "<|assistant|>\n"],
    prompt: "Text Recognition:",
    size: prep::QWEN_SIZE,
    id: "builtin:glm-ocr:1",
    name: "GLM-OCR",
    loaded: Mutex::new(None),
};

/// The longest transcription of one page, in tokens. A full page of chemistry takes 2200.
const MAX_OUTPUT: usize = 3000;
/// Caps how many tokens one page image becomes. `prep` normally sends well under this.
const IMAGE_MAX_TOKENS: i32 = 2600;
/// The most tokens the model takes in one go.
const AT_ONCE: usize = 2048;
/// A word is marked "[?]" when the model gave its pick less than an even chance. On three of the
/// owner's pages of prose that marked 27 of the 59 misread words, and 29 of the 921 right ones.
const UNSURE: f32 = 0.5;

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

/// The model to read with, if one has been downloaded.
pub fn installed(data_dir: &Path) -> Option<&'static Model> {
    [&LIGHTON, &QWEN]
        .into_iter()
        .find(|m| m.is_installed(data_dir))
}

/// Download the model files, reporting (bytes done, bytes total).
pub fn download(data_dir: &Path, progress: &dyn Fn(u64, u64)) -> Result<()> {
    LIGHTON.download(data_dir, progress)
}

struct Loaded {
    // Uses the model, so it has to go first.
    mtmd: MtmdContext,
    model: LlamaModel,
}

/// Give the memory back until the next page.
pub fn rest() {
    for m in [&LIGHTON, &QWEN, &GLM_OCR] {
        // Taken means that a page is being read right now.
        if let Ok(mut loaded) = m.loaded.try_lock() {
            *loaded = None;
        }
    }
}

/// Half the physical cores. The threads wait for each other all the time without letting go of
/// their core, so as soon as another program needs one, everything stops: with a thread on
/// every core, a page that takes 23 seconds wasn't done after 7 minutes. This also keeps the
/// computer usable. `ERU_READER_THREADS` overrides it.
fn threads() -> i32 {
    std::env::var("ERU_READER_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| (num_cpus::get_physical() / 2).min(8) as i32)
        .max(1)
}

fn load(which: &'static Model, data_dir: &Path) -> Result<Loaded> {
    let (model_path, projector_path) = which.files(data_dir);
    if !model_path.is_file() || !projector_path.is_file() {
        bail!("the handwriting model isn't downloaded yet");
    }
    let model =
        LlamaModel::load_from_file(llama::backend()?, &model_path, &LlamaModelParams::default())
            .map_err(|e| anyhow!("could not load the handwriting model: {e}"))?;
    let params = MtmdContextParams {
        use_gpu: false,
        print_timings: false,
        n_threads: threads(),
        media_marker: std::ffi::CString::new(mtmd_default_marker())?,
        image_min_tokens: -1,
        image_max_tokens: IMAGE_MAX_TOKENS,
    };
    let mtmd = MtmdContext::init_from_file(&projector_path.to_string_lossy(), &model, &params)
        .map_err(|e| anyhow!("could not load the vision part of the model: {e}"))?;
    Ok(Loaded { mtmd, model })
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
pub fn read(which: &'static Model, data_dir: &Path, png: &[u8]) -> Result<(String, Stats)> {
    let mut stats = Stats {
        threads: threads(),
        ..Default::default()
    };
    let Some(image) = prep::prepare(png, which.size).context("could not open page image")? else {
        return Ok((String::new(), stats));
    };
    let started = Instant::now();
    let mut loaded = which.loaded.lock().unwrap_or_else(|e| e.into_inner());
    if loaded.is_none() {
        *loaded = Some(load(which, data_dir)?);
    }
    let Some(Loaded { mtmd, model }) = loaded.as_mut() else {
        bail!("the handwriting model isn't loaded");
    };
    stats.load = started.elapsed();
    let ctx_params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(8192))
        .with_n_batch(AT_ONCE as u32)
        .with_n_threads(stats.threads)
        .with_n_threads_batch(stats.threads);
    let mut ctx = model
        .new_context(llama::backend()?, ctx_params)
        .map_err(|e| anyhow!("{e}"))?;

    let bitmap = MtmdBitmap::from_image_data(image.width as u32, image.height as u32, &image.data)
        .map_err(|e| anyhow!("could not open page image: {e}"))?;
    let ([before, after], prompt) = (which.template, which.prompt);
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
        .eval_chunks(mtmd, &mut ctx, 0, 0, AT_ONCE as i32, true)
        .map_err(|e| anyhow!("{e}"))?;

    stats.looking = started.elapsed();

    let started = Instant::now();
    let vocab = model.vocab();
    let mut sampler = LlamaSampler::greedy();
    let mut batch = LlamaBatch::new(AT_ONCE, 1);
    // To step back to. The current model can't undo single tokens, so this is from before the first
    // one, and what stays is told again.
    let start = n_past;
    let blank = if model.is_hybrid() || model.is_recurrent() {
        Some(ctx.state_seq_get(0, LlamaStateSeqFlags::PARTIAL_ONLY)?)
    } else {
        None
    };
    let mut out = vec![];
    let mut written: Vec<Written> = vec![];
    let mut stuck: Option<Stuck> = None;
    let mut closed: Option<(usize, LlamaToken)> = None;
    let mut finished = false;
    for _ in 0..MAX_OUTPUT {
        idle::check()?;
        let token = match closed {
            Some((at, token)) if at == written.len() => best_except(ctx.get_logits(), token),
            _ => sampler.sample(&ctx, -1),
        };
        if vocab.is_eog(token) {
            finished = true;
            break;
        }
        let piece = vocab.token_to_piece(token, false, None);
        stats.output_tokens += 1;
        // Some loops never finish a line.
        let check = piece.contains(&b'\n') || stats.output_tokens.is_multiple_of(32);
        let from = out.len();
        let chance = chance(ctx.get_logits(), token);
        let doubts = if chance < 1.0 - balance::WORTH {
            let others = others(ctx.get_logits(), token, chance)
                .map(|(t, c)| (vocab.token_to_piece(t, false, None), c));
            balance::doubts(&piece, from, others)
        } else {
            vec![]
        };
        out.extend(piece);
        written.push(Written {
            token,
            bytes: from..out.len(),
            chance,
            doubts,
        });
        batch.clear();
        if stuck.is_some()
            && check
            && let Some(again) = prep::told_again(&String::from_utf8_lossy(&out))
        {
            // It got past the repeat, reached the end and started over from further up.
            out.truncate(again);
            written.retain(|w| w.bytes.end <= again);
            finished = true;
            break;
        }
        if check && let Some(repeat) = prep::first_repeat(&String::from_utf8_lossy(&out)) {
            // Only the last letter can be incomplete, so `repeat` fits `out` too.
            let stuck = stuck.get_or_insert_with(|| Stuck::new(&out, &written, repeat));
            let Some(turn) = stuck.turns.pop() else {
                break;
            };
            written.clone_from(&stuck.written);
            closed = Some((turn, written[turn].token));
            out.clone_from(&stuck.out);
            out.truncate(written[turn].bytes.start);
            written.truncate(turn);
            if let Some(blank) = &blank {
                ctx.state_seq_set(blank, 0)?;
            }
            ctx.clear_kv_cache_seq(Some(0), Some(start as u32), None)?;
            n_past = start;
            for (i, w) in written.iter().enumerate() {
                if batch.n_tokens() as usize == AT_ONCE {
                    ctx.decode(&mut batch).map_err(|e| anyhow!("{e}"))?;
                    batch.clear();
                }
                batch.add(w.token, n_past, &[0], i + 1 == turn)?;
                n_past += 1;
            }
        } else {
            batch.add(token, n_past, &[0], true)?;
            n_past += 1;
        }
        ctx.decode(&mut batch).map_err(|e| anyhow!("{e}"))?;
    }
    // No other way led to the end of the page: keep what came before it got stuck.
    if let Some(stuck) = stuck.filter(|_| !finished) {
        out = stuck.out;
        out.truncate(stuck.repeat.start);
        written = stuck.written;
        written.retain(|w| w.bytes.end <= stuck.repeat.start);
    }
    let doubts: Vec<_> = written.iter().flat_map(|w| w.doubts.clone()).collect();
    let mut unsure: Vec<_> = written
        .into_iter()
        .filter(|w| w.chance < UNSURE)
        .map(|w| w.bytes)
        .collect();
    stats.writing = started.elapsed();
    // Repairing broken letters would shift the marks, but that hardly ever happens.
    let text = match String::from_utf8(out) {
        Ok(mut text) => {
            unsure.extend(balance::settle(&mut text, &doubts));
            unsure.extend(sums::settle(&mut text, &doubts));
            prep::mark_unsure(&text, &unsure)
        }
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    };
    Ok((prep::trim_filler(&text).to_string(), stats))
}

/// A part of the text, usually a few letters.
#[derive(Clone)]
struct Written {
    token: LlamaToken,
    /// Where it is in the text.
    bytes: Range<usize>,
    chance: f32,
    /// What else the model thought it could be, as far as an equation can tell.
    doubts: Vec<Doubt>,
}

/// The text when the model started to write the same thing over and over.
struct Stuck {
    out: Vec<u8>,
    written: Vec<Written>,
    /// The second copy.
    repeat: Range<usize>,
    /// Which parts to replace to get out of it. The last one is tried first.
    turns: Vec<usize>,
}

impl Stuck {
    fn new(out: &[u8], written: &[Written], repeat: Range<usize>) -> Self {
        let copy: Vec<usize> = (1..written.len())
            .filter(|&i| repeat.contains(&written[i].bytes.start))
            .collect();
        // Where it was least sure about writing it again.
        let doubt = copy
            .iter()
            .copied()
            .min_by(|&a, &b| written[a].chance.total_cmp(&written[b].chance));
        // Where the copy starts a new paragraph, so that something else can follow there.
        let paragraph = copy
            .iter()
            .copied()
            .find(|&i| out[..written[i].bytes.start].ends_with(b"\n\n"));
        let mut turns: Vec<usize> = paragraph.into_iter().chain(doubt).collect();
        turns.dedup();
        Self {
            out: out.to_vec(),
            written: written.to_vec(),
            repeat,
            turns,
        }
    }
}

/// The likeliest token other than `closed`.
fn best_except(logits: &[f32], closed: LlamaToken) -> LlamaToken {
    (0..)
        .map(LlamaToken)
        .zip(logits)
        .filter(|(token, _)| *token != closed)
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map_or(closed, |(token, _)| token)
}

/// The other tokens the model thought of, and how likely each was next to `token`.
fn others(
    logits: &[f32],
    token: LlamaToken,
    chance: f32,
) -> impl Iterator<Item = (LlamaToken, f32)> {
    let own = logits.get(token.0 as usize).copied().unwrap_or(f32::MAX);
    (0..)
        .map(LlamaToken)
        .zip(logits)
        .map(move |(t, l)| (t, (l - own).exp()))
        .filter(move |(t, c)| *t != token && c * chance >= balance::WORTH)
}

/// How likely the model found `token`, from 0 to 1.
fn chance(logits: &[f32], token: LlamaToken) -> f32 {
    let Some(&own) = logits.get(token.0 as usize) else {
        return 1.0;
    };
    1.0 / logits.iter().map(|l| (l - own).exp()).sum::<f32>()
}
