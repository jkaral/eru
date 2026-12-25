//! Reading handwriting (and describing diagrams) from page images, on the user's own computer.
//!
//! Backends:
//! - **apple**: macOS's built-in Vision text recognition. No download, good at handwriting,
//!   but it only returns text: diagrams are not described.
//! - **windows**: Windows' built-in text recognition. No download, but made for print: it is
//!   rough on handwriting, so it only fills in pages that have no text at all.
//! - **ollama**: a vision model (default `qwen3-vl:8b`) served by Ollama on this computer.
//!   Best for messy handwriting, math and diagrams.
//! - **none**: pages are still tracked and their images still returned, but not searchable.
//!
//! `auto` (the default) uses Ollama if it is running with the model installed, otherwise
//! what the system has built in (Apple Vision or Windows), otherwise none.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReaderConfig {
    /// auto | builtin | apple | windows | ollama | none
    #[serde(default = "default_backend")]
    pub backend: String,
    #[serde(default = "default_ollama_url")]
    pub ollama_url: String,
    #[serde(default = "default_ollama_model")]
    pub ollama_model: String,
}

fn default_backend() -> String {
    "auto".into()
}
fn default_ollama_url() -> String {
    "http://localhost:11434".into()
}
fn default_ollama_model() -> String {
    "qwen3-vl:8b".into()
}

impl Default for ReaderConfig {
    fn default() -> Self {
        Self {
            backend: default_backend(),
            ollama_url: default_ollama_url(),
            ollama_model: default_ollama_model(),
        }
    }
}

const PROMPT: &str = "This is a page of someone's handwritten study notes. Transcribe it faithfully, \
top to bottom, keeping headings and lists. Write math in LaTeX between $ signs. For every diagram, \
sketch or figure, write [Diagram: ...] with a short description of what it shows, its labels and \
arrows; if it is a flowchart, graph or tree, also give it as a Mermaid code block. If a word is \
unreadable, write [?]. Output only the transcription.";

/// The built-in model is much smaller than the Ollama one. Asked for every diagram, it invents
/// them on pages that have none, so it gets a plainer prompt.
#[cfg(feature = "builtin-reader")]
const BUILTIN_PROMPT: &str = "Transcribe this page of handwritten study notes exactly as written, \
top to bottom, keeping headings and lists. Write each line once. Write math in LaTeX between $ \
signs. If a word is unreadable, write [?]. If there is a drawing, describe it in one line \
starting with [Diagram: and naming its labels and arrows. Do not summarize or add anything that \
is not on the page.";

#[derive(Debug, Clone)]
pub enum Reader {
    /// The vision model built into eru (downloaded once).
    Builtin {
        data_dir: std::path::PathBuf,
    },
    Apple,
    Windows,
    Ollama {
        url: String,
        model: String,
    },
    None,
}

impl Reader {
    /// Pick the reader to use from the config, checking what is actually available.
    pub fn detect(cfg: &ReaderConfig, data_dir: &std::path::Path) -> Reader {
        let builtin = || Reader::Builtin {
            data_dir: data_dir.to_path_buf(),
        };
        let ollama = || Reader::Ollama {
            url: cfg.ollama_url.clone(),
            model: cfg.ollama_model.clone(),
        };
        match cfg.backend.as_str() {
            "builtin" => builtin(),
            "apple" => Reader::Apple,
            "windows" => Reader::Windows,
            "ollama" => ollama(),
            "none" => Reader::None,
            _ => {
                if builtin_installed(data_dir) {
                    builtin()
                } else if ollama_has_model(&cfg.ollama_url, &cfg.ollama_model) {
                    ollama()
                } else if cfg!(target_os = "macos") {
                    Reader::Apple
                } else if windows_ocr::available() {
                    Reader::Windows
                } else {
                    Reader::None
                }
            }
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Reader::Builtin { .. } => {
                "eru's built-in reader (Qwen3-VL 2B, runs on this computer)".into()
            }
            Reader::Apple => "Apple Vision (built into macOS)".into(),
            Reader::Windows => "Windows' own text reader. It is rough on handwriting, and the \
                 downloaded reader does much better."
                .into(),
            Reader::Ollama { model, url } => format!("Ollama, model {model} at {url}"),
            Reader::None => "Not installed yet: handwritten pages are tracked but not searchable. \
                 Download the handwriting reader (about 1.9 GB) from eru's Settings, \
                 or run `eru reader download`."
                .into(),
        }
    }

