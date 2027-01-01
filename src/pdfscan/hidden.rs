//! Leaving only the hidden text on a page: what a note app made of the handwriting.

use lopdf::{
    Document, Object, ObjectId, Stream,
    content::{Content, Operation},
};

use super::resolve;

/// Take everything from this page that can be seen and is text.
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
    let content = only(doc, content, forms, 0, 0)?;
    let content = doc.add_object(Stream::new(Default::default(), content));
    doc.get_object_mut(page)?
        .as_dict_mut()?
        .set("Contents", content);
    Ok(())
}

/// `mode` is how text is drawn at the start (3 is hidden), as in `walk`.
fn only(
    doc: &mut Document,
    content: Content,
    forms: Option<Object>,
    depth: u8,
    mut mode: i64,
) -> lopdf::Result<Vec<u8>> {
    let mut saved = vec![];
    let mut kept: Vec<Operation> = vec![];
    for op in content.operations {
        let first = op.operands.first();
        match op.operator.as_str() {
            "q" => saved.push(mode),
            "Q" => mode = saved.pop().unwrap_or(mode),
            "Tr" => mode = first.and_then(|o| o.as_i64().ok()).unwrap_or(0),
            "Tj" | "'" | "\"" | "TJ" if mode != 3 => continue,
            "Do" if depth < 4 => {
                let forms = forms.as_ref().and_then(|f| f.as_dict().ok());
                let name = first.and_then(|o| o.as_name().ok());
                let form = name.and_then(|n| forms?.get(n).ok()?.as_reference().ok());
                if let Some(form) = form {
                    keep_in(doc, form, forms.cloned().map(Object::from), depth + 1, mode)?;
                }
            }
            _ => {}
        }
        kept.push(op);
    }
    Content { operations: kept }.encode()
}

fn keep_in(
    doc: &mut Document,
    form: ObjectId,
    around: Option<Object>,
    depth: u8,
    mode: i64,
) -> lopdf::Result<()> {
    let stream = doc.get_object(form)?.as_stream()?;
    if stream.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Form") {
        return Ok(());
    }
    let data = stream
        .decompressed_content()
        .unwrap_or_else(|_| stream.content.clone());
    let own = stream.dict.get(b"Resources").ok();
    let own = own.and_then(|r| resolve(doc, r).as_dict().ok()?.get(b"XObject").ok());
    let forms = own.map(|x| resolve(doc, x).clone()).or(around);
    let content = only(doc, Content::decode(&data)?, forms, depth, mode)?;
    let stream = doc.get_object_mut(form)?.as_stream_mut()?;
    stream.dict.remove(b"Filter");
    stream.dict.remove(b"DecodeParms");
    stream.set_content(content);
    Ok(())
}
