//! What note apps put in a note that isn't the student's own text. It is of no use when practising.

use super::parts::marked_up;
use super::without_id;

/// The note without Notion's properties, Obsidian's comments, the texts around an Excalidraw
/// drawing, and Logseq's references to other blocks.
pub fn without_app_marks(text: &str) -> String {
    let text = without_fields_of_page(text);
    let text = without_comments(&text);
    let is_drawing = text.contains(EXCALIDRAW);
    let has_cards = text.lines().any(is_card);
    let mut out = String::with_capacity(text.len());
    let (mut in_box, mut in_query, mut before) = (false, false, "");
    for (line, code) in marked_up(&text) {
        let title = line.trim_start_matches('#').trim();
        if code {
            // A list that Obsidian makes: the note has only the question for it.
            in_query |= is_query(line);
            if !in_query {
                out += line;
            }
            before = line;
            continue;
        }
        in_query = false;
        // What is in a box has four spaces before it, and would be code.
        in_box &= line.trim().is_empty() || line.starts_with("    ") || line.starts_with('\t');
        let line = match line.strip_prefix("    ").or(line.strip_prefix('\t')) {
            Some(inside) if in_box => inside,
            _ => line,
        };
        let is_defined = !before.trim().is_empty() && line.starts_with(": ");
        // "What is ATP?", then "?" alone, then the answer.
        let is_asked = before.trim_end().ends_with('?') && before.trim() != "?";
        let line = if is_defined {
            line[2..].trim_start()
        } else {
            line
        };
        before = line;
        if is_field_of_block(line) {
            continue;
        }
        let line = match without_id(line) {
            left if left.len() < line.len() => without_fields(left) + "\n",
            _ => without_fields(line),
        };
        let line = line.as_str();
        let of_drawing = line.contains(EXCALIDRAW)
            || (line.starts_with('#') && EXCALIDRAW_TITLES.contains(&title));
        if let Some(name) = box_name(line) {
            in_box = !line.starts_with(':');
            if !name.is_empty() {
                out += &format!("**{name}**\n\n");
            }
        } else if PLACES.contains(&line.trim().to_lowercase().as_str())
            || ((has_cards || is_asked) && line.trim() == "?")
            || (is_drawing && of_drawing)
        {
        } else if let Some((before, after)) = special_box(line) {
            out += before;
            out += "[ ]";
            out += after;
        } else if line.contains("((") || line.contains("{{") {
            let left = without_logseq(line);
            // Nothing but the dot of the list was next to it.
            if left == line || left.contains(char::is_alphanumeric) {
                out += &left;
            }
        } else {
            out += line;
        }
    }
    out
}

const EXCALIDRAW: &str = "Switch to EXCALIDRAW VIEW";
const EXCALIDRAW_TITLES: [&str; 3] = ["Excalidraw Data", "Text Elements", "Drawing"];

/// Properties that hardly anyone would write a definition of right below a title.
const NOTION: [&str; 14] = [
    "Created",
    "Created time",
    "Created by",
    "Last edited",
    "Last edited time",
    "Last edited by",
    "Last updated",
    "Tags",
    "Status",
    "Date",
    "Due",
    "Due date",
    "Class",
    "Course",
];

/// The note without what Notion or Logseq wrote above its text: when it was made, its tags, its class.
pub fn without_fields_of_page(text: &str) -> String {
    let text = without_notion(text);
    let fields = text.lines().map_while(field);
    let is_page = fields.clone().any(|name| LOGSEQ.contains(&name));
    let long = if is_page { fields.count() } else { 0 };
    let lines = text.split_inclusive('\n');
    lines.skip(long).collect()
}

/// What Logseq writes at the top of a page, as in "tags:: biology".
const LOGSEQ: [&str; 11] = [
    "title",
    "tags",
    "alias",
    "type",
    "icon",
    "public",
    "created",
    "created-at",
    "updated-at",
    "template",
    "exclude-from-graph-view",
];

