//! Which letters the signs of a font stand for. A PDF says so in a list next to the font, and two kinds of
//! those come out wrong: older programs put words into the list that `pdf_extract` can't read, so it
//! leaves out all of it, and some say that the Greek letters of the font "Symbol" are Latin ones. Either
//! way "ΔG" reads "DG". So this writes those lists again before it reads the page.

use std::collections::HashMap;
use std::fmt::Write;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use super::tex;
use crate::office::in_formula;

pub fn repair(doc: &mut Document) {
    let mut lists: Vec<(ObjectId, Vec<u8>)> = vec![];
    for (id, object) in &doc.objects {
        let Ok(font) = object.as_dict() else { continue };
        if !font
            .get(b"Type")
            .and_then(Object::as_name)
            .is_ok_and(|t| t == b"Font")
        {
            continue;
        }
        let list = font.get(b"ToUnicode").ok().and_then(|list| said(doc, list));
        let single = list.as_deref().and_then(single);
        let list = single.clone().or(list);
        let new = match &list {
            Some(list) if is_symbol(font) && says_latin(list) => Some(in_greek()),
            // Without names next to the font there is nothing better for the signs it doesn't know.
            Some(list) if font.has(b"Encoding") => readable(list).and_then(|list| known(&list)),
            Some(list) => readable(list),
            None => None,
        };
        let new = new.or_else(|| joined(doc, font)).or(single);
        let names = sign_names(doc, font);
        let now = new.as_deref().or(list.as_deref());
        let named = now.and_then(|list| by_name(list, &joined_names(&names)));
        let now = named.as_deref().or(now);
        let signs = tex::signs(font, &names, now);
        let in_tex = (!signs.is_empty()).then(|| {
            let signs = signs.iter().map(|(code, sign)| {
                let letter = format!("{:04x}", u32::from(*sign));
                (*code, letter)
            });
            with(now.unwrap_or(NO_SIGNS), &signs.collect::<Vec<_>>())
        });
        let new = in_tex.or(named).or(new);
        lists.extend(new.map(|new| (*id, new)));
    }
    for (id, list) in lists {
        let list = doc.add_object(Stream::new(Dictionary::new(), list));
        if let Ok(font) = doc.get_object_mut(id).and_then(Object::as_dict_mut) {
            font.set("ToUnicode", list);
        }
    }
}

fn said(doc: &Document, list: &Object) -> Option<Vec<u8>> {
    let stream = doc.dereference(list).ok()?.1.as_stream().ok()?;
    // Without a filter it is there as it is.
    Some(
        stream
            .decompressed_content()
            .unwrap_or_else(|_| stream.content.clone()),
    )
}

/// Where "ff", "fi", "fl", "ffi" and "ffl" are in a font from LaTeX whose signs are drawings. Nothing in the
/// PDF says it, and the usual table has accents there: "the ˝rst".
fn joined(doc: &Document, font: &Dictionary) -> Option<Vec<u8>> {
    if font.get(b"Subtype").and_then(Object::as_name).ok()? != b"Type3" {
        return None;
    }
    let list = |from: &Dictionary, key: &[u8]| {
        let list = doc
            .dereference(from.get(key).ok()?)
            .ok()?
            .1
            .as_array()
            .ok()?;
        Some(list.clone())
    };
    let names = doc
        .dereference(font.get(b"Encoding").ok()?)
        .ok()?
        .1
        .as_dict()
        .ok()?;
    // "/a28" for the sign 28 is the name that programs make up.
    let has = |code: i64| {
        let name = format!("a{code}");
        let all = list(names, b"Differences").unwrap_or_default();
        all.iter()
            .any(|n| n.as_name().is_ok_and(|n| n == name.as_bytes()))
    };
    let first = [0x1b, 0x0b]
        .into_iter()
        .find(|first| (*first..first + 5).any(has))?;
    // A font with both has other signs at the first.
    let first = if first == 0x1b && (0x0b..0x10).any(has) {
        0x0b
    } else {
        first
    };
    let mut out = String::from("1 begincodespacerange\n<00> <ff>\nendcodespacerange\n");
    let letters = [
        "00660066",
        "00660069",
        "0066006c",
        "006600660069",
        "00660066006c",
    ];
    let _ = writeln!(out, "{} beginbfchar", letters.len());
    for (code, letters) in (first..).zip(letters) {
        let _ = writeln!(out, "<{code:02x}> <{letters}>");
    }
    out += "endbfchar\n";
    Some(out.into_bytes())
}

