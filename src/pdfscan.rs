//! Looking inside PDF pages: how much text is visible, and how much is hidden.
//!
//! Goodnotes (and iOS scanning) store handwriting recognition as *invisible* text on top of
//! the ink. Its quality is poor for handwriting, so a page whose text is mostly invisible is
//! sent to eru's own handwriting reader, keeping the hidden text as a fallback.

pub mod added;
pub mod hidden;

use added::Added;
use lopdf::{Document, Object, ObjectId, content::Content};

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct TextAmounts {
    /// Characters drawn normally (typed text).
    pub visible: usize,
    /// Characters drawn with render mode 3 (invisible): OCR layers.
    pub invisible: usize,
    /// Images drawn on the page (a scanned page is one big image).
    pub images: usize,
}

impl TextAmounts {
    /// Should this page go to the handwriting reader?
    pub fn needs_reading(&self) -> bool {
        // A scanned document with a full OCR layer (e.g. an article imported into Goodnotes)
        // already has good text.
        let scanned_with_ocr = self.images > 0 && self.invisible >= 300 && self.visible < 300;
        !scanned_with_ocr && (self.visible < 30 || self.invisible >= 20)
    }

    /// Is most of the text here what a note app made of the handwriting?
    pub fn is_rough(&self) -> bool {
        self.invisible > self.visible
    }

    /// Is there a lot of typed text, and some of the other kind too?
    pub fn is_mixed(&self) -> bool {
        self.invisible >= 20 && !self.is_rough()
    }
}

/// Text amounts for every page, in page order, and what someone added to it. Pages that can't be
/// read count as empty.
pub fn scan(bytes: &[u8]) -> Vec<(TextAmounts, Added)> {
    let Ok(mut doc) = Document::load_mem(bytes) else {
        return vec![];
    };
    let locked = doc.is_encrypted() && doc.decrypt("").is_err();
    doc.get_pages()
        .values()
        .map(|&id| {
            let added = if locked {
                Added::default()
            } else {
                added::scan(&doc, id)
            };
            (scan_page(&doc, id), added)
        })
        .collect()
}

fn scan_page(doc: &Document, page: ObjectId) -> TextAmounts {
    let mut out = TextAmounts::default();
    let Ok(content) = doc.get_and_decode_page_content(page) else {
        return out;
    };
    // Resources can sit on the page itself or be inherited/referenced.
    let xobjects = doc.get_page_resources(page).ok().and_then(|(direct, ids)| {
        direct
            .and_then(|r| r.get(b"XObject").ok())
            .cloned()
            .or_else(|| {
                ids.iter()
                    .filter_map(|id| doc.get_dictionary(*id).ok())
                    .find_map(|r| r.get(b"XObject").ok().cloned())
            })
    });
    walk(doc, &content, xobjects.as_ref(), &mut out, 0, 0);
    out
}

fn walk(
    doc: &Document,
    content: &Content,
    xobjects: Option<&Object>,
    out: &mut TextAmounts,
    depth: u8,
    // How text is drawn at the start (3 = invisible). A form begins like the page around it.
    mut mode: i64,
) {
    let mut saved = vec![];
    for op in &content.operations {
        match op.operator.as_str() {
            "q" => saved.push(mode),
            "Q" => mode = saved.pop().unwrap_or(mode),
            "Tr" => {
                mode = op
                    .operands
                    .first()
                    .and_then(|o| o.as_i64().ok())
                    .unwrap_or(0)
            }
            "Tj" | "'" | "\"" | "TJ" => {
                let n: usize = op.operands.iter().map(string_len).sum();
                if mode == 3 {
                    out.invisible += n;
                } else {
                    out.visible += n;
                }
            }
            "Do" if depth < 4 => {
                let Some(name) = op.operands.first().and_then(|o| o.as_name().ok()) else {
                    continue;
                };
                let Some(stream) = xobjects
                    .and_then(|x| resolve(doc, x).as_dict().ok())
                    .and_then(|d| d.get(name).ok())
                    .and_then(|o| resolve(doc, o).as_stream().ok())
                else {
                    continue;
                };
                match stream.dict.get(b"Subtype").and_then(|s| s.as_name()).ok() {
                    Some(b"Form") => {}
                    Some(b"Image") => {
                        out.images += 1;
                        continue;
                    }
                    _ => continue,
                }
                let Ok(data) = stream
                    .decompressed_content()
                    .or_else(|_| Ok::<_, lopdf::Error>(stream.content.clone()))
                else {
                    continue;
                };
                let Ok(inner) = Content::decode(&data) else {
                    continue;
                };
                let inner_x = stream
                    .dict
                    .get(b"Resources")
                    .ok()
                    .and_then(|r| resolve(doc, r).as_dict().ok())
                    .and_then(|r| r.get(b"XObject").ok())
                    .cloned();
                let xobjects = inner_x.as_ref().or(xobjects);
                walk(doc, &inner, xobjects, out, depth + 1, mode);
            }
            _ => {}
        }
    }
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(o),
        _ => o,
    }
}

