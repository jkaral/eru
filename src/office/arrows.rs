//! What the arrows between the boxes of a slide say: "Glucose → Pyruvate → Acetyl-CoA". Without them
//! a flow chart is a few words in a row.

use std::collections::HashMap;

use roxmltree::{Document, Node};

use super::{child, inside, named, one_line, value};

/// Longer texts are cut here. The box itself is above.
const LONGEST: usize = 60;
/// A slide with more lines than this is a drawing.
const MOST: usize = 100;

/// The boxes that are joined, one line for each row of arrows. Empty when there are none.
pub fn between(doc: &Document, text_of: impl Fn(Node) -> String) -> String {
    let lines = doc.descendants().filter(|n| named(n, "cxnSp"));
    let lines: Vec<Node> = lines.take(MOST + 1).collect();
    if lines.is_empty() || lines.len() > MOST {
        return String::new();
    }
    let mut names = HashMap::new();
    for shape in doc.descendants().filter(|n| named(n, "sp")) {
        let id = child(shape, "nvSpPr").and_then(|n| value(child(n, "cNvPr")?, "id"));
        let name = one_line(&text_of(shape));
        if let Some(id) = id.filter(|_| !name.is_empty()) {
            let end = name.char_indices().nth(LONGEST);
            let name = end.map_or(name.clone(), |(end, _)| format!("{}…", &name[..end]));
            names.insert(id, name);
        }
    }
    // The boxes of each row, by their ids, and what it reads.
    let mut rows: Vec<(&str, String)> = vec![];
    for line in lines {
        let end = |name| value(inside(line, name)?, "id").filter(|id| names.contains_key(id));
        let (Some(from), Some(to)) = (end("stCxn"), end("endCxn")) else {
            continue;
        };
        let points = |end| {
            let kind = inside(line, end).and_then(|e| value(e, "type"));
            kind.is_some_and(|kind| kind != "none")
        };
        let (from, sign, to) = match (points("headEnd"), points("tailEnd")) {
            (true, false) => (to, "→", from),
            (false, true) => (from, "→", to),
            (true, true) => (from, "↔", to),
            (false, false) => (from, "–", to),
        };
        if from == to {
            continue;
        }
        match rows.iter_mut().find(|row| row.0 == from) {
            Some((last, row)) => {
                *last = to;
                *row += &format!(" {sign} {}", names[to]);
            }
            None => rows.push((to, format!("- {} {sign} {}", names[from], names[to]))),
        }
    }
    if rows.is_empty() {
        return String::new();
    }
    let rows: Vec<String> = rows.into_iter().map(|row| row.1).collect();
    format!("Connections:\n{}", rows.join("\n"))
}
