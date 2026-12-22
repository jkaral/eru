//! Reading handwriting from page images.
//!
//! Planned backends, all running on the user's own computer:
//! - **standard**: the operating system's text recognition (Apple Vision on macOS,
//!   Windows.Media.Ocr on Windows, a small bundled model on Linux). No download.
//! - **enhanced**: `eru setup --enhanced` downloads Qwen3-VL (about 5 GB) once and runs it
//!   inside eru through llama.cpp. Best for messy handwriting and diagrams.
//! - **ollama**: used automatically if the user already runs Ollama.
//!
//! None of these is wired up yet, so handwritten pages are stored with empty text
//! and still count toward study activity.

use std::path::Path;

use anyhow::Result;

/// Return the text of a handwritten PDF page, or `None` if no reader is available yet.
pub fn read_handwritten_page(_pdf: &Path, _page: u32) -> Option<String> {
    None
}

/// Name of the reader eru will use, for `eru status`.
pub fn active_backend() -> &'static str {
    "none yet (handwriting reading is on the roadmap)"
}

#[allow(dead_code)]
pub fn setup_enhanced() -> Result<()> {
    anyhow::bail!("`eru setup --enhanced` is not built yet")
}