/// How a PDF itself calls the signs of a font.
fn sign_names(doc: &Document, font: &Dictionary) -> HashMap<u8, String> {
    let has = |from: &Dictionary, key: &[u8]| -> Option<Object> {
        Some(doc.dereference(from.get(key).ok()?).ok()?.1.clone())
    };
    let names = has(font, b"Encoding")
        .and_then(|names| has(names.as_dict().ok()?, b"Differences"))
        .and_then(|names| names.as_array().ok().cloned())
        .unwrap_or_default();
    let mut code = 0;
    let mut out = HashMap::new();
    for name in names {
        if let Ok(first) = name.as_i64() {
            code = first;
            continue;
        }
        if let (Ok(code), Ok(name)) = (u8::try_from(code), name.as_name()) {
            out.insert(code, String::from_utf8_lossy(name).into_owned());
        }
        code += 1;
    }
    out
}

/// Those that are called "ff", "fi", "fl", "ffi" and "ffl", with their letters.
fn joined_names(names: &HashMap<u8, String>) -> Vec<(u8, String)> {
    let mut out: Vec<(u8, String)> = names
        .iter()
        .filter(|(_, name)| ["ff", "fi", "fl", "ffi", "ffl"].contains(&name.as_str()))
        .map(|(code, name)| {
            let letters = name.bytes().map(|letter| format!("{letter:04x}"));
            (*code, letters.collect())
        })
        .collect();
    out.sort_unstable();
    out
}

/// The list with the letters of these codes. Some programs write "f" there, or a sign that can't be
/// seen: "eect" in place of "effect", and "frst". `None` when the list has all of them right.
fn by_name(list: &[u8], names: &[(u8, String)]) -> Option<Vec<u8>> {
    let text = String::from_utf8_lossy(list).to_lowercase();
    let text: String = text.split_whitespace().collect();
    let is_wrong =
        |(code, letters): &&(u8, String)| !text.contains(&format!("<{code:02x}><{letters}>"));
    let wrong: Vec<_> = names.iter().filter(is_wrong).cloned().collect();
    (!wrong.is_empty()).then(|| with(list, &wrong))
}

/// A list that knows nothing yet.
const NO_SIGNS: &[u8] = b"1 begincodespacerange\n<00> <ff>\nendcodespacerange\n";

/// The list with these letters behind the others: the last one counts.
fn with(list: &[u8], letters: &[(u8, String)]) -> Vec<u8> {
    let mut more = format!("\n{} beginbfchar\n", letters.len());
    for (code, letters) in letters {
        let _ = writeln!(more, "<{code:02x}> <{letters}>");
    }
    more += "endbfchar\n";
    let end = b"endcmap";
    let at = list.windows(end.len()).rposition(|w| w == end);
    let (before, after) = list.split_at(at.unwrap_or(list.len()));
    [before, more.as_bytes(), after].concat()
}

/// "ABCDEF+SymbolMT" with one byte for each sign.
fn is_symbol(font: &Dictionary) -> bool {
    let name = |key: &[u8]| font.get(key).and_then(Object::as_name).unwrap_or_default();
    let base = String::from_utf8_lossy(name(b"BaseFont")).into_owned();
    let base = base.rsplit(['+', '/']).next().unwrap_or_default();
    let base = base.split([',', '-']).next().unwrap_or_default();
    matches!(base, "Symbol" | "SymbolMT") && matches!(name(b"Subtype"), b"Type1" | b"TrueType")
}

