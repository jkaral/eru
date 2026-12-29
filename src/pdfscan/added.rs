//! What someone added to a PDF in Preview, Acrobat, Edge or a tablet app: text boxes, comments and
//! pen strokes, and what they filled in on a worksheet. A PDF keeps those apart from the page itself, so they aren't in its text.

use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat, decode_text_string};

use super::resolve;

/// In front of a comment, which isn't visible on the page.
pub const COMMENT: &str = "Comment: ";
/// Fewer strokes than this underline something or tick it off.
const WORDS: usize = 4;
/// Hidden, and not for the screen.
const UNSEEN: i64 = 1 << 1 | 1 << 5;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Added {
    /// Every text box and comment.
    pub text: Vec<String>,
    /// There is handwriting that nothing in the file spells out.
    pub by_hand: bool,
}

pub fn scan(doc: &Document, page: ObjectId) -> Added {
    let mut out = Added::default();
    let mut strokes = 0;
    let all = doc.get_dictionary(page).and_then(|p| p.get(b"Annots"));
    let all = all.ok().and_then(|a| resolve(doc, a).as_array().ok());
    for note in all.into_iter().flatten() {
        let Ok(note) = resolve(doc, note).as_dict() else {
            continue;
        };
        if number(doc, note, b"F").is_some_and(|f| f as i64 & UNSEEN != 0) {
            continue;
        }
        let kind = note.get(b"Subtype").and_then(Object::as_name);
        match kind.unwrap_or_default() {
            b"Widget" => out.text.extend(filled_in(doc, note)),
            // Links and sounds say nothing, and a pop-up repeats the comment it shows.
            b"Link" | b"Popup" | b"Screen" | b"Movie" | b"Sound" | b"FileAttachment"
            | b"Watermark" | b"PrinterMark" => {}
            b"FreeText" => out.text.extend(words(doc, note)),
            kind => {
                out.text
                    .extend(words(doc, note).map(|w| format!("{COMMENT}{w}")));
                // A marker is see-through. Without "AP", the picture of the page doesn't have it.
                let drawn = kind == b"Ink" && note.has(b"AP");
                if drawn && number(doc, note, b"CA").is_none_or(|ca| ca > 0.9) {
                    strokes += written(doc, note);
                }
            }
        }
    }
    out.by_hand = strokes >= WORDS;
    out
}

/// What it says, in one line.
fn words(doc: &Document, note: &Dictionary) -> Option<String> {
    line(resolve(doc, note.get(b"Contents").ok()?))
}

/// What is in a field of a form, unless it's a password. A field that is in several places says
/// it one step up.
fn filled_in(doc: &Document, field: &Dictionary) -> Option<String> {
    const PASSWORD: i64 = 1 << 13;
    let up = field.get(b"Parent").ok().map(|p| resolve(doc, p));
    let up = up.and_then(|p| p.as_dict().ok());
    let find = |key: &[u8]| {
        let own = field.get(key).ok().or_else(|| up?.get(key).ok())?;
        Some(resolve(doc, own))
    };
    let kind = find(b"FT")?.as_name().ok()?;
    let hidden = find(b"Ff").is_some_and(|f| f.as_i64().is_ok_and(|f| f & PASSWORD != 0));
    // The others are buttons and signatures.
    if hidden || !matches!(kind, b"Tx" | b"Ch") {
        return None;
    }
    line(find(b"V")?)
}

fn line(text: &Object) -> Option<String> {
    let mut text = text.as_str().ok()?.to_vec();
    if !text.starts_with(b"\xFE\xFF") {
        // `decode_text_string` leaves out new lines in text that isn't UTF-16.
        for b in text.iter_mut().filter(|b| matches!(**b, b'\r' | b'\n')) {
            *b = b' ';
        }
    }
    let text = decode_text_string(&Object::String(text, StringFormat::Literal)).ok()?;
    let text = text.replace('\0', "");
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
}