fn string_len(o: &Object) -> usize {
    match o {
        Object::String(s, _) => s.len(),
        Object::Array(a) => a.iter().map(string_len).sum(),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Stream, dictionary};

    #[test]
    fn typed_fixture_is_visible_text() {
        let bytes = std::fs::read("tests/fixtures/hello.pdf").unwrap();
        let pages = scan(&bytes);
        assert_eq!(pages.len(), 1);
        assert!(pages[0].0.visible >= 10, "{:?}", pages[0]);
        assert_eq!(pages[0].0.invisible, 0);
    }

    /// A one-page PDF that draws this, with a form called `F` it can use.
    fn scan_drawing(page: &str, form: &str) -> TextAmounts {
        scan(&drawing(page, form))[0].0
    }

    fn drawing(page: &str, form: &str) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let form = doc.add_object(Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form" },
            form.into(),
        ));
        let content = doc.add_object(Stream::new(dictionary! {}, page.into()));
        let pages = doc.new_object_id();
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages,
            "Contents" => content,
            "Resources" => dictionary! { "XObject" => dictionary! { "F" => form } },
        });
        doc.objects.insert(
            pages,
            dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }.into(),
        );
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", root);
        let mut bytes = vec![];
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn only_what_is_hidden_is_kept() {
        let page = "q BT 3 Tr (one) Tj ET Q BT (typed) Tj ET 3 Tr /F Do (two) Tj";
        let bytes = drawing(page, "(three) Tj 0 Tr (typed) Tj");
        let mut doc = Document::load_mem(&bytes).unwrap();
        let page = doc.get_pages()[&1];
        hidden::keep(&mut doc, page).unwrap();
        let mut kept = vec![];
        doc.save_to(&mut kept).unwrap();
        let amounts = scan(&kept)[0].0;
        assert_eq!((amounts.visible, amounts.invisible), (0, 11));
    }

    #[test]
    fn hidden_text_ends_where_the_page_says() {
        let amounts = |page, form| {
            let a = scan_drawing(page, form);
            (a.visible, a.invisible)
        };
        assert_eq!(
            amounts("q BT 3 Tr (hidden) Tj ET Q BT (typed text) Tj ET", ""),
            (10, 6),
            "text after a hidden layer"
        );
        assert_eq!(
            amounts("3 Tr q 0 Tr (typed) Tj Q (hidden) Tj", ""),
            (5, 6),
            "back to hidden"
        );
        assert_eq!(
            amounts("3 Tr /F Do (hidden) Tj", "(also) Tj 0 Tr (typed) Tj"),
            (5, 10),
            "a form starts like the page around it and changes nothing there"
        );
        assert_eq!(amounts("Q (typed) Tj", ""), (5, 0), "one Q too many");
    }

    #[test]
    fn decides_what_to_read() {
        let page = |visible, invisible, images| TextAmounts {
            visible,
            invisible,
            images,
        };
        assert!(!page(2000, 0, 0).needs_reading(), "typed");
        assert!(page(0, 600, 0).needs_reading(), "Goodnotes handwriting");
        assert!(
            page(2100, 42, 0).needs_reading(),
            "worksheet with written answers"
        );
        assert!(
            page(0, 7, 1).needs_reading(),
            "slides with handwriting on top"
        );
        assert!(
            !page(122, 4753, 1).needs_reading(),
            "scanned article with OCR"
        );
    }
}
