//! `pdf_extract` keeps the fonts of a page by their names. A part that is drawn on its own, such as the page
//! number that Acrobat adds, has names of its own for its fonts, and the same name can be another font
//! on the page. Then the page reads `!"#$%$&'()`. So this gives the fonts of such parts other names.

use std::collections::{HashMap, HashSet};

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

pub fn repair(doc: &mut Document) {
    let forms: Vec<(ObjectId, Dictionary, Dictionary)> = doc
        .objects
        .iter()
        .filter_map(|(id, o)| {
            let stream = o.as_stream().ok()?;
            if stream.dict.get(b"Subtype").and_then(Object::as_name).ok()? != b"Form" {
                return None;
            }
            let resources = within(doc, &stream.dict, b"Resources")?;
            let fonts = within(doc, resources, b"Font")?;
            Some((*id, resources.clone(), fonts.clone()))
        })
        .collect();
    if forms.is_empty() {
        return;
    }
    // Which fonts each name stands for.
    let mut all: HashMap<Vec<u8>, HashSet<ObjectId>> = HashMap::new();
    let mut add = |fonts: &Dictionary| {
        for (name, font) in fonts {
            all.entry(name.clone())
                .or_default()
                .extend(font.as_reference().ok());
        }
    };
    for page in doc.page_iter() {
        let (own, above) = doc.get_page_resources(page).unwrap_or_default();
        let above = above.iter().filter_map(|id| doc.get_dictionary(*id).ok());
        for resources in own.into_iter().chain(above) {
            within(doc, resources, b"Font")
                .into_iter()
                .for_each(&mut add);
        }
    }
    forms.iter().for_each(|(_, _, fonts)| add(fonts));
    for (id, mut resources, fonts) in forms {
        let is_other = |name: &[u8]| all.get(name).is_some_and(|fonts| fonts.len() > 1);
        if !fonts.iter().any(|(name, _)| is_other(name)) {
            continue;
        }
        let Ok(form) = doc.get_object_mut(id).and_then(Object::as_stream_mut) else {
            continue;
        };
        let Some(mut content) = plain(form) else {
            continue;
        };
        let mut renamed = Dictionary::new();
        for (name, font) in fonts {
            let new = [&name[..], format!("-of-{}", id.0).as_bytes()].concat();
            content = with_name(&content, &name, &new);
            renamed.set(new, font);
        }
        resources.set("Font", renamed);
        form.dict.set("Resources", resources);
        form.dict.remove(b"Filter");
        form.dict.remove(b"DecodeParms");
        form.set_content(content);
    }
}

fn within<'a>(doc: &'a Document, from: &'a Dictionary, key: &[u8]) -> Option<&'a Dictionary> {
    doc.dereference(from.get(key).ok()?).ok()?.1.as_dict().ok()
}

fn plain(form: &Stream) -> Option<Vec<u8>> {
    if form.dict.has(b"Filter") {
        form.decompressed_content().ok()
    } else {
        Some(form.content.clone())
    }
}

/// "/TT0 8 Tf" with another name for the font.
fn with_name(content: &[u8], name: &[u8], new: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len());
    let mut rest = content;
    while let Some(at) = rest.iter().position(|b| *b == b'/') {
        let (before, after) = rest.split_at(at + 1);
        out.extend_from_slice(before);
        let behind = after.strip_prefix(name);
        rest = match behind {
            Some(behind) if behind.first().is_none_or(u8::is_ascii_whitespace) => {
                out.extend_from_slice(new);
                behind
            }
            _ => after,
        };
    }
    out.extend_from_slice(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    #[test]
    fn only_whole_names_are_changed() {
        let content = b"BT /TT0 8 Tf (1/2) Tj /TT01 9 Tf/TT0\n7 Tf";
        let wanted = b"BT /X 8 Tf (1/2) Tj /TT01 9 Tf/X\n7 Tf";
        assert_eq!(with_name(content, b"TT0", b"X"), wanted);
    }

    #[test]
    fn a_part_of_a_page_has_its_own_fonts() {
        let mut doc = Document::with_version("1.5");
        let font = |doc: &mut Document, to: &str| {
            let list = format!(
                "1 begincodespacerange <00> <ff> endcodespacerange 1 beginbfchar <41> <{to}> endbfchar"
            );
            let list = doc.add_object(Stream::new(Dictionary::new(), list.into_bytes()));
            doc.add_object(dictionary! {
                "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "Arial",
                "FirstChar" => 65, "LastChar" => 65, "Widths" => vec![600.into()], "ToUnicode" => list,
            })
        };
        let (own, other) = (font(&mut doc, "0062"), font(&mut doc, "0063"));
        let of = |font: ObjectId| dictionary! { "Font" => dictionary! { "F1" => font } };
        let form = doc.add_object(Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form", "Resources" => of(other) },
            b"BT /F1 9 Tf 50 700 Td (A) Tj ET".to_vec(),
        ));
        let content = b"/Fm0 Do BT /F1 9 Tf 50 600 Td (A) Tj ET".to_vec();
        let content = doc.add_object(Stream::new(Dictionary::new(), content));
        let mut resources = of(own);
        resources.set("XObject", dictionary! { "Fm0" => form });
        let pages = doc.new_object_id();
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages, "Contents" => content, "Resources" => resources,
            "MediaBox" => vec![0.into(), 0.into(), 600.into(), 800.into()],
        });
        let all = dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
        doc.objects.insert(pages, all.into());
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", root);
        let mut pdf = vec![];
        doc.save_to(&mut pdf).unwrap();
        let text = crate::pdftext::pages(&pdf).unwrap().remove(0);
        assert_eq!(text.split_whitespace().collect::<Vec<_>>(), ["c", "b"]);
    }
}
