//! The handwriting reader writes tables and some other things as HTML. Everywhere else eru keeps
//! them as Markdown, which its window can draw, and which has no "table" or "strong" that someone
//! finds when they search for these words.

use std::borrow::Cow;

use crate::practise::shown::named_signs;

/// The same text with Markdown instead of HTML. What isn't a tag stays: "a < b".
pub fn as_markdown(read: &str) -> Cow<'_, str> {
    if next_tag(read).is_none() {
        return Cow::Borrowed(read);
    }
    let mut out = String::with_capacity(read.len());
    let mut table: Option<Table> = None;
    let mut rest = read;
    while let Some((before, tag, after)) = next_tag(rest) {
        rest = after;
        if let Some(t) = &mut table {
            t.write(before);
            t.take(&tag);
            if t.depth == 0 {
                out += &t.as_markdown();
                table = None;
                rest = rest.trim_start_matches([' ', '\n']);
            }
            continue;
        }
        out += before;
        if tag.name == "table" && !tag.is_end {
            out.truncate(out.trim_end().len());
            out += if out.is_empty() { "" } else { "\n\n" };
            table = Some(Table::new());
        } else {
            out += mark(&tag).unwrap_or(match tag.name {
                "br" => "\n",
                "li" if !tag.is_end => "- ",
                _ => "",
            });
        }
    }
    match table {
        // The reader stopped in the middle of it.
        Some(mut table) => {
            table.write(rest);
            table.end_row();
            out += &table.as_markdown();
        }
        None => out += rest,
    }
    Cow::Owned(out.trim_end().to_string())
}

struct Tag<'a> {
    name: &'a str,
    is_end: bool,
    /// What else it says, such as `rowspan="2"`.
    more: &'a str,
}

impl Tag<'_> {
    fn number(&self, name: &str) -> usize {
        let value = self.more.split_once(name).map_or("", |(_, v)| v);
        let value = value.trim_start_matches(['=', '"', '\'']);
        let end = value.find(|c: char| !c.is_ascii_digit());
        let number = value[..end.unwrap_or(value.len())].parse();
        number.unwrap_or(1).clamp(1, 20)
    }
}

/// What comes before the next tag, the tag, and what comes behind it. `<sub>` and `<sup>` are
/// Markdown too.
fn next_tag(text: &str) -> Option<(&str, Tag<'_>, &str)> {
    const NAMES: [&str; 17] = [
        "table", "thead", "tbody", "tfoot", "tr", "td", "th", "caption", "p", "div", "span", "br",
        "strong", "b", "em", "ul", "li",
    ];
    text.match_indices('<').find_map(|(at, _)| {
        let inside = &text[at + 1..];
        let words = inside.strip_prefix('/').unwrap_or(inside);
        let (name, behind) = words.split_at(words.find(|c: char| !c.is_ascii_lowercase())?);
        let (more, after) = behind.split_once('>')?;
        let is_tag = NAMES.contains(&name)
            && (more.trim().is_empty() || more.ends_with('/') || more.contains('='))
            && !more.contains(['<', '\n']);
        let is_end = inside.starts_with('/');
        is_tag.then_some((&text[..at], Tag { name, is_end, more }, after))
    })
}

fn mark(tag: &Tag) -> Option<&'static str> {
    match tag.name {
        "strong" | "b" => Some("**"),
        "em" => Some("*"),
        _ => None,
    }
}

/// A cell that is being written, and how many columns and rows it takes.
#[derive(Default)]
struct Cell {
    text: String,
    wide: usize,
    high: usize,
}

struct Table {
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    cell: Option<Cell>,
    /// Cells of rows above that reach down: in which column, and how many rows more.
    down: Vec<(usize, usize)>,
    /// What stands outside of its cells, such as a caption.
    beside: String,
    /// 2 in a table in a cell.
    depth: usize,
}

impl Table {
    fn new() -> Self {
        Table {
            rows: vec![],
            row: vec![],
            cell: None,
            down: vec![],
            beside: String::new(),
            depth: 1,
        }
    }

    fn write(&mut self, text: &str) {
        match &mut self.cell {
            Some(cell) => cell.text += text,
            None => self.beside += text,
        }
    }

