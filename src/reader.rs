//! Reading handwriting (and describing diagrams) from page images, on the user's own computer.
//!
//! Backends:
//! - **apple**: macOS's built-in Vision text recognition. No download, good at handwriting,
//!   but it only returns text: diagrams are not described.
//! - **windows**: Windows' built-in text recognition. No download, but made for print: it is
//!   rough on handwriting, so it only fills in pages that have no text at all.
//! - **ollama**: a vision model (default `qwen3-vl:8b-instruct`) served by Ollama on this computer.
//!   Best for messy handwriting, math and diagrams.
//! - **none**: pages are still tracked and their images still returned, but not searchable.
//!
//! `auto` (the default) uses Ollama if it is running with the model installed, otherwise
//! what the system has built in (Apple Vision or Windows), otherwise none.

use std::io::{BufRead, BufReader};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::prep;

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
    OLLAMA_MODELS[0].into()
}

/// What eru picks from when the user hasn't chosen a model, best first. The last one thinks
/// before it answers, and Ollama can't turn that off, so every page takes far longer.
const OLLAMA_MODELS: [&str; 4] = [
    "qwen3-vl:8b-instruct",
    "qwen3-vl:4b-instruct",
    "qwen3-vl:2b-instruct",
    OLD_DEFAULT,
];
/// The default until 0.6. It was written into everyone's settings, so there it doesn't mean
/// that the user chose it.
const OLD_DEFAULT: &str = "qwen3-vl:8b";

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

/// The 2B model (built in, or run by Ollama) is much smaller. Asked for every diagram, it invents
/// them on pages that have none, so it gets a plainer prompt.
pub const SMALL_PROMPT: &str = "Transcribe this page of handwritten study notes exactly as written, \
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

const NO_READER: &str =
    "Not installed yet: handwritten pages are found only by the rough text of your note app.";

