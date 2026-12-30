//! `pdf_extract` doesn't tell about every line that is drawn. It leaves out shapes filled the
//! other way ("f*"), which is how Word draws the bar of a fraction, and tiny pictures of one dot
//! that are stretched into a bar, which is how older LaTeX does it. So this writes them the way it
//! knows before it reads the page.

use lopdf::{Document, Object, Stream};

pub fn repair(doc: &mut Document) {
    for page in doc.get_pages().into_values() {
        let Ok(content) = doc.get_page_content(page) else {
            continue;
        };
        if let Some(content) = plain(&content) {
            let content = doc.add_object(Stream::new(Default::default(), content));
            if let Ok(page) = doc.get_object_mut(page).and_then(Object::as_dict_mut) {
                page.set("Contents", content);
            }
        }
    }
}

/// `None` when nothing has to change.
fn plain(content: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![];
    let mut done = 0;
    let mut at = 0;
    while let Some(&byte) = content.get(at) {
        let starts = at == 0 || content[at - 1].is_ascii_whitespace();
        let rest = &content[at..];
        let long = match byte {
            b'f' if starts && is_filled(&content[..at], rest) => Some(2),
            b'B' if starts => dot(rest),
            _ => None,
        };
        let Some(long) = long else {
            at += 1;
            continue;
        };
        out.extend_from_slice(&content[done..at]);
        out.extend_from_slice(if byte == b'f' { b"f" } else { b"0 0 1 1 re f" });
        at += long;
        done = at;
    }
    (done > 0).then(|| {
        out.extend_from_slice(&content[done..]);
        out
    })
}

/// Is this "f*" behind a shape? Then it isn't a word on the page.
fn is_filled(before: &[u8], rest: &[u8]) -> bool {
    let ends = rest.get(2).is_none_or(u8::is_ascii_whitespace);
    let before = before.trim_ascii_end();
    let shape = |s: &&[u8]| before.ends_with(s);
    ends && rest.starts_with(b"f*") && [&b" re"[..], b" l", b" c", b"h"].iter().any(shape)
}

/// How long the picture is that starts here, if it's a single dot.
fn dot(rest: &[u8]) -> Option<usize> {
    let rest = &rest[..rest.len().min(160)];
    let data = rest
        .windows(4)
        .position(|w| w[0].is_ascii_whitespace() && &w[1..3] == b"ID")?;
    let about = str::from_utf8(&rest[..data]).ok()?.replace('/', " /");
    let words: Vec<&str> = about.split_whitespace().collect();
    let says = |names: [&str; 2], what: &str| {
        let mut pairs = words.windows(2);
        pairs.any(|w| names.contains(&w[0]) && w[1] == what)
    };
    let one = says(["/W", "/Width"], "1") && says(["/H", "/Height"], "1");
    if words.first() != Some(&"BI") || !one || !says(["/IM", "/ImageMask"], "true") {
        return None;
    }
    // One byte that can be anything, and sometimes a new line.
    let end = rest
        .get(data + 5..)?
        .windows(2)
        .take(4)
        .position(|w| w == b"EI")?;
    Some(data + 5 + end + 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(content: &[u8]) -> String {
        let plain = plain(content).unwrap_or_else(|| content.to_vec());
        String::from_utf8_lossy(&plain).into_owned()
    }

    #[test]
    fn bars_are_drawn_the_way_that_is_understood() {
        let word = b"q\n72 700 30 0.6 re\nf*\nQ BT (f* and) Tj ET";
        assert_eq!(read(word), "q\n72 700 30 0.6 re\nf\nQ BT (f* and) Tj ET");
        let latex =
            b"q 373.2 0 0 -4.8 14 56 cm\nBI\n/IM true\n/W 1\n/H 1\n/BPC 1\nID \x00\nEI Q\nq";
        assert_eq!(read(latex), "q 373.2 0 0 -4.8 14 56 cm\n0 0 1 1 re f Q\nq");
        let picture = b"BI\n/IM true/W 8/H 1\nID \x00\nEI Q";
        assert_eq!(plain(picture), None);
        assert_eq!(plain(b"(BI f* ID) Tj\nBI"), None);
    }
}
