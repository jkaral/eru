//! Mind maps of Obsidian's Canvas (`.canvas`, the open format of jsoncanvas.org) as a page of text:
//! the cards from top left to bottom right under the name of the group they are in, and then the
//! arrows between them as "ATP → Energy (gives)".

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use serde::Deserialize;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Canvas {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Node {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    text: String,
    file: String,
    /// "#A heading" of the file.
    subpath: String,
    url: String,
    label: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Edge {
    from_node: String,
    to_node: String,
    from_end: Option<String>,
    to_end: Option<String>,
    label: String,
}

pub fn is_canvas(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("canvas"))
}

/// Longer names of cards are cut in the list of arrows. The card itself is above it.
const LONGEST_NAME: usize = 80;
/// Groups in groups in groups have no deeper headings than this.
const DEEPEST: usize = 5;

impl Node {
    fn is_group(&self) -> bool {
        self.kind == "group"
    }

    /// Is the middle of the other one on this one?
    fn holds(&self, other: &Node) -> bool {
        let (x, y) = (other.x + other.width / 2.0, other.y + other.height / 2.0);
        (self.x..=self.x + self.width).contains(&x) && (self.y..=self.y + self.height).contains(&y)
    }

    fn size(&self) -> f64 {
        self.width * self.height
    }

    /// What is on the card, below a heading of this level.
    fn body(&self, level: usize) -> String {
        match self.kind.as_str() {
            "file" if is_picture(&self.file) => format!("![[{}]]", self.file),
            "file" => format!("[[{}{}]]", without_ending(&self.file), self.subpath),
            "link" => self.url.clone(),
            _ => lower(self.text.trim(), level),
        }
    }

    /// What the card is called where an arrow starts or ends.
    fn name(&self) -> String {
        let file = || without_ending(self.file.rsplit('/').next().unwrap_or(""));
        let name = match self.kind.as_str() {
            "group" => self.label.trim(),
            "file" => file(),
            "link" => self.url.trim(),
            _ => {
                let mut lines = self.text.lines().map(|l| l.trim_start_matches('#').trim());
                lines
                    .find(|l| l.contains(char::is_alphanumeric))
                    .unwrap_or("")
            }
        };
        let mut short: String = name.chars().take(LONGEST_NAME).collect();
        if short.len() < name.len() {
            short.push('…');
        }
        short
    }
}

fn without_ending(file: &str) -> &str {
    let note = file.strip_suffix(".md");
    note.or_else(|| file.strip_suffix(".canvas"))
        .unwrap_or(file)
}

fn is_picture(file: &str) -> bool {
    let ending = file.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    ["png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "avif"].contains(&ending.as_str())
}

/// The headings on a card stand below the one of its group.
fn lower(text: &str, level: usize) -> String {
    let lines = crate::practise::parts::marked_up(text).map(|(line, code)| {
        let words = line.trim_start_matches('#');
        let own = line.len() - words.len();
        if code || own == 0 || !words.starts_with(' ') {
            return line.to_string();
        }
        format!("{}{words}", "#".repeat((own + level).min(6)))
    });
    lines.collect()
}

pub fn text(json: &str) -> Result<String> {
    // Obsidian makes a new canvas as an empty file.
    let canvas: Canvas = match json.trim() {
        "" => Canvas::default(),
        json => serde_json::from_str(json)?,
    };
    let nodes = &canvas.nodes;
    // The smallest group around each card and each group.
    let group_of = |i: usize| {
        let around = (0..nodes.len()).filter(|&g| {
            let bigger = !nodes[i].is_group()
                || nodes[g].size() > nodes[i].size()
                || (nodes[g].size() == nodes[i].size() && g < i);
            g != i && nodes[g].is_group() && bigger && nodes[g].holds(&nodes[i])
        });
        around.min_by(|a, b| nodes[*a].size().total_cmp(&nodes[*b].size()))
    };
    let mut inside: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
    for i in 0..nodes.len() {
        inside.entry(group_of(i)).or_default().push(i);
    }
    let mut out = String::new();
    write(nodes, &inside, None, 0, &mut out);

    let names: HashMap<&str, String> = nodes.iter().map(|n| (n.id.as_str(), n.name())).collect();
    let mut arrows = String::new();
    for edge in &canvas.edges {
        let name = |id: &str| names.get(id).filter(|n| !n.is_empty());
        let (Some(from), Some(to)) = (name(&edge.from_node), name(&edge.to_node)) else {
            continue;
        };
        // Without a word about it, an arrow points at where it ends.
        let at_start = edge.from_end.as_deref() == Some("arrow");
        let at_end = edge.to_end.as_deref() != Some("none");
        let (from, sign, to) = match (at_start, at_end) {
            (true, true) => (from, "↔", to),
            (true, false) => (to, "→", from),
            (false, true) => (from, "→", to),
            (false, false) => (from, "–", to),
        };
        let label = edge.label.split_whitespace().collect::<Vec<_>>().join(" ");
        let label = match label.as_str() {
            "" => String::new(),
            l => format!(" ({l})"),
        };
        arrows += &format!("- {from} {sign} {to}{label}\n");
    }
    if !arrows.is_empty() {
        out += &format!("## Connections\n\n{arrows}");
    }
    Ok(out.trim().to_string())
}

/// Everything in a group: first its own cards, then the groups in it.
fn write(
    nodes: &[Node],
    inside: &HashMap<Option<usize>, Vec<usize>>,
    group: Option<usize>,
    level: usize,
    out: &mut String,
) {
    let here = inside.get(&group).map_or(&[][..], Vec::as_slice);
    let (groups, cards): (Vec<usize>, Vec<usize>) =
        here.iter().partition(|&&i| nodes[i].is_group());
    for i in in_order(nodes, cards) {
        let body = nodes[i].body(level);
        if !body.is_empty() {
            *out += &format!("{body}\n\n");
        }
    }
    for i in in_order(nodes, groups) {
        let label = nodes[i].label.trim();
        let mut below = level;
        if !label.is_empty() {
            below = (level + 1).clamp(2, DEEPEST);
            *out += &format!("{} {label}\n\n", "#".repeat(below));
        }
        write(nodes, inside, Some(i), below, out);
    }
}

/// Row by row, and from left to right. Cards next to each other are never at quite the same height.
fn in_order(nodes: &[Node], mut all: Vec<usize>) -> Vec<usize> {
    all.sort_by(|a, b| nodes[*a].y.total_cmp(&nodes[*b].y));
    let mut out = Vec::with_capacity(all.len());
    let mut at = 0;
    while at < all.len() {
        let first = &nodes[all[at]];
        let middle = first.y + first.height / 2.0;
        let row = all[at..].iter().take_while(|&&i| nodes[i].y < middle);
        // A card without a height is a row of its own.
        let end = at + row.count().max(1);
        let mut row = all[at..end].to_vec();
        row.sort_by(|a, b| nodes[*a].x.total_cmp(&nodes[*b].x));
        out.extend(row);
        at = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mind_map_reads_from_top_left_to_bottom_right() {
        let json = r##"{"nodes":[
            {"id":"g","type":"group","x":0,"y":300,"width":600,"height":400,"label":"Respiration"},
            {"id":"in","type":"group","x":10,"y":500,"width":300,"height":190,"label":"Krebs cycle"},
            {"id":"c","type":"text","x":20,"y":520,"width":100,"height":60,"text":"Makes NADH"},
            {"id":"b","type":"text","x":300,"y":10,"width":200,"height":60,"text":"Energy"},
            {"id":"a","type":"text","x":0,"y":20,"width":200,"height":60,"text":"# ATP\nThe currency"},
            {"id":"n","type":"file","x":20,"y":320,"width":200,"height":60,"file":"Bio/Cells.md","subpath":"#Matrix"},
            {"id":"p","type":"file","x":20.5,"y":400,"width":200,"height":60,"file":"Bio/cell.PNG"},
            {"id":"e","type":"text","x":0,"y":900,"width":200,"height":60,"text":"  "},
            {"id":"l","type":"link","x":0,"y":1000,"width":200,"height":60,"url":"https://example.org"},
            {"id":"new","type":"something new","x":0,"y":1100,"color":"1"}
        ],"edges":[
            {"id":"1","fromNode":"a","fromSide":"right","toNode":"b","toSide":"left","label":"gives\ncells"},
            {"id":"2","fromNode":"n","toNode":"c","fromEnd":"arrow","toEnd":"none"},
            {"id":"3","fromNode":"g","toNode":"b","toEnd":"none"},
            {"id":"4","fromNode":"a","toNode":"c","fromEnd":"arrow"},
            {"id":"5","fromNode":"a","toNode":"gone"},
            {"id":"6","fromNode":"a","toNode":"e"}
        ]}"##;
        let page = "# ATP\nThe currency\n\nEnergy\n\nhttps://example.org\n\n\
            ## Respiration\n\n[[Bio/Cells#Matrix]]\n\n![[Bio/cell.PNG]]\n\n\
            ### Krebs cycle\n\nMakes NADH\n\n\
            ## Connections\n\n- ATP → Energy (gives cells)\n- Makes NADH → Cells\n\
            - Respiration – Energy\n- ATP ↔ Makes NADH";
        assert_eq!(text(json).unwrap(), page);
    }

    #[test]
    fn unusual_ones() {
        for empty in ["", " \n", "{}", r#"{"nodes":[],"edges":[]}"#] {
            assert_eq!(text(empty).unwrap(), "");
        }
        // Half of a file, while an app still writes it.
        assert!(text(r#"{"nodes":[{"id":"#).is_err());
        // Two groups of one size on the same place don't hold each other.
        let twice = r##"{"nodes":[
            {"id":"a","type":"group","x":0,"y":0,"width":9,"height":9,"label":"A"},
            {"id":"b","type":"group","x":0,"y":0,"width":9,"height":9,"label":"B"},
            {"id":"c","type":"text","x":1,"y":1,"width":2,"height":2,"text":"# In\n```\n# code\n```"}]}"##;
        let page = "## A\n\n### In\n```\n# code\n```\n\n### B";
        assert_eq!(text(twice).unwrap(), page);
    }
}