/// Does the list say that a letter is itself? "<61> <62> <0061>" has a and b.
fn says_latin(list: &[u8]) -> bool {
    let list = String::from_utf8_lossy(list).to_lowercase();
    let in_hex = |word: &str| u32::from_str_radix(word, 16).ok();
    list.lines().flat_map(|l| l.split('\r')).any(|line| {
        let codes: Vec<u32> = line
            .split(['<', '>', ' '])
            .filter(|w| !w.is_empty())
            .filter_map(in_hex)
            .collect();
        let is_letter = |code: u32| char::from_u32(code).is_some_and(|c| c.is_ascii_alphabetic());
        match codes[..] {
            [from, to] => from == to && is_letter(from),
            [from, _, to] => from == to && is_letter(from),
            _ => false,
        }
    })
}

fn in_greek() -> Vec<u8> {
    let sign = |code| {
        // The pieces of high brackets keep their place in the font, and `layout.rs` joins them.
        let own = char::from_u32(0xf000 + code)?;
        Some((code, in_formula(own).unwrap_or(own)))
    };
    let signs: Vec<(u32, char)> = (0x20..=0xfe).filter_map(sign).collect();
    let mut list = "1 begincodespacerange\n<00> <ff>\nendcodespacerange\n".to_string();
    // No part may have more.
    for some in signs.chunks(100) {
        let _ = writeln!(list, "{} beginbfchar", some.len());
        for (code, sign) in some {
            let _ = writeln!(list, "<{code:02x}> <{:04x}>", *sign as u32);
        }
        list += "endbfchar\n";
    }
    list.into_bytes()
}

/// The list without "/Registry (Symbol+0) def" between "<<" and ">>". `None` when nothing has to change.
fn readable(list: &[u8]) -> Option<Vec<u8>> {
    let find = |what: &[u8], from: usize| {
        let rest = list.get(from..)?;
        rest.windows(what.len())
            .position(|w| w == what)
            .map(|at| from + at)
    };
    let from = find(b"/CIDSystemInfo", 0)?;
    let to = find(b">>", from)?;
    // The words that say what it is called come before the letters.
    let is_before = find(b"begincodespacerange", 0).is_none_or(|at| to < at);
    let has_def = find(b" def", from).is_some_and(|at| at < to);
    (is_before && has_def).then(|| [&list[..from], b"/CIDSystemInfo 0", &list[to + 2..]].concat())
}

/// The list with one letter for a sign that Word on a Mac gives several: the space between two words is a
/// tab, a new line and two spaces there, which tears every line, and a point of a list is "§" and the
/// point. `None` when there are none of those.
fn single(list: &[u8]) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = vec![];
    let mut is_new = false;
    for (n, part) in list.split(|b| *b == b'<').enumerate() {
        if n > 0 {
            out.push(b'<');
        }
        let end = part.iter().position(|b| *b == b'>').unwrap_or(0);
        match one_letter(&part[..end]) {
            Some(letter) => {
                is_new = true;
                out.extend(format!("{letter:04x}").bytes());
                out.extend(&part[end..]);
            }
            None => out.extend(part),
        }
    }
    is_new.then_some(out)
}

