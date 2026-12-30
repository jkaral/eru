//! What note apps put in a note that isn't the student's own text. It is of no use when practising.

use super::parts::marked_up;

/// The note without Notion's properties, Obsidian's comments, the texts around an Excalidraw
/// drawing, and Logseq's references to other blocks.
pub fn without_app_marks(text: &str) -> String {
    let text = without_notion(text);
    let text = without_comments(&text);
    let is_drawing = text.contains(EXCALIDRAW);
    let mut out = String::with_capacity(text.len());
    for (line, code) in marked_up(&text) {
        let title = line.trim_start_matches('#').trim();
        if code {
            out += line;
        } else if is_drawing
            && (line.contains(EXCALIDRAW)
                || (line.starts_with('#') && EXCALIDRAW_TITLES.contains(&title)))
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
    let sign = words.chars().next().filter(|c| "/>-!?*<".contains(*c))?;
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
                "- {{embed [[Kinetics]]}}\n- {{query (todo now)}}\n- The {{cloze cell}} wall\n",
                "- [[Kinetics]]\n- The cell wall\n",
            ),
        ] {
            assert_eq!(without_app_marks(note), left);
        }
    }

    #[test]
    fn leaves_what_a_student_wrote() {
        for note in [
            "# Enzymes\n\nSubstrate: what an enzyme works on\nCofactor: helps it\n",
            "# War\n\nDate: 1914\nIt began in Sarajevo\n\nMore\n",
            "```matlab\n%% part 1\nx = 1\n%% part 2\n```\n",
            "a gain of 5%% or so\n",
            "f((a + b)) and $x^{{2 a}}$\n",
            "- [1] Smith, 2004\n- [x] done\n",
        ] {
            assert_eq!(without_app_marks(note), note);
        }
    }
}