/// The name in "name:: value". A card has a capital letter at its start, or a few words.
fn field(line: &str) -> Option<&str> {
    let (name, value) = line.split_once("::")?;
    let is_name = |c: char| c.is_ascii_lowercase() || "-._".contains(c) || c.is_ascii_digit();
    let is_field = !name.is_empty() && name.chars().all(is_name);
    (is_field && (value.trim().is_empty() || value.starts_with(' '))).then_some(name)
}

/// "collapsed:: true" and "id:: 64f0…" below a point, which Logseq hides.
fn is_field_of_block(line: &str) -> bool {
    field(line.trim_start()).is_some_and(|name| {
        ["collapsed", "id", "background-color", "heading"].contains(&name)
            || name.starts_with("logseq.")
            || name.starts_with("card-")
    })
}

/// Notion exports the properties of a page as lines below its title: "Created: December 3".
fn without_notion(text: &str) -> String {
    let after_title = || {
        let (title, rest) = text.trim_start().split_once('\n')?;
        let rest = rest
            .strip_prefix('\n')
            .filter(|_| title.starts_with("# "))?;
        let end = rest.find("\n\n").map_or(rest.len(), |at| at + 1);
        let names = || {
            let lines = rest[..end].lines();
            lines.map(|l| l.split_once(':').map_or("", |(name, _)| name))
        };
        let are_names = names().all(|n| !n.is_empty() && n.chars().count() <= 30);
        let known = names().any(|n| NOTION.contains(&n));
        (are_names && known).then(|| format!("{title}\n{}", &rest[end..]))
    };
    after_title().unwrap_or_else(|| text.to_string())
}

/// Where the app puts a table of contents or begins a new page.
const PLACES: [&str; 5] = ["[toc]", "[[toc]]", "[[_toc_]]", "\\pagebreak", "\\newpage"];

/// "```dataview", which stands for a list Obsidian makes.
fn is_query(line: &str) -> bool {
    let name = line.trim().trim_start_matches('`');
    name.len() < line.trim().len() && ["dataview", "dataviewjs", "tasks", "query"].contains(&name)
}

/// The title of a coloured box, as in ":::tip Remember" and `!!! note "Remember"`. It is empty for
/// one without a title, and for the ":::" at its end.
fn box_name(line: &str) -> Option<&str> {
    let line = line.trim_end();
    if let Some(after) = line.strip_prefix(":::") {
        let after = after.trim_start_matches(':').trim_start();
        let is_kind = |c: char| c.is_ascii_lowercase() || c == '-';
        let name = after.trim_start_matches(is_kind);
        // "::: {.callout-note}", and "::: Water" isn't a box.
        let is_box = name.is_empty() || name.starts_with([' ', '[', '{']);
        return is_box.then(|| match name.trim() {
            n if n.starts_with('{') => "",
            n => n.trim_matches(['[', ']']),
        });
    }
    let after = ["!!! ", "??? ", "???+ "]
        .iter()
        .find_map(|m| line.strip_prefix(m))?;
    let kind = after.split(' ').next()?;
    let is_kind = !kind.is_empty() && kind.chars().all(|c| c.is_ascii_lowercase() || c == '-');
    let title = after[kind.len()..].trim();
    let is_title =
        title.is_empty() || (title.len() > 1 && title.starts_with('"') && title.ends_with('"'));
    (is_kind && is_title).then(|| title.trim_matches('"'))
}

/// "ATP::A carrier of energy", as Obsidian's cards are written. In code it is "std::sort".
fn is_card(line: &str) -> bool {
    let line = line.trim().trim_start_matches(['-', '*', ' ']);
    let Some((front, back)) = line.split_once("::") else {
        return false;
    };
    let is_text = !line.contains([';', '(', '<', '`', '&']) && !line.contains("std::");
    let back = back.trim_start_matches(':');
    is_text
        && front.starts_with(char::is_uppercase)
        && front.split(' ').count() <= 6
        && (back.contains(' ') || back.starts_with(char::is_uppercase))
}

