//! Which pages of a PDF look the same as last time. Note apps write the whole notebook again for one
//! new line, and drawing hundreds of pages takes far longer than finding the one that changed.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use blake3::{Hash, Hasher};
use lopdf::{Dictionary, Document, Object, ObjectId};

/// Next to the pictures of a PDF: what each was drawn from, its hash and its name.
pub const LIST: &str = "drawn.list";
/// Parts of a page that nothing is drawn from. "Parent" leads to all the other pages.
const NOT_DRAWN: [&[u8]; 6] = [
    b"Parent",
    b"LastModified",
    b"Metadata",
    b"PieceInfo",
    b"StructParents",
    b"Thumb",
];
/// What a page can get from the groups of pages it is in.
const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// A picture that is there already.
pub struct Drawn {
    pub hash: String,
    pub name: String,
}

/// The pictures of last time, by what they were drawn from.
pub fn load(folder: &Path) -> HashMap<String, Drawn> {
    let list = std::fs::read_to_string(folder.join(LIST)).unwrap_or_default();
    list.lines()
        .filter_map(|line| {
            let mut parts = line.split(' ').map(str::to_string);
            let (from, hash, name) = (parts.next()?, parts.next()?, parts.next()?);
            Some((from, Drawn { hash, name }))
        })
        .collect()
}

pub fn save(folder: &Path, drawn: &[(&String, Drawn)]) -> std::io::Result<()> {
    let lines = drawn
        .iter()
        .map(|(from, d)| format!("{from} {} {}\n", d.hash, d.name));
    std::fs::write(folder.join(LIST), lines.collect::<String>())
}

/// A fingerprint for each page of everything it is drawn from. `None` when the PDF can't be opened.
pub fn fingerprints(pdf: &[u8]) -> Option<Vec<String>> {
    let mut doc = Document::load_mem(pdf).ok()?;
    if doc.is_encrypted() {
        doc.decrypt("").ok()?;
    }
    let mut streams = HashMap::new();
    let pages = doc.get_pages();
    let prints = pages
        .values()
        .map(|&id| fingerprint(&doc, id, &mut streams));
    prints.collect()
}

fn fingerprint(
    doc: &Document,
    id: ObjectId,
    streams: &mut HashMap<ObjectId, Hash>,
) -> Option<String> {
    let page = doc.get_dictionary(id).ok()?;
    let mut look = Look {
        doc,
        streams,
        hasher: Hasher::new(),
        seen: HashMap::new(),
        todo: VecDeque::new(),
    };
    // Another version may draw better.
    look.bytes(env!("CARGO_PKG_VERSION").as_bytes());
    for (key, value) in page
        .iter()
        .filter(|(k, _)| !NOT_DRAWN.contains(&k.as_slice()))
    {
        look.bytes(key);
        look.object(value);
    }
    for key in INHERITED {
        look.bytes(key);
        if let Some(value) = from_above(doc, page, key) {
            look.object(value);
        }
    }
    // Which layers are on.
    if let Ok(layers) = doc.catalog().and_then(|c| c.get(b"OCProperties")) {
        look.object(layers);
    }
    // One after the other, because a long chain of them would be too deep for the stack.
    while let Some(id) = look.todo.pop_front() {
        look.referenced(id);
    }
    Some(look.hasher.finalize().to_hex().to_string())
}

fn from_above<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut at = page;
    // A damaged file can have groups inside themselves.
    for _ in 0..64 {
        if let Ok(value) = at.get(key) {
            return Some(value);
        }
        at = doc
            .get_dictionary(at.get(b"Parent").ok()?.as_reference().ok()?)
            .ok()?;
    }
    None
}

struct Look<'a> {
    doc: &'a Document,
    /// Hashes of long data, such as a picture that is on every page.
    streams: &'a mut HashMap<ObjectId, Hash>,
    hasher: Hasher,
    /// Objects of this page in the order they came up. Their own numbers change when the PDF is written again.
    seen: HashMap<ObjectId, usize>,
    todo: VecDeque<ObjectId>,
}

impl Look<'_> {
    fn number(&mut self, n: usize) {
        self.hasher.update(&(n as u64).to_le_bytes());
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.number(bytes.len());
        self.hasher.update(bytes);
    }

    fn dictionary(&mut self, dict: &Dictionary) {
        self.number(dict.len());
        for (key, value) in dict {
            self.bytes(key);
            self.object(value);
        }
    }

    fn object(&mut self, object: &Object) {
        // Every kind starts with its own letter, so that 1 and "1" differ.
        let kind = match object {
            Object::Null => b'0',
            Object::Boolean(_) => b'b',
            Object::Integer(_) => b'i',
            Object::Real(_) => b'r',
            Object::Name(_) => b'n',
            Object::String(..) => b's',
            Object::Array(_) => b'a',
            Object::Dictionary(_) => b'd',
            Object::Stream(_) => b't',
            Object::Reference(_) => b'o',
        };
        self.hasher.update(&[kind]);
        match object {
            Object::Null => {}
            Object::Boolean(b) => self.number(usize::from(*b)),
            Object::Integer(i) => _ = self.hasher.update(&i.to_le_bytes()),
            Object::Real(r) => _ = self.hasher.update(&r.to_le_bytes()),
            Object::Name(b) | Object::String(b, _) => self.bytes(b),
            Object::Array(all) => {
                self.number(all.len());
                for one in all {
                    self.object(one);
                }
            }
            Object::Dictionary(dict) => self.dictionary(dict),
            Object::Stream(stream) => {
                self.dictionary(&stream.dict);
                self.bytes(&stream.content);
            }
            Object::Reference(id) => {
                let next = self.seen.len();
                let place = *self.seen.entry(*id).or_insert(next);
                if place == next {
                    self.todo.push_back(*id);
                }
                self.number(place);
            }
        }
    }

    fn referenced(&mut self, id: ObjectId) {
        let doc = self.doc;
        match doc.get_object(id) {
            // Nothing there to draw.
            Err(_) => self.object(&Object::Null),
            // A link to another page isn't drawn from that page.
            Ok(Object::Dictionary(d)) if is_page(d) => self.bytes(b"page"),
            Ok(Object::Stream(stream)) => {
                self.dictionary(&stream.dict);
                let hash = self.streams.entry(id);
                let hash = *hash.or_insert_with(|| blake3::hash(&stream.content));
                self.bytes(hash.as_bytes());
            }
            Ok(object) => self.object(object),
        }
    }
}

fn is_page(dict: &Dictionary) -> bool {
    let kind = dict.get(b"Type").and_then(Object::as_name);
    kind.is_ok_and(|k| matches!(k, b"Page" | b"Pages" | b"Catalog"))
}
