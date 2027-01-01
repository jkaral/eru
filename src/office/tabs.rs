//! Lists that people line up with the Tab key: "la gare", a tab, "the station". With a space in place of the
//! tab, nobody knows where the one ends and the other begins. Three such lines are a table.

use roxmltree::Node;

use super::{drawn_table, named};

/// A tab, until `tables` knows what it is for.
pub const TAB: char = '\u{1d}';
const FEWEST_ROWS: usize = 3;
const MOST_COLUMNS: usize = 8;

/// The words of a paragraph, with its tabs only where it can be a row of such a list.
pub fn ready(paragraph: Node, words: &str) -> String {
    if !words.contains(TAB) {
        return words.to_string();
    }
    let in_text = paragraph.parent();
    let in_text = in_text.is_some_and(|p| named(&p, "body") || named(&p, "text"));
    let has_tab = |other: Option<Node>| {
        let mut inside = other.into_iter().flat_map(|o| o.descendants());
        // The settings of a paragraph say where its tabs end.
        inside.any(|n| named(&n, "tab") && !n.parent().is_some_and(|p| named(&p, "tabs")))
    };
    let next = paragraph.next_sibling_element();
    let before = paragraph.prev_sibling_element();
    // One of three lines.
    let beside = || match (has_tab(before), has_tab(next)) {
        (true, true) => true,
        (true, false) => has_tab(before.and_then(|b| b.prev_sibling_element())),
        (false, true) => has_tab(next.and_then(|n| n.next_sibling_element())),
        (false, false) => false,
    };
    if in_text && is_row(words) && beside() {
        cells(words).join(&TAB.to_string())
    } else {
        words.replace(TAB, " ")
    }
}

/// People press the key twice where one word is shorter than the others.
fn cells(line: &str) -> Vec<&str> {
    let cells = line.split(TAB).map(str::trim);
    cells.filter(|cell| !cell.is_empty()).collect()
}

fn is_row(line: &str) -> bool {
    let cells = cells(line);
    // "1." and "•" typed in front of a line, the choices "a) …", and a form to fill in.
    let is_sign = |cell: &&str| {
        let first = cell.split_whitespace().next().unwrap_or("");
        first.chars().count() <= 3 && first.ends_with(['.', ')'])
            || !cell.contains(char::is_alphanumeric)
    };
    (2..=MOST_COLUMNS).contains(&cells.len())
        && !line.starts_with([TAB, '#', '|'])
        && !line.starts_with("- ")
        && !line.contains(['\n'])
        && !line.contains("__")
        && !cells.iter().any(is_sign)
}

/// The text with its lists as tables, and with spaces for all other tabs.
pub fn tables(text: &str) -> String {
    if !text.contains(TAB) {
        return text.to_string();
    }
    let lines: Vec<&str> = text.lines().collect();
    let count = |line: &&str| (line.contains(TAB) && is_row(line)).then(|| cells(line).len());
    let mut out = String::with_capacity(text.len());
    for group in lines.chunk_by(|a, b| count(a).is_some() && count(a) == count(b)) {
        // Pages in a list of contents, and the numbers of equations.
        let is_number = |line: &&str| {
            let last = cells(line).pop().unwrap_or("");
            let last = last.trim_matches(['(', ')', '.']);
            !last.is_empty() && last.chars().all(|c| c.is_ascii_digit())
        };
        if group.len() < FEWEST_ROWS || count(&group[0]).is_none() || group.iter().all(is_number) {
            for line in group {
                out += &line.replace(TAB, " ");
                out.push('\n');
            }
            continue;
        }
        let row = |line: &&str| cells(line).iter().map(|c| c.replace('|', "\\|")).collect();
        out.push('\n');
        drawn_table(group.iter().map(row).collect(), &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(text: &str) -> String {
        tables(&text.replace('\t', &TAB.to_string()))
    }

    #[test]
    fn lists_with_tabs_are_tables() {
        let list = "Words\nla gare\tthe station\nle quai\t\tthe platform\nle sac\tthe bag\nEnd\n";
        let table = "Words\n\n| la gare | the station |\n| --- | --- |\n| le quai | the platform |\n\
                     | le sac | the bag |\n\nEnd\n";
        assert_eq!(drawn(list), table);
    }

    #[test]
    fn other_tabs_are_spaces() {
        for text in [
            "la gare\tthe station\nle quai\tthe platform\n",
            "Cells\t3\nWalls\t7\nPumps\t12\n",
            "x = 1\t(1)\ny = 2\t(2)\nz = 3\t(3)\n",
            "1.\tCells\n2.\tWalls\n3.\tPumps\n",
            "a) one\tb) two\nc) three\td) four\ne) five\tf) six\n",
            "Name: __\tDate: __\nClass: __\tRoom: __\nDay: __\tTime: __\n",
            "- a\tone\n- b\ttwo\n- c\tthree\n",
            "one\ttwo\nthree\tfour\tfive\nsix\tseven\n",
        ] {
            assert_eq!(drawn(text), text.replace('\t', " "), "{text}");
        }
    }
}