/// "topic:: cells" is a field for Obsidian's Dataview, "ATP::a carrier" a card to learn, and
/// "^[like this]" a footnote in the text.
fn without_fields(line: &str) -> String {
    let mut line = line.to_string();
    if let Some(at) = line.find("::") {
        let after = line[at..].trim_start_matches(':');
        let is_name = line[..at].ends_with(|c: char| c.is_alphanumeric() || c == ')');
        // Anki's "{{c1::ATP}}" is for `without_logseq`.
        let is_name = is_name && !line[..at].contains("{{");
        let marks = line.len() - at - after.len();
        if is_name && marks <= 3 && (after.starts_with(' ') || is_card(&line)) {
            line = format!("{}: {}", &line[..at], after.trim_start_matches(' '));
        }
    }
    while let Some(at) = line
        .find("^[")
        .filter(|at| line[..*at].matches('$').count().is_multiple_of(2))
    {
        let Some(end) = line[at..].find(']') else {
            break;
        };
        let note = format!(" ({})", &line[at + 2..at + end]);
        line.replace_range(at..=at + end, &note);
    }
    line
}

/// "%% only for myself %%", over any number of lines.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let mut hidden_until = 0;
    for (line, code) in marked_up(text) {
        let end = at + line.len();
        let mut from = at.max(hidden_until);
        while from < end {
            let open = text[from..end].find("%%").filter(|_| !code);
            let closed = open.and_then(|open| {
                let inside = from + open + 2;
                Some((from + open, inside + text[inside..].find("%%")? + 2))
            });
            let Some((open, close)) = closed else {
                out += &text[from..end];
                break;
            };
            out += &text[from..open];
            hidden_until = close;
            from = close;
        }
        at = end;
    }
    out
}

/// "- [/] half done" and "- [!] important" are boxes to tick in many Obsidian themes.
fn special_box(line: &str) -> Option<(&str, &str)> {
    let start = line.trim_start();
    let words = start.strip_prefix(['-', '*', '+'])?.strip_prefix(" [")?;
    let sign = words.chars().next().filter(|c| "/>!?*<".contains(*c))?;
    let after = words[sign.len_utf8()..].strip_prefix(']')?;
    let before = line.len() - words.len() - 1;
    after.starts_with(' ').then_some((&line[..before], after))
}

/// "((63f1a2b3-…))" is another block, and "{{embed [[Kinetics]]}}" shows another page there.
fn without_logseq(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("((").into_iter().chain(rest.find("{{")).min() {
        out += &rest[..at];
        let from = &rest[at..];
        let Some((shown, after)) = block(from).or_else(|| command(from)) else {
            out += &from[..2];
            rest = &from[2..];
            continue;
        };
        out += shown;
        rest = after;
    }
    out + rest
}

fn block(from: &str) -> Option<(&str, &str)> {
    let (id, after) = from.strip_prefix("((")?.split_once("))")?;
    let is_id = id.len() == 36 && id.chars().all(|c| c == '-' || c.is_ascii_hexdigit());
    is_id.then_some(("", after))
}

