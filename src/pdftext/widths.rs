//! `pdf_extract` reads one of the two ways to say how wide the signs of a font are wrong. It takes
//! them for signs without a width then, and sees a gap behind each one: "brack ets". Chrome writes
//! its PDFs that way. So this writes those widths the other way before it reads the page. Nor does it
//! know the scale of fonts whose signs are drawings.

use lopdf::{Dictionary, Document, Object};

/// More signs than this don't fit in a font.
const MOST: i64 = 65_536;

pub fn repair(doc: &mut Document) {
    let mut lists = vec![];
    for (id, object) in &doc.objects {
        let Ok(font) = object.as_dict() else { continue };
        let Ok(widths) = font.get(b"W").and_then(|w| doc.dereference(w)) else {
            lists.extend(drawn(doc, font).map(|list| (*id, "Widths", list)));
            continue;
        };
        let kind = font.get(b"Subtype").and_then(Object::as_name);
        if !kind.is_ok_and(|k| k.starts_with(b"CIDFont")) {
            continue;
        }
        if let Some(list) = widths.1.as_array().ok().and_then(|w| one_by_one(doc, w)) {
            lists.push((*id, "W", list));
        }
    }
    for (id, key, list) in lists {
        if let Ok(font) = doc.get_object_mut(id).and_then(Object::as_dict_mut) {
            font.set(key, list);
        }
    }
}

/// The widths of a font whose signs are drawings, in thousandths like everywhere else. Such a font has a
/// scale of its own, and older LaTeX files are full of them. Without it all signs are thin: "Massac h usetts".
fn drawn(doc: &Document, font: &Dictionary) -> Option<Vec<Object>> {
    if font.get(b"Subtype").and_then(Object::as_name).ok()? != b"Type3" {
        return None;
    }
    let list = |key| doc.dereference(font.get(key).ok()?).ok()?.1.as_array().ok();
    let number = |o: &Object| doc.dereference(o).ok()?.1.as_float().ok();
    let scale = number(list(b"FontMatrix")?.first()?)?.abs() * 1000.0;
    if !(0.001..=100_000.0).contains(&scale) || (scale - 1.0).abs() < 0.001 {
        return None;
    }
    let widths = list(b"Widths")?.iter();
    widths
        .map(|w| Some(Object::Real(number(w)? * scale)))
        .collect()
}

/// "19 25 636", which stands for the signs 19 to 25, as "19 [636 636 636 636 636 636 636]". `None`
/// when nothing has to change.
fn one_by_one(doc: &Document, widths: &[Object]) -> Option<Vec<Object>> {
    let (mut out, mut left, mut at) = (vec![], MOST, 0);
    while let [first, next, ..] = &widths[at..] {
        if matches!(doc.dereference(next).ok()?.1, Object::Array(_)) {
            out.extend([first.clone(), next.clone()]);
            at += 2;
            continue;
        }
        let (from, to) = (first.as_i64().ok()?, next.as_i64().ok()?);
        let count = to.checked_sub(from)?.checked_add(1)?.max(0);
        left -= count.min(MOST);
        if left < 0 {
            return None;
        }
        out.extend([
            first.clone(),
            Object::Array(vec![widths.get(at + 2)?.clone(); count as usize]),
        ]);
        at += 3;
    }
    (left < MOST).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_of_drawings_has_a_scale_of_its_own() {
        let doc = Document::with_version("1.5");
        let font = |kind: &str, scale: f32| {
            let matrix: Vec<Object> = [scale, 0.0, 0.0, scale, 0.0, 0.0]
                .map(Object::Real)
                .to_vec();
            let widths = Object::Array(vec![50.into(), Object::Real(62.5)]);
            let kind = Object::Name(kind.into());
            Dictionary::from_iter([
                ("Subtype", kind),
                ("FontMatrix", matrix.into()),
                ("Widths", widths),
            ])
        };
        let wanted = vec![Object::Real(500.0), Object::Real(625.0)];
        assert_eq!(drawn(&doc, &font("Type3", 0.01)), Some(wanted));
        assert_eq!(drawn(&doc, &font("Type3", 0.001)), None);
        assert_eq!(drawn(&doc, &font("Type3", 0.0)), None);
        assert_eq!(drawn(&doc, &font("Type1", 0.01)), None);
    }

    #[test]
    fn writes_a_range_as_a_list() {
        let doc = Document::with_version("1.5");
        let list: Vec<Object> = vec![3.into(), Object::Array(vec![500.into()])];
        assert_eq!(one_by_one(&doc, &list), None);
        let mut range = list.clone();
        range.extend([19.into(), 21.into(), 636.into()]);
        let mut same = list;
        same.extend([19.into(), Object::Array(vec![636.into(); 3])]);
        assert_eq!(one_by_one(&doc, &range), Some(same));
        // Not what it should be.
        assert_eq!(one_by_one(&doc, &[1.into(), 2.into()]), None);
    }
}
