//! Formulas in MathML, as LibreOffice keeps them, on one line like Word's: "(-b)/(2a)" and "x^2".

use roxmltree::Node;

use super::{DEEPEST, FUNCTIONS, in_cells, named, value};
use crate::detect::onenote::plain_letter;

pub fn text(math: Node) -> String {
    let text = write(math, 0);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

const SUMS: [char; 11] = ['∑', '∏', '∐', '∫', '∬', '∭', '∮', '⋃', '⋂', '⨁', '⨂'];

fn write(node: Node, depth: usize) -> String {
    if depth > DEEPEST {
        return String::new();
    }
    let parts: Vec<Node> = node.children().filter(|c| c.is_element()).collect();
    let part = |i: usize| parts.get(i).map_or(String::new(), |c| write(*c, depth + 1));
    // "2a" needs brackets under a line, "2" doesn't.
    let group = |i: usize| {
        let text = part(i);
        let text = text.trim();
        let digits = text.chars().all(|c| c.is_ascii_digit());
        if text.chars().count() > 1 && !digits && !is_in_brackets(text) {
            format!("({text})")
        } else {
            text.to_string()
        }
    };
    let with = |sign: &str, i: usize| match group(i) {
        text if text.is_empty() => text,
        text => format!("{sign}{text}"),
    };
    // After the limits of a sum comes what is summed up.
    let sum = |text: String| {
        if part(0).trim().starts_with(SUMS) {
            text + " "
        } else {
            text
        }
    };
    match node.tag_name().name() {
        "mi" | "mn" | "mo" | "mtext" | "ms" => {
            let letters = node.text().unwrap_or_default().trim().chars();
            // Signs that nobody sees, such as the one for "times" in 2a.
            letters
                .filter(|c| !('\u{2061}'..='\u{2064}').contains(c))
                .map(plain_letter)
                .collect()
        }
        "mspace" => " ".into(),
        // The same formula once more, in the language of the program.
        "annotation" | "annotation-xml" | "mphantom" => String::new(),
        "semantics" => part(0),
        "mfrac" if value(node, "linethickness").is_some_and(|t| t.starts_with('0')) => {
            format!("{} choose {}", group(0), group(1))
        }
        "mfrac" => format!("{}/{}", group(0), group(1)),
        "msqrt" => format!("√({})", in_row(&parts, depth)),
        "mroot" => format!("root {} of ({})", part(1), part(0)),
        "msup" => sum(part(0) + &with("^", 1)),
        "msub" | "munder" => sum(part(0) + &with("_", 1)),
        "msubsup" | "munderover" => sum(part(0) + &with("_", 1) + &with("^", 2)),
        // x̄, v⃗ and ŷ. The sign goes behind the letter it stands on.
        "mover" => match accent(part(1).trim()) {
            Some(sign) => format!("{}{sign}", part(0)),
            None => sum(part(0) + &with("^", 1)),
        },
        "mfenced" => {
            let inner: Vec<String> = parts.iter().map(|c| write(*c, depth + 1)).collect();
            let open = value(node, "open").unwrap_or("(");
            let close = value(node, "close").unwrap_or(")");
            format!("{open}{}{close}", inner.join(","))
        }
        "mtable" => {
            let rows = parts.iter().map(|row| {
                let cells = row.children().filter(|c| named(c, "mtd"));
                let cells = cells.map(|c| write(c, depth + 1).trim().to_string());
                in_cells(&cells.collect::<Vec<_>>())
            });
            rows.collect::<Vec<_>>().join("; ")
        }
        _ => in_row(&parts, depth),
    }
}

/// "sin" and "x" are "sin x", and "a" and "x" are "ax".
fn in_row(parts: &[Node], depth: usize) -> String {
    let mut out = String::new();
    let mut after_name = false;
    for node in parts {
        let text = write(*node, depth + 1);
        // The sign for "of" that nobody sees.
        if text.is_empty() {
            continue;
        }
        let is_function = FUNCTIONS.contains(&text.split(['_', '^']).next().unwrap_or(""));
        if after_name && text.starts_with(|c: char| c.is_alphanumeric() || c == '√')
            || is_function && out.ends_with(char::is_alphanumeric)
        {
            out.push(' ');
        }
        let is_name = |t: &str| t.chars().count() > 1 && t.chars().all(char::is_alphabetic);
        after_name = is_name(&text) && (named(node, "mi") || FUNCTIONS.contains(&text.as_str()))
            || is_name(text.split(['_', '^']).next().unwrap_or("")) && text.contains(['_', '^']);
        out += &text;
    }
    out
}

/// Are the first and the last bracket a pair? "(a)(b)" is in no brackets.
fn is_in_brackets(text: &str) -> bool {
    let mut open = 0;
    text.starts_with('(')
        && text.char_indices().all(|(i, c)| {
            open += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            open > 0 || i + c.len_utf8() == text.len()
        })
}

fn accent(sign: &str) -> Option<char> {
    Some(match sign {
        "^" | "ˆ" | "\u{302}" => '\u{302}',
        "¯" | "‾" | "―" | "ˉ" | "\u{305}" | "\u{304}" => '\u{305}',
        "→" | "⃗" => '\u{20d7}',
        "˙" | "\u{307}" => '\u{307}',
        "¨" | "\u{308}" => '\u{308}',
        "~" | "˜" | "\u{303}" => '\u{303}',
        _ => return None,
    })
}