fn command(from: &str) -> Option<(&str, &str)> {
    let (inside, after) = from.strip_prefix("{{")?.split_once("}}")?;
    // Anki's words to guess, some with a hint: "{{c1::ATP::a carrier}}".
    let anki = inside.strip_prefix('c').and_then(|c| c.split_once("::"));
    if let Some((_, value)) = anki.filter(|(n, _)| n.parse::<u8>().is_ok()) {
        return Some((value.split("::").next()?, after));
    }
    let (name, value) = inside.split_once(' ')?;
    match name {
        // A word to guess.
        "cloze" => Some((value, after)),
        "embed" if value.starts_with("[[") => Some((value, after)),
        "embed" | "query" | "video" | "youtube" | "renderer" | "tweet" | "twitter" => {
            Some(("", after))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_out_what_the_apps_wrote() {
        let id = "((63f1a2b3-1234-4abc-9abc-0123456789ab))";
        for (note, left) in [
            (
                "# Enzymes\n\nCreated: December 3, 2026 4:00 PM\nReviewed: No\n\nThey are proteins\n",
                "# Enzymes\n\nThey are proteins\n",
            ),
            (
                ":::tip Remember\nATP is energy\n:::\n::: {.callout-note}\nCells\n:::\n",
                "**Remember**\n\nATP is energy\nCells\n",
            ),
            (
                "!!! note \"Heads up\"\n    Cells divide\n\n    - twice\n\n??? question\n    Why\nNo box\n",
                "**Heads up**\n\nCells divide\n\n- twice\n\nWhy\nNo box\n",
            ),
            ("Osmosis\n: Water moves\n", "Osmosis\nWater moves\n"),
            (
                "[TOC]\ntopic:: cells\n```dataview\nLIST FROM #bio\n```\nWet^[like rain] air\n",
                "topic: cells\nWet (like rain) air\n",
            ),
            (
                "Mitosis::One nucleus divides\nMeiosis:::Two\nWhat is ATP?\n?\nEnergy\n",
                "Mitosis: One nucleus divides\nMeiosis: Two\nWhat is ATP?\nEnergy\n",
            ),
            ("They work %%ask about this%% fast\n", "They work  fast\n"),
            ("one\n%%\nmine\n\nalone\n%%\ntwo\n", "one\n\ntwo\n"),
            (
                "==⚠  Switch to EXCALIDRAW VIEW in the MORE OPTIONS menu ⚠==\n# Excalidraw Data\n## Text Elements\nKrebs cycle\n%%\n## Drawing\n```json\n%%",
                "Krebs cycle\n",
            ),
            (
                &format!("- one\n- {id}\n- as in {id}\n"),
                "- one\n- as in \n",
            ),
            (
                "- [/] half\n- the {{c1::cell}} has {{c2::ATP::a carrier}}\n",
                "- [ ] half\n- the cell has ATP\n",
            ),
            (
                "The {{c1::Cell}} makes {{c2::ATP::a carrier}}\n",
                "The Cell makes ATP\n",
            ),
            (
                "A cell divides ^a1b2c3\n\n| a |\n\n^the-table\n2 ^3\n",
                "A cell divides\n\n| a |\n\n\n2 ^3\n",
            ),
            (
                "- {{embed [[Kinetics]]}}\n- {{query (todo now)}}\n- The {{cloze cell}} wall\n",
                "- [[Kinetics]]\n- The cell wall\n",
            ),
        ] {
            assert_eq!(without_app_marks(note), left);
        }
    }

    #[test]
    fn leaves_out_what_logseq_hides() {
        let note = "title:: Cells\ntags:: bio\n\n- Mitosis\n  collapsed:: true\n\t- Two cells\n\t  id:: 64f0a1b2\n";
        let left = "\n- Mitosis\n\t- Two cells\n";
        assert_eq!(without_app_marks(note), left);
        // Cards, and a field that someone made up.
        let cards = "osmosis:: water moves\nMitosis:: Two cells\n";
        assert_eq!(without_fields_of_page(cards), cards);
    }

    #[test]
    fn leaves_what_a_student_wrote() {
        for note in [
            "# Enzymes\n\nSubstrate: what an enzyme works on\nCofactor: helps it\n",
            "# War\n\nDate: 1914\nIt began in Sarajevo\n\nMore\n",
            "```matlab\n%% part 1\nx = 1\n%% part 2\n```\n",
            "a gain of 5%% or so\n",
            "f((a + b)) and $x^{{2 a}}$\n",
            "Use std::vector for it, and f :: Int -> Int\n",
            "::: Water\n!!! Important\n??? no idea\nWhy\n?\n",
            "    x = 1\n    y = 2\n",
            ": what is this\n$x^[2]$\n",
            "- [1] Smith, 2004\n- [x] done\n",
        ] {
            assert_eq!(without_app_marks(note), note);
        }
    }
}