/// The one letter that "0009 000d 0020 00a0" and "00a7 f0a7" stand for.
fn one_letter(codes: &[u8]) -> Option<u32> {
    let codes: String = codes
        .iter()
        .filter(|b| !b.is_ascii_whitespace())
        .map(|b| char::from(*b))
        .collect();
    if codes.len() < 8 || !codes.len().is_multiple_of(4) {
        return None;
    }
    let letters: Vec<u32> = codes
        .as_bytes()
        .chunks(4)
        .map(|c| u32::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .collect::<Option<_>>()?;
    match letters[..] {
        [a, b] if b == a | 0xf000 && a < 0x100 => Some(b),
        _ => {
            let is_space = |l: &u32| matches!(l, 0x09 | 0x0a | 0x0d | 0x20 | 0xa0);
            letters.iter().all(is_space).then_some(0x20)
        }
    }
}

/// The list without the signs it says it doesn't know, which it has as "\u{fffd}". The names next to
/// the font are better for those. `None` when it knows no sign at all, or is written in another way.
fn known(list: &[u8]) -> Option<Vec<u8>> {
    let text = String::from_utf8_lossy(list).to_lowercase();
    let mut out = text.split("begincmap").next()?.to_string() + "begincmap\n";
    let (mut rest, mut is_empty) = (text.as_str(), true);
    while let Some(at) = rest.find("beginbf") {
        let (kind, parts) = if rest[at..].starts_with("beginbfchar") {
            ("char", 2)
        } else {
            ("range", 3)
        };
        let part = &rest[at + "beginbf".len() + kind.len()..];
        let end = part.find("endbf")?;
        let signs: Vec<&str> = part[..end]
            .split(['<', '>'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if !signs
            .iter()
            .all(|s| s.chars().all(|c| c.is_ascii_hexdigit()))
            || !signs.len().is_multiple_of(parts)
        {
            return None;
        }
        let mut good: Vec<String> = vec![];
        for signs in signs.chunks(parts).filter(|s| s[parts - 1] != "fffd") {
            let (sign, codes) = signs.split_last()?;
            // A tab or the end of a line, which stands at the end of a line anyway.
            if !matches!(*sign, "0009" | "000a" | "000d") {
                good.push(format!("<{}> <{sign}>", codes.join("> <")));
                continue;
            }
            // Of more than one code, the next ones are the letters behind it.
            let first = u32::from_str_radix(codes[0], 16).ok()?;
            let last = u32::from_str_radix(codes.last()?, 16).ok()?;
            let start = u32::from_str_radix(sign, 16).ok()?;
            for code in first..=last.min(first + 0xff) {
                let letter = match start + code - first {
                    0x09 | 0x0a | 0x0d => 0x20,
                    other => other,
                };
                let code = format!("{code:0width$x}", width = codes[0].len());
                let codes = vec![code; parts - 1].join("> <");
                good.push(format!("<{codes}> <{letter:04x}>"));
            }
        }
        if !good.is_empty() {
            let _ = writeln!(out, "{} beginbf{kind}", good.len());
            for line in good {
                let _ = writeln!(out, "{line}");
            }
            let _ = writeln!(out, "endbf{kind}");
            is_empty = false;
        }
        rest = &part[end..];
    }
    (!is_empty).then(|| out.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_with_words_inside_can_be_read() {
        let list =
            b"begincmap\r/CIDSystemInfo <<\r/Registry (S+0) def\r>> def\r1 begincodespacerange";
        let wanted = b"begincmap\r/CIDSystemInfo 0 def\r1 begincodespacerange".to_vec();
        assert_eq!(readable(list), Some(wanted));
        let good =
            b"/CIDSystemInfo << /Registry (Adobe) /Supplement 0 >> def\n1 begincodespacerange";
        assert_eq!(readable(good), None);
        assert_eq!(readable(b"1 begincodespacerange <00> <ff>"), None);
    }

    #[test]
    fn a_font_of_drawings_has_joined_letters() {
        let doc = Document::with_version("1.5");
        let font = |kind: &str, codes: &[i64]| {
            let names = codes.iter().map(|c| Object::Name(format!("a{c}").into()));
            let names = Dictionary::from_iter([("Differences", Object::Array(names.collect()))]);
            Dictionary::from_iter([
                ("Subtype", Object::Name(kind.into())),
                ("Encoding", Object::Dictionary(names)),
            ])
        };
        let list = |font: &Dictionary| joined(&doc, font).map(|l| String::from_utf8(l).unwrap());
        assert!(
            list(&font("Type3", &[28, 97]))
                .unwrap()
                .contains("<1c> <00660069>")
        );
        assert!(
            list(&font("Type3", &[12, 28, 97]))
                .unwrap()
                .contains("<0c> <00660069>")
        );
        assert_eq!(list(&font("Type3", &[97])), None);
        assert_eq!(list(&font("Type1", &[28, 97])), None);
    }

    #[test]
    fn signs_it_does_not_know_are_left_out() {
        let list = b"begincmap 3 beginbfrange\r<01> <01> <FFFD>\r<41> <5A> <0041>\r<80> <80> <fffd>\rendbfrange\r2 beginbfchar <d5> <2019> <0d> <000D> endbfchar";
        let wanted = "begincmap\n1 beginbfrange\n<41> <5a> <0041>\nendbfrange\n2 beginbfchar\n<d5> <2019>\n<0d> <0020>\nendbfchar\n";
        assert_eq!(known(list), Some(wanted.into()));
        assert_eq!(
            known(b"begincmap 1 beginbfchar <28> <fffd> endbfchar"),
            None
        );
        assert_eq!(
            known(b"begincmap 1 beginbfrange <28> <29> [<0041> <0042>] endbfrange"),
            None
        );
    }

    #[test]
    fn the_name_of_a_sign_says_more_than_a_wrong_list() {
        let names: Vec<Object> = vec![
            11.into(),
            Object::Name("ff".into()),
            Object::Name("fi".into()),
            33.into(),
            Object::Name("exclam".into()),
            Object::Name("fl".into()),
        ];
        let encoding = Dictionary::from_iter([("Differences", Object::Array(names))]);
        let font = Dictionary::from_iter([("Encoding", Object::Dictionary(encoding))]);
        let named = joined_names(&sign_names(&Document::with_version("1.5"), &font));
        let wanted = [(11, "00660066"), (12, "00660069"), (34, "0066006c")];
        assert_eq!(
            named,
            wanted.map(|(code, letters)| (code, letters.to_string()))
        );
        let list = b"1 beginbfchar\n<0C> <0066>\nendbfchar\nendcmap\nend";
        let wanted = "1 beginbfchar\n<0C> <0066>\nendbfchar\n\n2 beginbfchar\n<0b> <00660066>\n<0c> <00660069>\nendbfchar\nendcmap\nend";
        assert_eq!(by_name(list, &named[..2]), Some(wanted.into()));
        assert_eq!(by_name(wanted.as_bytes(), &named[..2]), None);
        assert_eq!(by_name(list, &[]), None);
    }

    #[test]
    fn ends_of_lines_are_spaces() {
        let list = b"begincmap 2 beginbfrange <1e> <1f> <0009> <20> <7a> <0020> endbfrange";
        let wanted = "begincmap\n3 beginbfrange\n<1e> <1e> <0020>\n<1f> <1f> <0020>\n<20> <7a> <0020>\nendbfrange\n";
        assert_eq!(known(list), Some(wanted.into()));
    }

    #[test]
    fn signs_from_word_on_a_mac_are_one_letter() {
        let list = b"/CIDSystemInfo << /Supplement 0 >> def\n2 beginbfchar\n<23><0009 000d 0020 00a0>\n<21><00a7 f0a7>\n<24><00660069>\n<25><0050>\nendbfchar";
        let wanted = b"/CIDSystemInfo << /Supplement 0 >> def\n2 beginbfchar\n<23><0020>\n<21><f0a7>\n<24><00660069>\n<25><0050>\nendbfchar";
        assert_eq!(single(list), Some(wanted.to_vec()));
        assert_eq!(single(wanted), None);
    }

    #[test]
    fn greek_letters_are_no_latin_ones() {
        assert!(says_latin(b"1 beginbfrange\n<61> <62> <0061>\nendbfrange"));
        assert!(says_latin(b"1 beginbfchar\r<44> <0044>\rendbfchar"));
        assert!(!says_latin(
            b"1 beginbfchar\n<44> <0394>\n<28> <0028>\nendbfchar"
        ));
        let greek = String::from_utf8(in_greek()).unwrap();
        for sign in ["<44> <0394>", "<61> <03b1>", "<ae> <2192>"] {
            assert!(greek.contains(sign), "{sign}");
        }
    }
}
