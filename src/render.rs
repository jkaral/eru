//! Turning PDF pages into PNG images (pure Rust, no system libraries).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Result, anyhow};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::font::FontQuery;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};

/// Target width of a rendered page: sharp enough for handwriting, small enough to send to a model.
const TARGET_WIDTH: f32 = 1400.0;
/// Never render more than this many pixels tall (very long pages get scaled down).
const MAX_HEIGHT: f32 = 4000.0;

pub struct RenderedPage {
    pub png: Vec<u8>,
    pub path: PathBuf,
}

fn interpreter_settings() -> InterpreterSettings {
    InterpreterSettings {
        font_resolver: Arc::new(|query| match query {
            FontQuery::Standard(s) => Some(s.get_font_data()),
            FontQuery::Fallback(f) => Some(f.pick_standard_font().get_font_data()),
        }),
        ..Default::default()
    }
}

/// Render every page of `pdf_bytes` and save it as `<out_dir>/p<N>.png`.
#[cfg(test)]
pub fn render_pdf(pdf_bytes: Vec<u8>, out_dir: &Path) -> Result<Vec<RenderedPage>> {
    Ok(render_pages(pdf_bytes, out_dir, None)?
        .into_iter()
        .flatten()
        .collect())
}

/// Render the chosen pages (0-based; `None` = all). The result has one entry per page,
/// `None` for pages that weren't chosen.
pub fn render_pages(
    pdf_bytes: Vec<u8>,
    out_dir: &Path,
    only: Option<&[usize]>,
) -> Result<Vec<Option<RenderedPage>>> {
    let pdf = Pdf::new(pdf_bytes).map_err(|e| anyhow!("could not open PDF: {e:?}"))?;
    std::fs::create_dir_all(out_dir)?;
    let cache = RenderCache::new();
    let interp = interpreter_settings();
    let settings = RenderSettings::default();
    let mut out = vec![];
    for (i, page) in pdf.pages().iter().enumerate() {
        if only.is_some_and(|o| !o.contains(&i)) {
            out.push(None);
            continue;
        }
        let (w, h) = page.render_dimensions();
        let scale = (TARGET_WIDTH / w.max(1.0)).min(MAX_HEIGHT / h.max(1.0));
        let pixmap = render(
            page,
            &cache,
            &interp,
            &settings,
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        let png = pixmap
            .into_png()
            .map_err(|e| anyhow!("could not encode page image: {e:?}"))?;
        let path = out_dir.join(format!("p{}.png", i + 1));
        std::fs::write(&path, &png)?;
        out.push(Some(RenderedPage { png, path }));
    }
    Ok(out)
}
