//! What a diagram (SmartArt) says. Its words are kept outside of the page, in the order in which someone typed
//! them. Who stands below whom, and what comes first, is in a list of its own.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use roxmltree::{Document, Node};

use super::{DEEPEST, Link, Parts, Writer, inside, named, one_line, value};

/// The diagrams of a part as lists, by the id of the link to each, in the order of their names.
pub fn all(file: &mut Parts, links: &HashMap<String, Link>) -> Result<Vec<(String, String)>> {
    let of_kind = links.iter().filter(|(_, l)| l.kind == "diagramData");
    let mut found: Vec<(&str, &str)> = of_kind.map(|(id, l)| (&*l.to, &**id)).collect();
    found.sort();
    let mut out = vec![];
    for (name, id) in found {
        if file.has(name) {
            let xml = file.read(name)?;
            out.push((id.to_string(), list(Document::parse(&xml)?.root_element())));
        }
    }
    Ok(out)
}

struct Tree<'a> {
    words: HashMap<&'a str, String>,
    below: HashMap<&'a str, Vec<&'a str>>,
}

/// Every box as a point, with those below it further to the right. The steps of a process are numbered.
fn list(model: Node) -> String {
    let points: Vec<Node> = model.descendants().filter(|n| named(n, "pt")).collect();
    let mut tree = Tree {
        words: HashMap::new(),
        below: HashMap::new(),
    };
    for point in &points {
        if let Some(id) = value(*point, "modelId") {
            let said = one_line(&Writer::default().text_of(*point));
            tree.words.insert(id, said);
        }
    }
    let mut lines: Vec<(usize, &str, &str)> = vec![];
    for line in model.descendants().filter(|n| named(n, "cxn")) {
        // All others are about how it is drawn.
        if value(line, "type").is_none_or(|t| t == "parOf")
            && let (Some(from), Some(to)) = (value(line, "srcId"), value(line, "destId"))
        {
            let place = value(line, "srcOrd").and_then(|n| n.parse().ok());
            lines.push((place.unwrap_or(0), from, to));
        }
    }
    lines.sort_by_key(|line| line.0);
    for (_, from, to) in lines {
        tree.below.entry(from).or_default().push(to);
    }
    let top = points.iter().find(|p| value(**p, "type") == Some("doc"));
    let kind = top.and_then(|t| value(inside(*t, "prSet")?, "loTypeId"));
    let kind = kind.unwrap_or_default().to_lowercase();
    let in_steps = ["process", "cycle", "chevron"]
        .iter()
        .any(|k| kind.contains(k));

    let (mut out, mut seen) = (String::new(), HashSet::new());
    if let Some(top) = top.and_then(|t| value(*t, "modelId")) {
        tree.write(top, 0, in_steps, &mut seen, &mut out);
    }
    for point in &points {
        let Some(id) = value(*point, "modelId").filter(|id| seen.insert(id)) else {
            continue;
        };
        if !tree.words[id].is_empty() {
            out += &format!("- {}\n", tree.words[id]);
        }
    }
    if points.is_empty() {
        let words = Writer::default().text_of(model);
        let lines = words.lines().map(str::trim).filter(|l| !l.is_empty());
        out.extend(lines.map(|l| format!("- {}\n", l.trim_start_matches("- "))));
    }
    out.trim_end().to_string()
}

impl<'a> Tree<'a> {
    fn write(
        &self,
        id: &'a str,
        depth: usize,
        in_steps: bool,
        seen: &mut HashSet<&'a str>,
        out: &mut String,
    ) {
        if depth > DEEPEST || !seen.insert(id) {
            return;
        }
        let mut number = 0;
        for below in self.below.get(id).into_iter().flatten() {
            let words = self.words.get(below).map_or("", String::as_str);
            // Those below a box without words take its place.
            if words.is_empty() {
                self.write(below, depth, false, seen, out);
                continue;
            }
            if seen.contains(below) {
                continue;
            }
            number += 1;
            let sign = if in_steps {
                format!("{number}.")
            } else {
                "-".into()
            };
            *out += &format!("{}{sign} {words}\n", "  ".repeat(depth));
            self.write(below, depth + 1, false, seen, out);
        }
    }
}

/// Which diagram stands at this place of a page?
pub fn here<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    value(node, "dm")
}

/// Was this diagram written where it stands?
pub fn is_placed(doc: &Document, id: &str) -> bool {
    doc.descendants()
        .any(|n| named(&n, "relIds") && here(n) == Some(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = r#"<d:dataModel xmlns:d="d" xmlns:a="a"><d:ptLst>
        <d:pt modelId="0" type="doc"><d:prSet loTypeId="urn:x/layout/KIND"/><d:t><a:p/></d:t></d:pt>
        <d:pt modelId="3"><d:t><a:p><a:r><a:t>Anaphase</a:t></a:r></a:p></d:t></d:pt>
        <d:pt modelId="1"><d:t><a:p><a:r><a:t>Prophase</a:t></a:r></a:p></d:t></d:pt>
        <d:pt modelId="4"><d:t><a:p><a:r><a:t>Threads get short</a:t></a:r></a:p></d:t></d:pt>
        <d:pt modelId="9" type="sibTrans"><d:t><a:p/></d:t></d:pt></d:ptLst><d:cxnLst>
        <d:cxn srcId="0" destId="3" srcOrd="1"/><d:cxn srcId="0" destId="1" srcOrd="0"/>
        <d:cxn srcId="1" destId="4" srcOrd="0"/><d:cxn type="presOf" srcId="3" destId="4" srcOrd="0"/>
        <d:cxn srcId="4" destId="1" srcOrd="0"/></d:cxnLst></d:dataModel>"#;

    #[test]
    fn a_diagram_comes_in_the_order_it_is_drawn_in() -> Result<()> {
        for (kind, wanted) in [
            (
                "hierarchy1",
                "- Prophase\n  - Threads get short\n- Anaphase",
            ),
            (
                "hProcess9",
                "1. Prophase\n  - Threads get short\n2. Anaphase",
            ),
        ] {
            let xml = MODEL.replace("KIND", kind);
            assert_eq!(list(Document::parse(&xml)?.root_element()), wanted);
        }
        Ok(())
    }
}
