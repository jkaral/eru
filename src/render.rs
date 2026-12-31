//! Turning PDF pages into PNG images (pure Rust, no system libraries).

mod same;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Result, anyhow};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::font::FontQuery;
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::page::Page;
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
#[cfg_attr(not(any(test, feature = "builtin-reader")), allow(dead_code))]
pub fn render_pages(
    pdf_bytes: Vec<u8>,
    out_dir: &Path,
    only: Option<&[usize]>,
) -> Result<Vec<Option<RenderedPage>>> {
    draw(&open(pdf_bytes)?, out_dir, only, false)
}

/// The same, but a page that is drawn from exactly what it was last time keeps its picture, also
/// when it has another number now. `quick` packs the pictures quickly, see `Db::quick_pictures`.
pub fn render_changed(
    pdf_bytes: Vec<u8>,
    out_dir: &Path,
    pages: &[usize],
    quick: bool,
) -> Result<Vec<Option<RenderedPage>>> {
    let prints = match pages {
        [] => None,
        _ => same::fingerprints(&pdf_bytes),
    };
    let pdf = open(pdf_bytes)?;
    // Without them, or if the two disagree about the pages, everything is drawn.
    let Some(prints) = prints.filter(|p| p.len() == pdf.pages().len()) else {
        return draw(&pdf, out_dir, Some(pages), quick);
    };
    // All of them first: drawing writes over pictures of pages that have moved.
    let before = same::load(out_dir);
    let mut kept = vec![];
    for &i in pages {
        let Some(old) = prints.get(i).and_then(|p| before.get(p)) else {
            continue;
        };
        // The list can be older than the pictures, if eru was stopped in between.
        if let Ok(png) = std::fs::read(out_dir.join(&old.name))
            && blake3::hash(&png).to_hex().as_str() == old.hash
        {
            kept.push((i, old, png));
        }
    }
    let changed: Vec<usize> = pages
        .iter()
        .copied()
        .filter(|i| !kept.iter().any(|(k, ..)| k == i))
        .collect();
    let mut out = draw(&pdf, out_dir, Some(&changed), quick)?;
    for (i, old, png) in kept {
        let name = file_name(i);
        let path = out_dir.join(&name);
        if name != old.name {
            std::fs::write(&path, &png)?;
        }
        out[i] = Some(RenderedPage { png, path });
    }
    let list: Vec<_> = (0..)
        .zip(prints.iter().zip(&out))
        .filter_map(|(i, (print, page))| {
            let hash = blake3::hash(&page.as_ref()?.png).to_hex().to_string();
            let name = file_name(i);
            Some((print, same::Drawn { hash, name }))
        })
        .collect();
    // Only makes the next time quicker.
    if let Err(e) = same::save(out_dir, &list) {
        tracing::warn!(error = %e, "could not remember which pages were drawn");
    }
    Ok(out)
}

/// Forget what the pictures in a folder were drawn from, so that nothing is left in it.
pub fn forget_drawn(folder: &Path) {
    let _ = std::fs::remove_file(folder.join(same::LIST));
}

fn file_name(page: usize) -> String {
    format!("p{}.png", page + 1)
}

fn open(pdf: Vec<u8>) -> Result<Pdf> {
    Pdf::new(pdf).map_err(|e| anyhow!("could not open PDF: {e:?}"))
}

fn draw(
    pdf: &Pdf,
    out_dir: &Path,
    only: Option<&[usize]>,
    quick: bool,
) -> Result<Vec<Option<RenderedPage>>> {
    std::fs::create_dir_all(out_dir)?;
    let cache = RenderCache::new();
    let interp = interpreter_settings();
    let mut out = vec![];
    for (i, page) in pdf.pages().iter().enumerate() {
        if only.is_some_and(|o| !o.contains(&i)) {
            out.push(None);
            continue;
        }
        let png = png_of(page, &cache, &interp, quick)?;
        let path = out_dir.join(file_name(i));
        std::fs::write(&path, &png)?;
        out.push(Some(RenderedPage { png, path }));
    }
    Ok(out)
}

/// One page (from 0) of a PDF as a PNG, without keeping it.
pub fn page(pdf_bytes: Vec<u8>, index: usize) -> Result<Vec<u8>> {
    let pdf = open(pdf_bytes)?;
    let pages = pdf.pages();
    let page = pages
        .get(index)
        .ok_or_else(|| anyhow!("the PDF has no page {}", index + 1))?;
    png_of(page, &RenderCache::new(), &interpreter_settings(), true)
}