    /// A short id stored with cached results, so switching readers re-reads pages.
    /// Raise the number at the end when the built-in reader's prompt or image size changes.
    pub fn id(&self) -> String {
        match self {
            Reader::Builtin { .. } => "builtin:qwen3-vl-2b:2".into(),
            Reader::Apple => "apple".into(),
            Reader::Windows => "windows".into(),
            Reader::Ollama { model, .. } => format!("ollama:{model}"),
            Reader::None => "none".into(),
        }
    }

    /// Worse than the text note apps already hide in their PDFs, when they do.
    pub fn is_rough(&self) -> bool {
        matches!(self, Reader::Windows)
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Reader::None)
    }

    /// Read the text of one page image (PNG bytes).
    pub fn read(&self, png: &[u8]) -> Result<String> {
        match self {
            Reader::Builtin { data_dir } => builtin_read(data_dir, png),
            Reader::Apple => apple::read(png),
            Reader::Windows => windows_ocr::read(png),
            Reader::Ollama { url, model } => ollama_read(url, model, png),
            Reader::None => Ok(String::new()),
        }
    }
}

#[cfg(feature = "builtin-reader")]
pub fn builtin_installed(data_dir: &std::path::Path) -> bool {
    crate::vlm::is_installed(data_dir)
}
#[cfg(not(feature = "builtin-reader"))]
pub fn builtin_installed(_: &std::path::Path) -> bool {
    false
}

#[cfg(feature = "builtin-reader")]
fn builtin_read(data_dir: &std::path::Path, png: &[u8]) -> Result<String> {
    Ok(builtin_read_timed(data_dir, png)?.0)
}

/// Read a page with the built-in reader and say how long each step took.
#[cfg(feature = "builtin-reader")]
pub fn builtin_read_timed(
    data_dir: &std::path::Path,
    png: &[u8],
) -> Result<(String, crate::vlm::Stats)> {
    let (text, stats) = crate::vlm::read(data_dir, png, BUILTIN_PROMPT)?;
    Ok((strip_thinking(&text).trim().to_string(), stats))
}
#[cfg(not(feature = "builtin-reader"))]
fn builtin_read(_: &std::path::Path, _: &[u8]) -> Result<String> {
    bail!("this copy of eru was built without the handwriting reader")
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into()
}

#[derive(Deserialize)]
struct Tags {
    models: Vec<TagModel>,
}
#[derive(Deserialize)]
struct TagModel {
    name: String,
}

/// Is Ollama running here, with the model pulled?
pub fn ollama_has_model(url: &str, model: &str) -> bool {
    let Ok(mut resp) = agent(Duration::from_secs(2))
        .get(format!("{url}/api/tags"))
        .call()
    else {
        return false;
    };
    let Ok(tags) = resp.body_mut().read_json::<Tags>() else {
        return false;
    };
    let want = if model.contains(':') {
        model.to_string()
    } else {
        format!("{model}:latest")
    };
    tags.models.iter().any(|m| m.name == want)
}

#[derive(Deserialize)]
struct GenerateResponse {
    response: String,
}

fn ollama_read(url: &str, model: &str, png: &[u8]) -> Result<String> {
    let image = base64::engine::general_purpose::STANDARD.encode(png);
    let body = serde_json::json!({
        "model": model,
        "prompt": PROMPT,
        "images": [image],
        "stream": false,
        "think": false,
        "options": { "temperature": 0 }
    });
    let mut resp = agent(Duration::from_secs(600))
        .post(format!("{url}/api/generate"))
        .send_json(&body)
        .with_context(|| format!("could not reach Ollama at {url} - is it running?"))?;
    let out: GenerateResponse = resp
        .body_mut()
        .read_json()
        .context("unexpected reply from Ollama")?;
    Ok(strip_thinking(&out.response).trim().to_string())
}

/// Some models wrap their reasoning in <think> tags; keep only the answer.
fn strip_thinking(s: &str) -> &str {
    match s.find("</think>") {
        Some(i) => &s[i + "</think>".len()..],
        None => s,
    }
}