/// How many strokes could be writing. A long flat one underlines something.
fn written(doc: &Document, note: &Dictionary) -> usize {
    let list = note.get(b"InkList").ok();
    let list = list.and_then(|l| resolve(doc, l).as_array().ok());
    let could_be = |stroke: &&Object| {
        let Ok(points) = resolve(doc, stroke).as_array() else {
            return false;
        };
        let side = |skip: usize| {
            let all = points.iter().skip(skip).step_by(2);
            let (low, high) = all
                .filter_map(|p| resolve(doc, p).as_float().ok())
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), p| {
                    (low.min(p), high.max(p))
                });
            high - low
        };
        let (width, height) = (side(0), side(1));
        width.is_finite() && (width < 40.0 || height > width * 0.15)
    };
    list.map_or(0, |l| l.iter().filter(could_be).count())
}

fn number(doc: &Document, note: &Dictionary, key: &[u8]) -> Option<f32> {
    resolve(doc, note.get(key).ok()?).as_float().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, text_string};

    fn page(notes: Vec<Dictionary>) -> Added {
        let mut doc = Document::with_version("1.5");
        // Some apps write them in the list itself, others somewhere else.
        let notes: Vec<Object> = notes
            .into_iter()
            .enumerate()
            .map(|(i, n)| {
                if i % 2 == 0 {
                    n.into()
                } else {
                    doc.add_object(n).into()
                }
            })
            .collect();
        let page = doc.add_object(dictionary! { "Annots" => notes });
        scan(&doc, page)
    }

    fn ink(strokes: usize, height: i64) -> Dictionary {
        let stroke: Object = vec![10.into(), 10.into(), 110.into(), (10 + height).into()].into();
        dictionary! { "Subtype" => "Ink", "AP" => Object::Null, "InkList" => vec![stroke; strokes] }
    }

    #[test]
    fn text_boxes_and_comments_are_found() {
        let says = |kind: &str, text: &str| {
            dictionary! { "Subtype" => Object::Name(kind.into()), "Contents" => text_string(text) }
        };
        let mut hidden = says("Text", "hidden");
        hidden.set("F", 2);
        let found = page(vec![
            says("FreeText", "ATP goes\rin here"),
            says("Text", "Ask about this ??"),
            says("Highlight", "Schrödinger, Ψ"),
            says("Highlight", " "),
            says("Popup", "Ask about this ??"),
            says("Link", "https://example.com"),
            hidden,
        ]);
        assert_eq!(
            found.text,
            [
                "ATP goes in here",
                "Comment: Ask about this ??",
                "Comment: Schrödinger, Ψ"
            ]
        );
        assert!(!found.by_hand);
        assert_eq!(page(vec![]), Added::default());
    }

    #[test]
    fn answers_on_a_worksheet_are_found() {
        let field = |kind: &str, value: &str| {
            dictionary! {
                "Subtype" => "Widget", "FT" => Object::Name(kind.into()), "V" => text_string(value)
            }
        };
        let mut secret = field("Tx", "secret");
        secret.set("Ff", 1 << 13);
        let up = dictionary! { "FT" => "Tx", "V" => text_string("mitosis") };
        let found = page(vec![
            field("Tx", "42 J"),
            field("Btn", "Yes"),
            field("Tx", ""),
            secret,
            dictionary! { "Subtype" => "Widget", "Parent" => up },
        ]);
        assert_eq!(found.text, ["42 J", "mitosis"]);
    }

    #[test]
    fn writing_is_not_underlining() {
        assert!(page(vec![ink(3, 30), ink(3, 30)]).by_hand);
        assert!(!page(vec![ink(2, 30)]).by_hand, "a tick");
        assert!(!page(vec![ink(20, 3)]).by_hand, "underlined");
        let mut marker = ink(20, 30);
        marker.set("CA", 0.4);
        assert!(!page(vec![marker]).by_hand, "a marker");
        let empty = dictionary! { "Subtype" => "Ink", "AP" => Object::Null, "InkList" => vec![Object::Null; 9] };
        assert!(!page(vec![empty]).by_hand);
    }
}