impl Reader {
    /// Pick the reader to use from the config, checking what is actually available.
    pub fn detect(cfg: &ReaderConfig, data_dir: &std::path::Path) -> Reader {
        let builtin = || Reader::Builtin {
            data_dir: data_dir.to_path_buf(),
        };
        let ollama = |model| Reader::Ollama {
            url: cfg.ollama_url.clone(),
            model,
        };
        match cfg.backend.as_str() {
            "builtin" => builtin(),
            "apple" => Reader::Apple,
            "windows" => Reader::Windows,
            "ollama" => ollama(ollama_model(cfg).unwrap_or_else(|| {
                // Reading will say what is wrong: Ollama isn't running, or has no such model.
                match cfg.ollama_model.as_str() {
                    OLD_DEFAULT => default_ollama_model(),
                    chosen => chosen.to_string(),
                }
            })),
            "none" => Reader::None,
            _ => {
                if builtin_installed(data_dir) {
                    builtin()
                } else if let Some(model) = ollama_model(cfg) {
                    ollama(model)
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

    /// For Settings, where the button to download the reader is right below.
    pub fn describe_in_settings(&self) -> String {
        match self {
            Reader::None => NO_READER.into(),
            _ => self.describe(),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Reader::Builtin { data_dir } => format!(
                "eru's built-in reader ({}, runs on this computer)",
                builtin_model(data_dir).1
            ),
            Reader::Apple => "Apple Vision (built into macOS)".into(),
            Reader::Windows => "Windows' own text reader. It is rough on handwriting, and the \
                 downloaded reader does much better."
                .into(),
            Reader::Ollama { model, url } if model == OLD_DEFAULT => format!(
                "Ollama, model {model} at {url}. This model thinks for a long time about every \
                 page. Run `ollama pull {}` and eru will use that one, which is much faster.",
                OLLAMA_MODELS[0]
            ),
            Reader::Ollama { model, url } => format!("Ollama, model {model} at {url}"),
            Reader::None => format!(
                "{NO_READER} Download the handwriting reader (about 1 GB) from eru's Settings, \
                 or run `eru reader download`."
            ),
        }
    }

    /// A short id stored with cached results, so switching readers re-reads pages.
    pub fn id(&self) -> String {
        match self {
            Reader::Builtin { data_dir } => builtin_model(data_dir).0.into(),
            Reader::Apple => "apple".into(),
            Reader::Windows => "windows".into(),
            // As good as the old default, only faster, so pages that one read are kept.
            Reader::Ollama { model, .. } if model == OLLAMA_MODELS[0] => {
                format!("ollama:{OLD_DEFAULT}")
            }
            Reader::Ollama { model, .. } => format!("ollama:{model}"),
            Reader::None => "none".into(),
        }
    }

    /// Worse than the text note apps already hide in their PDFs, when they do.
    pub fn is_rough(&self) -> bool {
        matches!(self, Reader::Windows)
    }

    /// Takes a minute or so for a page, so it doesn't read what can be used as it is.
    pub fn is_slow(&self) -> bool {
        matches!(self, Reader::Builtin { .. } | Reader::Ollama { .. })
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Reader::None)
    }

    /// No page comes up for a while, so the model's memory can go to other programs. Ollama does
    /// that by itself.
    pub fn rest(&self) {
        #[cfg(feature = "builtin-reader")]
        if matches!(self, Reader::Builtin { .. }) {
            crate::vlm::rest();
        }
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
    crate::vlm::installed(data_dir).is_some()
}
#[cfg(not(feature = "builtin-reader"))]
pub fn builtin_installed(_: &std::path::Path) -> bool {
    false
}

/// Is there a newer or first model to download?
#[cfg(feature = "builtin-reader")]
pub fn can_download(data_dir: &std::path::Path) -> bool {
    !crate::vlm::LIGHTON.is_installed(data_dir)
}
#[cfg(not(feature = "builtin-reader"))]
pub fn can_download(_: &std::path::Path) -> bool {
    false
}

/// The id and the name of the model the built-in reader uses.
#[cfg(feature = "builtin-reader")]
fn builtin_model(data_dir: &std::path::Path) -> (&'static str, &'static str) {
    let model = crate::vlm::installed(data_dir).unwrap_or(&crate::vlm::LIGHTON);
    (model.id, model.name)
}
#[cfg(not(feature = "builtin-reader"))]
fn builtin_model(_: &std::path::Path) -> (&'static str, &'static str) {
    ("builtin", "not in this copy of eru")
}

#[cfg(feature = "builtin-reader")]
fn builtin_read(data_dir: &std::path::Path, png: &[u8]) -> Result<String> {
    let model = crate::vlm::installed(data_dir).unwrap_or(&crate::vlm::LIGHTON);
    let (text, _) = crate::vlm::read(model, data_dir, png)?;
    Ok(strip_thinking(&text).trim().to_string())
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

/// The model to use, if Ollama is running here and has it.
fn ollama_model(cfg: &ReaderConfig) -> Option<String> {
    let mut resp = agent(Duration::from_secs(2))
        .get(format!("{}/api/tags", cfg.ollama_url))
        .call()
        .ok()?;
    let tags = resp.body_mut().read_json::<Tags>().ok()?;
    let has = |name: &str| tags.models.iter().any(|m| m.name == name);
    let chosen = cfg.ollama_model.as_str();
    if chosen == OLD_DEFAULT || chosen == OLLAMA_MODELS[0] {
        return OLLAMA_MODELS
            .into_iter()
            .find(|m| has(m))
            .map(str::to_string);
    }
    (has(chosen) || has(&format!("{chosen}:latest"))).then(|| chosen.to_string())
}

/// The longest answer to keep, in tokens. A full page with a diagram needs about half.
const MAX_ANSWER: usize = 3000;
/// Room for the thinking of models that can't answer without it.
const MAX_THINKING: usize = 9000;

/// The Qwen3-VL models that think first, even when asked not to.
fn always_thinks(model: &str) -> bool {
    model.starts_with("qwen3-vl") && !model.contains("instruct")
}

/// One line of Ollama's reply: a few more letters, or what went wrong.
#[derive(Deserialize)]
struct Piece {
    #[serde(default)]
    response: String,
    #[serde(default)]
    done: bool,
    /// "length" when the model ran out of room.
    done_reason: Option<String>,
    error: Option<String>,
}

fn ollama_read(url: &str, model: &str, png: &[u8]) -> Result<String> {
    let Some(image) = prep::prepare(png, prep::QWEN_SIZE).context("could not open page image")?
    else {
        return Ok(String::new());
    };
    let image = base64::engine::general_purpose::STANDARD.encode(prep::encode(&image)?);
    let prompt = if model.starts_with("qwen3-vl:2b") {
        SMALL_PROMPT
    } else {
        PROMPT
    };
    let thinking = if always_thinks(model) {
        MAX_THINKING
    } else {
        0
    };
    let body = serde_json::json!({
        "model": model,
        "prompt": prompt,
        "images": [image],
        "stream": true,
        "think": false,
        // Loading the model takes a while, so it stays for the next page.
        "keep_alive": "10m",
        "options": {
            "temperature": 0,
            "num_predict": MAX_ANSWER + thinking,
            // The picture and the question take up to about 1500 tokens.
            "num_ctx": 2048 + MAX_ANSWER + thinking,
        }
    });
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(1200)))
        // Ollama says what is wrong in the reply.
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = agent
        .post(format!("{url}/api/generate"))
        .send_json(&body)
        .with_context(|| format!("could not reach Ollama at {url} - is it running?"))?;
    let status = resp.status();
    let mut out = String::new();
    // Leaving this loop early closes the connection, which makes Ollama stop writing.
    for line in BufReader::new(resp.body_mut().as_reader()).lines() {
        crate::idle::check()?;
        let line = line.context("the reply from Ollama broke off")?;
        let piece: Piece = serde_json::from_str(&line)
            .with_context(|| format!("unexpected reply from Ollama ({status})"))?;
        if let Some(e) = piece.error {
            bail!("Ollama: {e}");
        }
        out.push_str(&piece.response);
        let answer = strip_thinking(&out);
        if piece.response.contains('\n')
            && let Some(repeat) = prep::first_repeat(answer)
        {
            return Ok(prep::trim_filler(&answer[..repeat.start]).to_string());
        }
        if piece.done {
            if answer.trim().is_empty() && piece.done_reason.as_deref() == Some("length") {
                bail!("{model} ran out of room before it wrote down the page");
            }
            return Ok(prep::trim_filler(answer).to_string());
        }
    }
    bail!("the reply from Ollama broke off ({status})")
}

/// Some models wrap their reasoning in <think> tags; keep only the answer. While the model is
/// still thinking there is none.
fn strip_thinking(s: &str) -> &str {
    match s.find("</think>") {
        Some(i) => &s[i + "</think>".len()..],
        None if s.trim_start().starts_with("<think>") => "",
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
        assert_eq!(strip_thinking("<think>still going"), "");
    }

    /// Stands in for Ollama: gives every request the same reply, and passes the requests on.
    fn fake_ollama(reply: &str) -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let reply = reply.to_string();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut s = BufReader::new(stream.unwrap());
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") && s.read_line(&mut head).unwrap() > 0 {}
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_lowercase()
                            .strip_prefix("content-length: ")?
                            .parse()
                            .ok()
                    })
                    .unwrap_or(0);
                let mut body = vec![0; len];
                s.read_exact(&mut body).unwrap();
                tx.send(head + &String::from_utf8(body).unwrap()).unwrap();
                // The reader may hang up before the end.
                let _ = write!(
                    s.get_mut(),
                    "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{reply}"
                );
            }
        });
        (url, rx)
    }

    /// Ollama's reply with each of `pieces` on a line of its own.
    fn stream(pieces: &[&str], done_reason: &str) -> String {
        let mut out = String::new();
        for p in pieces {
            out += &format!("{}\n", serde_json::json!({ "response": p, "done": false }));
        }
        out + &format!(
            "{}\n",
            serde_json::json!({ "response": "", "done": true, "done_reason": done_reason })
        )
    }

    /// A page with a black bar on the given rows.
    fn page(ink: std::ops::Range<usize>) -> Vec<u8> {
        let (width, height) = (1400, 1980);
        let mut data = vec![255; width * height * 3];
        for y in ink {
            data[(y * width + 300) * 3..(y * width + 500) * 3].fill(0);
        }
        prep::encode(&prep::Rgb {
            width,
            height,
            data,
        })
        .unwrap()
    }

    #[test]
    fn ollama_gets_a_small_picture_and_its_pieces_are_joined() {
        let (url, requests) = fake_ollama(&stream(&["# He", "aps\n", "A tree\n[?]\n"], "stop"));
        let png = page(400..800);
        let text = ollama_read(&url, "qwen3-vl:8b-instruct", &png).unwrap();
        assert_eq!(text, "# Heaps\nA tree");
        let request = requests.recv().unwrap();
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        let sent = base64::engine::general_purpose::STANDARD
            .decode(body["images"][0].as_str().unwrap())
            .unwrap();
        // The width in a PNG's header.
        assert_eq!(sent[16..20], 247u32.to_be_bytes());
        assert_eq!(body["options"]["num_predict"], MAX_ANSWER);
    }

    #[test]
    fn blank_pages_never_reach_ollama() {
        let (url, requests) = fake_ollama(&stream(&["made up"], "stop"));
        assert_eq!(ollama_read(&url, "m", &page(0..0)).unwrap(), "");
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn stops_ollama_when_it_loops() {
        let line = "The heap is a tree with a root\n";
        // No last line: only stopping by itself gives an answer.
        let reply = stream(&[&["Heaps\n"][..], &[line; 7]].concat(), "stop");
        let (reply, _) = reply.trim_end().rsplit_once('\n').unwrap();
        let (url, _requests) = fake_ollama(&format!("{reply}\n"));
        assert_eq!(
            ollama_read(&url, "m", &page(400..800)).unwrap(),
            format!("Heaps\n{}", line.trim())
        );
    }

    #[test]
    fn a_page_without_an_answer_is_an_error() {
        let cases = [
            (stream(&["", ""], "length"), "ran out of room"),
            (stream(&["<think>Let me see"], "length"), "ran out of room"),
            ("{\"error\":\"no such model\"}\n".into(), "no such model"),
            ("{\"response\":\"Hea\"}\n".into(), "broke off"),
        ];
        for (reply, problem) in cases {
            let (url, _requests) = fake_ollama(&reply);
            let e = ollama_read(&url, "qwen3-vl:8b", &page(400..800)).unwrap_err();
            assert!(e.to_string().contains(problem), "{e}");
        }
    }

    #[test]
    fn picks_the_fast_model_unless_the_user_chose_one() {
        let pick = |installed: &[&str], chosen: &str| {
            let models: Vec<_> = installed
                .iter()
                .map(|n| serde_json::json!({ "name": n }))
                .collect();
            let (url, requests) = fake_ollama(&serde_json::json!({ "models": models }).to_string());
            let cfg = ReaderConfig {
                backend: "ollama".into(),
                ollama_url: url,
                ollama_model: chosen.into(),
            };
            let reader = Reader::detect(&cfg, std::path::Path::new("/nonexistent"));
            assert_eq!(requests.try_iter().count(), 1);
            let Reader::Ollama { model, .. } = &reader else {
                panic!("{reader:?}");
            };
            (model.clone(), reader.describe().contains("ollama pull"))
        };
        let (old, fast) = ("qwen3-vl:8b", "qwen3-vl:8b-instruct");
        assert_eq!(pick(&[old, fast], old), (fast.into(), false));
        assert_eq!(
            pick(&[old, "qwen3-vl:2b-instruct", "qwen3-vl:4b-instruct"], old),
            ("qwen3-vl:4b-instruct".into(), false)
        );
        assert_eq!(pick(&[old], fast), (old.into(), true));
        assert_eq!(pick(&[], old), (fast.into(), false));
        assert_eq!(
            pick(&[fast, "llava:latest"], "llava"),
            ("llava".into(), false)
        );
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
