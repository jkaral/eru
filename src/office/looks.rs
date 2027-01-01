//! How letters look in a Word document when its styles say so, and not the letters themselves. Apple Pages
//! and many people have styles of their own for headings, which are only a name, a size and bold.

use std::collections::HashMap;

use anyhow::Result;
use roxmltree::{Document, Node};

use super::{child, named, value};

/// Word's own size is 11 or 12 points. Counted in half points, as Word does.
const WORDS_OWN: usize = 24;
/// These of Word's own styles look like headings and aren't.
const NO_HEADINGS: [&str; 7] = [
    "caption",
    "subtitle",
    "quote",
    "intense quote",
    "header",
    "footer",
    "signature",
];

#[derive(Clone, Copy, Default)]
struct Look {
    bold: Option<bool>,
    size: Option<usize>,
}

impl Look {
    /// What `properties` say, and for the rest this look.
    fn with(self, properties: Option<Node>) -> Self {
        let bold = properties.and_then(|p| child(p, "b"));
        let bold = bold.map(|b| !matches!(value(b, "val"), Some("0" | "false" | "off")));
        let size = properties.and_then(|p| value(child(p, "sz")?, "val")?.parse().ok());
        Self {
            bold: bold.or(self.bold),
            size: size.or(self.size),
        }
    }
}

#[derive(Default)]
pub struct Looks {
    styles: HashMap<String, Look>,
    /// Of letters without a style.
    usual: Look,
}

impl Looks {
    /// `xml` has the styles of a document.
    pub fn new(xml: Option<&str>) -> Result<Self> {
        let Some(xml) = xml else {
            return Ok(Self::default());
        };
        let doc = Document::parse(xml)?;
        let all = doc.descendants().filter(|n| named(n, "style"));
        let all: HashMap<&str, Node> = all
            .filter_map(|s| Some((value(s, "styleId")?, s)))
            .collect();
        let base = doc.descendants().find(|n| named(n, "rPrDefault"));
        let base = Look::default().with(base.and_then(|b| child(b, "rPr")));
        let look = |id: &str| {
            // A style, the one it is made from, and so on.
            let mut steps = vec![];
            let mut next = all.get(id).copied();
            while let Some(style) = next.filter(|_| steps.len() < 10) {
                steps.push(style);
                let parent = child(style, "basedOn").and_then(|b| value(b, "val"));
                next = parent.and_then(|p| all.get(p).copied());
            }
            let look = |look: Look, style: &Node| look.with(child(*style, "rPr"));
            steps.iter().rev().fold(Look::default(), look)
        };
        let is_heading = |style: &Node| {
            let name = child(*style, "name").and_then(|n| value(n, "val"));
            let name = name.unwrap_or_default().to_lowercase();
            !NO_HEADINGS.contains(&&*name) && !name.starts_with("toc ")
        };
        let usual = all.iter().find(|(_, style)| {
            value(**style, "type") == Some("paragraph")
                && matches!(value(**style, "default"), Some("1" | "true"))
        });
        let usual = usual.map_or(base, |(id, _)| {
            let own = look(id);
            Look {
                bold: own.bold.or(base.bold),
                size: own.size.or(base.size),
            }
        });
        let styles = all.iter().filter(|(_, style)| is_heading(style));
        Ok(Self {
            styles: styles.map(|(id, _)| (id.to_string(), look(id))).collect(),
            usual,
        })
    }

    fn of(&self, run: Node) -> Look {
        let paragraph = run.ancestors().find(|n| named(n, "p"));
        let style = |about: Option<Node>, name: &str| {
            let id = value(child(about?, name)?, "val")?;
            self.styles.get(id).copied()
        };
        let own = child(run, "rPr");
        let looks = [
            Look::default().with(own),
            style(own, "rStyle").unwrap_or_default(),
            style(paragraph.and_then(|p| child(p, "pPr")), "pStyle").unwrap_or_default(),
            self.usual,
        ];
        Look {
            bold: looks.iter().find_map(|l| l.bold),
            size: looks.iter().find_map(|l| l.size),
        }
    }

    pub fn is_bold(&self, run: Node) -> bool {
        self.of(run).bold == Some(true)
    }

    /// How large the letters are, in half points.
    pub fn size(&self, run: Node) -> usize {
        self.of(run).size.unwrap_or(WORDS_OWN)
    }

    /// The size of most letters of a document.
    pub fn usual_size(&self, doc: &Document) -> usize {
        let mut long: HashMap<usize, usize> = HashMap::new();
        for run in doc.descendants().filter(|n| named(n, "r")) {
            let text = run.children().filter(|n| named(n, "t"));
            let letters = text.filter_map(|t| t.text()).map(str::len).sum::<usize>();
            *long.entry(self.size(run)).or_default() += letters;
        }
        let most = long
            .into_iter()
            .max_by_key(|(size, letters)| (*letters, *size));
        most.map_or(WORDS_OWN, |(size, _)| size)
    }
}
