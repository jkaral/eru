//! Leaving only the hidden text on a page: what a note app made of the handwriting.

use std::collections::HashMap;

use lopdf::{
    Document, Object, ObjectId, Stream,
    content::{Content, Operation},
};

use super::resolve;

/// Draws something, or says where. Without these, the text is read much faster.
const DRAWING: [&str; 24] = [
    "m", "l", "c", "v", "y", "h", "re", "S", "s", "f", "F", "f*", "B", "B*", "b", "b*", "n", "W",
    "W*", "sh", "BI", "ID", "EI", "d0",
];

/// Take everything from this page that isn't hidden text.
pub fn keep(doc: &mut Document, page: ObjectId) -> lopdf::Result<()> {
    let content = doc.get_and_decode_page_content(page)?;
    let forms = {
        let (direct, ids) = doc.get_page_resources(page)?;
        let inherited = ids.iter().filter_map(|id| doc.get_dictionary(*id).ok());
        let all = direct.into_iter().chain(inherited);
        all.filter_map(|r| r.get(b"XObject").ok())
            .map(|x| resolve(doc, x).clone())
            .next()
    };
    let (content, _) = only(doc, content, forms, 0, 0, &mut HashMap::new())?;
    let content = doc.add_object(Stream::new(Default::default(), content));
    doc.get_object_mut(page)?
        .as_dict_mut()?
        .set("Contents", content);
    Ok(())
}

/// What is left, and whether that has text. `mode` is how text is drawn at the start (3 is hidden),
/// as in `walk`. `done` has the forms that were here before: some are drawn a thousand times.
fn only(
    doc: &mut Document,
    content: Content,
    forms: Option<Object>,
    depth: u8,
    mut mode: i64,
    done: &mut HashMap<ObjectId, bool>,
) -> lopdf::Result<(Vec<u8>, bool)> {
    let mut saved = vec![];
    let mut kept: Vec<Operation> = vec![];
    let mut has_text = false;
    for op in content.operations {
        let first = op.operands.first();
        match op.operator.as_str() {
            "q" => saved.push(mode),
            "Q" => mode = saved.pop().unwrap_or(mode),
            "Tr" => mode = first.and_then(|o| o.as_i64().ok()).unwrap_or(0),
            "Tj" | "'" | "\"" | "TJ" if mode != 3 => continue,
            "Tj" | "'" | "\"" | "TJ" => has_text = true,
            "Do" => {
                let all = forms.as_ref().and_then(|f| f.as_dict().ok());
                let name = first.and_then(|o| o.as_name().ok());
                let form = name.and_then(|n| all?.get(n).ok()?.as_reference().ok());
                let Some(form) = form.filter(|_| depth < 4) else {
                    continue;
                };
                let is_kept = match done.get(&form) {
                    Some(&is_kept) => is_kept,
                    None => {
                        let is_kept = keep_in(doc, form, forms.as_ref(), depth + 1, mode, done)?;
                        done.insert(form, is_kept);
                        is_kept
                    }
                };
                if !is_kept {
                    continue;
                }
                has_text = true;
            }
            name if DRAWING.contains(&name) => continue,
            _ => {}
        }
        kept.push(op);
    }
    Ok((Content { operations: kept }.encode()?, has_text))
}

/// Is there hidden text in this form?
fn keep_in(
    doc: &mut Document,
    form: ObjectId,
    around: Option<&Object>,
    depth: u8,
    mode: i64,
    done: &mut HashMap<ObjectId, bool>,
) -> lopdf::Result<bool> {
    let stream = doc.get_object(form)?.as_stream()?;
    if stream.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Form") {
        return Ok(false);
    }
    let data = stream
        .decompressed_content()
        .unwrap_or_else(|_| stream.content.clone());
    let own = stream.dict.get(b"Resources").ok();
    let own = own.and_then(|r| resolve(doc, r).as_dict().ok()?.get(b"XObject").ok());
    let forms = own.map(|x| resolve(doc, x)).or(around).cloned();
    let (content, has_text) = only(doc, Content::decode(&data)?, forms, depth, mode, done)?;
    let stream = doc.get_object_mut(form)?.as_stream_mut()?;
    stream.dict.remove(b"Filter");
    stream.dict.remove(b"DecodeParms");
    stream.set_content(content);
    Ok(has_text)
}