    fn take(&mut self, tag: &Tag) {
        let is_inner = self.depth > 1;
        match (tag.name, tag.is_end) {
            ("table", false) => self.depth += 1,
            ("table", true) => {
                self.depth -= 1;
                if !is_inner {
                    self.end_row();
                }
            }
            ("td" | "th", true) if is_inner => self.write(" "),
            ("br", _) | ("tr" | "p" | "div" | "li", true) if is_inner || tag.name != "tr" => {
                self.write("<br>")
            }
            ("tr", _) if !is_inner => self.end_row(),
            ("td" | "th", is_end) if !is_inner => {
                self.end_cell();
                if !is_end {
                    self.cell = Some(Cell {
                        text: String::new(),
                        wide: tag.number("colspan"),
                        high: tag.number("rowspan"),
                    });
                }
            }
            _ => self.write(mark(tag).unwrap_or("")),
        }
    }

    /// Leave room for the cells that reach down to here.
    fn skip_taken(&mut self) {
        while let Some(at) = self.down.iter().position(|(c, _)| *c == self.row.len()) {
            self.down[at].1 -= 1;
            if self.down[at].1 == 0 {
                self.down.swap_remove(at);
            }
            self.row.push(String::new());
        }
    }

    fn end_cell(&mut self) {
        let Some(cell) = self.cell.take() else {
            return;
        };
        self.skip_taken();
        let lines = cell.text.split("<br>");
        let lines = lines.map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
        let lines: Vec<String> = lines.filter(|l| !l.is_empty()).collect();
        let text = named_signs(&lines.join("<br>"));
        // Some of it may be written the way of Markdown already.
        let text = text.replace("\\|", "|").replace('|', "\\|");
        for i in 0..cell.wide {
            self.row
                .push(if i == 0 { text.clone() } else { String::new() });
        }
        let from = self.row.len() - cell.wide;
        if cell.high > 1 {
            // Kept apart from this row, which goes on behind it.
            self.down
                .extend((from..self.row.len()).map(|c| (c, cell.high - 1)));
        }
    }

    fn end_row(&mut self) {
        self.end_cell();
        if !self.row.is_empty() {
            self.skip_taken();
            self.rows.push(std::mem::take(&mut self.row));
        }
    }

    /// With an empty line below it.
    fn as_markdown(&self) -> String {
        let beside: Vec<&str> = self.beside.split_whitespace().collect();
        let mut out = beside.join(" ");
        out += if beside.is_empty() { "" } else { "\n\n" };
        let wide = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        for (i, row) in self.rows.iter().enumerate() {
            for at in 0..wide {
                out += &format!("| {} ", row.get(at).map_or("", |c| c));
            }
            out += "|\n";
            if i == 0 {
                out += &format!("|{}\n", " --- |".repeat(wide));
            }
        }
        out + "\n"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_reader_writes_as_html_is_markdown() {
        for (read, text) in [
            (
                "# Unit 4\n\n<table>\n  <tr>\n    <td>la playa</td>\n    <td>beach</td>\n  </tr>\n  \
                 <tr>\n    <td>la nube[?]</td>\n    <td>cloud</td>\n  </tr>\n</table>\n\n<p><strong>Next:</strong> verbs</p>",
                "# Unit 4\n\n| la playa | beach |\n| --- | --- |\n| la nube[?] | cloud |\n\n**Next:** verbs",
            ),
            (
                "<table><thead><tr><th colspan=\"2\">Cells</th><th>$|x|$</th></tr></thead><tr><td rowspan=\"2\">animal</td>\
                 <td>round<br>no wall</td><td>&lt; 1</td></tr><tr><td>moves</td></tr></table>after",
                "| Cells |  | $\\|x\\|$ |\n| --- | --- | --- |\n| animal | round<br>no wall | < 1 |\n|  | moves |  |\n\nafter",
            ),
            (
                "<table><tr><td>a</td><td>b</td></tr><tr><td>stopped he",
                "| a | b |\n| --- | --- |\n| stopped he |  |",
            ),
            (
                "<table><tr><td><table><tr><td>1</td><td>2</td></tr></table></td></tr></table>",
                "| 1 2 |\n| --- |",
            ),
            (
                "if a < b and p<q, H<sub>2</sub>O <br/>",
                "if a < b and p<q, H<sub>2</sub>O",
            ),
            ("<table></table>", ""),
        ] {
            assert_eq!(as_markdown(read), text, "{read}");
        }
        let plain = "a <b and c> d, <figure>x</figure>\n";
        assert_eq!(as_markdown(plain), plain);
    }
}