fn png_of<'a>(
    page: &'a Page<'a>,
    cache: &RenderCache<'a>,
    interp: &InterpreterSettings,
    quick: bool,
) -> Result<Vec<u8>> {
    let (w, h) = page.render_dimensions();
    let scale = (TARGET_WIDTH / w.max(1.0)).min(MAX_HEIGHT / h.max(1.0));
    let pixmap = render(
        page,
        cache,
        interp,
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    if quick {
        // The paper is white, so nothing shines through.
        crate::prep::encode_quick(&crate::prep::Rgb {
            width: pixmap.width() as usize,
            height: pixmap.height() as usize,
            data: pixmap.data().iter().flat_map(|p| [p.r, p.g, p.b]).collect(),
        })
    } else {
        pixmap
            .into_png()
            .map_err(|e| anyhow!("could not encode page image: {e:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Document, Object, Stream, dictionary};

    #[test]
    fn one_page_is_drawn_like_all_of_them() {
        let bytes = pdf(&[20, 90], "", 100, 0);
        let dir = tempfile::tempdir().unwrap();
        let all = draw(&open(bytes.clone()).unwrap(), dir.path(), None, true).unwrap();
        let second = all[1].as_ref().unwrap().png.clone();
        assert!(page(bytes.clone(), 1).unwrap() == second);
        assert!(page(bytes.clone(), 0).unwrap() != second);
        assert!(page(bytes, 2).is_err());
    }

    /// Pages that each draw a line of their own and a picture they share, with `first` objects in
    /// front so that all numbers are different. The width comes from the group of pages.
    fn pdf(lines: &[i64], shared: &str, width: i64, first: usize) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        for _ in 0..first {
            doc.add_object(Object::Null);
        }
        let group = doc.new_object_id();
        let form = dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
        };
        let form = doc.add_object(Stream::new(form, shared.as_bytes().to_vec()));
        let mut kids: Vec<Object> = vec![];
        for line in lines {
            let content = format!("5 w 10 10 m 90 {line} l S /Shared Do");
            let content = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
            // A link to the page before, which must not count as a part of this one.
            let link = dictionary! {
                "Type" => "Annot", "Subtype" => "Link", "Dest" => vec![kids.last().cloned().unwrap_or(group.into())],
            };
            let page = dictionary! {
                "Type" => "Page", "Parent" => group, "Contents" => content, "Annots" => vec![link.into()],
                "Resources" => dictionary! { "XObject" => dictionary! { "Shared" => form } },
            };
            kids.push(doc.add_object(page).into());
        }
        let count = kids.len() as i64;
        let pages = dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => count,
            "MediaBox" => vec![0.into(), 0.into(), width.into(), 100.into()],
        };
        doc.objects.insert(group, pages.into());
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => group });
        doc.trailer.set("Root", root);
        let mut out = vec![];
        doc.save_to(&mut out).unwrap();
        out
    }

    /// How many of the pages have the same fingerprint as a page of the PDF before.
    fn known(before: &[u8], after: &[u8]) -> usize {
        let before = same::fingerprints(before).unwrap();
        let after = same::fingerprints(after).unwrap();
        after.iter().filter(|p| before.contains(p)).count()
    }

    #[test]
    fn knows_the_pages_that_look_the_same() {
        let circle = "1 0 0 RG 20 20 30 30 re S";
        let old = pdf(&[10, 20, 30], circle, 100, 0);
        assert_eq!(known(&old, &pdf(&[10, 20, 30], circle, 100, 7)), 3);
        assert_eq!(known(&old, &pdf(&[5, 10, 25, 30], circle, 100, 2)), 2);
        // Something every page uses.
        assert_eq!(known(&old, &pdf(&[10, 20, 30], "", 100, 0)), 0);
        assert_eq!(known(&old, &pdf(&[10, 20, 30], circle, 120, 0)), 0);
    }

    #[test]
    fn draws_only_what_changed_and_looks_the_same() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (folder, all) = (dir.path().join("a"), dir.path().join("b"));
        let square = "20 20 30 30 re S";
        render_changed(
            pdf(&[10, 20, 30, 40], square, 100, 0),
            &folder,
            &[0, 1, 2, 3],
            false,
        )?;
        // A page in front, one that changed, one less at the end, and one that needs no picture.
        let new = pdf(&[5, 10, 25, 30], square, 100, 3);
        let again = render_changed(new.clone(), &folder, &[0, 1, 2, 3], false)?;
        let whole = render_pages(new.clone(), &all, None)?;
        assert_eq!(again.len(), 4);
        for (a, b) in again.iter().zip(&whole) {
            let (a, b) = (a.as_ref().unwrap(), b.as_ref().unwrap());
            assert!(a.png == b.png && std::fs::read(&a.path)? == b.png);
            assert_eq!(a.path.file_name(), b.path.file_name());
        }
        // A picture that was swapped in the meantime isn't trusted.
        std::fs::write(folder.join("p2.png"), b"something else")?;
        let again = render_changed(new, &folder, &[1, 3], false)?;
        assert!(again[0].is_none() && again[2].is_none());
        assert!(again[1].as_ref().unwrap().png == whole[1].as_ref().unwrap().png);
        Ok(())
    }

    #[test]
    fn a_quickly_packed_page_looks_the_same() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let doc = pdf(&[10, 60], "1 0 0 RG 20 20 30 30 re S", 100, 0);
        let small = render_changed(doc.clone(), &dir.path().join("a"), &[0, 1], false)?;
        let quick = render_changed(doc, &dir.path().join("b"), &[0, 1], true)?;
        for (a, b) in small.iter().flatten().zip(quick.iter().flatten()) {
            let (a, b) = (crate::prep::decode(&a.png)?, crate::prep::decode(&b.png)?);
            assert!(a.width == b.width && a.data == b.data && a.data.contains(&0));
        }
        assert_eq!(quick.iter().flatten().count(), 2);
        Ok(())
    }
}