#[cfg(target_os = "macos")]
mod apple {
    use anyhow::{Result, anyhow};
    use objc2::AnyThread;
    use objc2_foundation::{NSArray, NSData, NSDictionary};
    use objc2_vision::{
        VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
    };

    #[allow(unused_unsafe)]
    pub fn read(png: &[u8]) -> Result<String> {
        objc2::rc::autoreleasepool(|_| unsafe {
            let data = NSData::with_bytes(png);
            let handler = VNImageRequestHandler::initWithData_options(
                VNImageRequestHandler::alloc(),
                &data,
                &NSDictionary::new(),
            );
            let request = VNRecognizeTextRequest::new();
            request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
            request.setUsesLanguageCorrection(true);
            let as_request: &VNRequest = &request;
            let requests = NSArray::from_slice(&[as_request]);
            handler
                .performRequests_error(&requests)
                .map_err(|e| anyhow!("Apple Vision failed: {e}"))?;
            let mut lines = vec![];
            if let Some(results) = request.results() {
                for obs in results.iter() {
                    if let Some(best) = obs.topCandidates(1).firstObject() {
                        lines.push(best.string().to_string());
                    }
                }
            }
            Ok(lines.join("\n"))
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod apple {
    use anyhow::Result;

    pub fn read(_png: &[u8]) -> Result<String> {
        super::bail_not_mac()
    }
}

#[cfg(windows)]
mod windows_ocr {
    use anyhow::{Context, Result};
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    /// It comes with the language packs, so some computers don't have it.
    pub fn available() -> bool {
        OcrEngine::TryCreateFromUserProfileLanguages().is_ok()
    }

    pub fn read(png: &[u8]) -> Result<String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .context("Windows has no text recognition for your language")?;
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(png)?;
        writer.StoreAsync()?.join()?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
        let bitmap = decoder.GetSoftwareBitmapAsync()?.join()?;
        let result = engine.RecognizeAsync(&bitmap)?.join()?;
        let mut lines = vec![];
        for line in result.Lines()? {
            lines.push(line.Text()?.to_string());
        }
        Ok(lines.join("\n"))
    }
}

#[cfg(not(windows))]
mod windows_ocr {
    use anyhow::{Result, bail};

    pub fn available() -> bool {
        false
    }

    pub fn read(_png: &[u8]) -> Result<String> {
        bail!("Windows' text reader is only available on Windows")
    }
}

#[allow(dead_code)]
fn bail_not_mac() -> Result<String> {
    bail!("Apple Vision is only available on macOS")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_think_blocks() {
        assert_eq!(strip_thinking("<think>hmm</think>\nHello"), "\nHello");
        assert_eq!(strip_thinking("Hello"), "Hello");
    }

    #[test]
    fn auto_without_ollama_falls_back() {
        let cfg = ReaderConfig {
            ollama_url: "http://127.0.0.1:9".into(),
            ..Default::default()
        };
        let r = Reader::detect(&cfg, std::path::Path::new("/nonexistent"));
        if cfg!(target_os = "macos") {
            assert!(matches!(r, Reader::Apple));
        } else if windows_ocr::available() {
            assert!(matches!(r, Reader::Windows));
        } else {
            assert!(r.is_none());
        }
    }
}

#[cfg(test)]
mod pipeline_tests {
    #[cfg(any(target_os = "macos", windows))]
    use super::*;

    fn render_fixture() -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let bytes = std::fs::read("tests/fixtures/hello.pdf").unwrap();
        let pages = crate::render::render_pdf(bytes, dir.path()).unwrap();
        assert_eq!(pages.len(), 1);
        assert!(pages[0].png.starts_with(b"\x89PNG"));
        pages[0].png.clone()
    }

    #[test]
    fn renders_pdf_pages() {
        render_fixture();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apple_vision_reads_a_rendered_page() {
        let text = Reader::Apple.read(&render_fixture()).unwrap();
        assert!(text.to_lowercase().contains("hello"), "got: {text:?}");
    }

    #[cfg(windows)]
    #[test]
    fn windows_reads_a_rendered_page() {
        if !windows_ocr::available() {
            eprintln!("this Windows has no text recognition, so there is nothing to test");
            return;
        }
        let text = Reader::Windows.read(&render_fixture()).unwrap();
        assert!(text.to_lowercase().contains("hello"), "got: {text:?}");
    }
}
