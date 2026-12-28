//! Typed notes can carry pictures and drawings as text: thousands of letters that say nothing.
//! AI apps would read them all, and searches would show them.

use std::collections::HashSet;

/// Unbroken letters from here on can be data. The longest words and web addresses are shorter, or
/// have other signs in them.
const LONG: usize = 200;

/// The note without the data in it.
pub fn without_data(text: &str) -> String {
    if !has_data(text) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<String> = None;
    for line in text.split_inclusive('\n') {
        let start = line.trim();
        if let Some(end) = &fence {
            if start.starts_with(end.as_str()) {
                fence = None;
            }
            continue;
        }
        // Drawings of Obsidian's Excalidraw.
        if let Some(ticks) = start.strip_suffix("compressed-json")
            && ticks.len() >= 3
            && ticks.chars().all(|c| c == '`')
        {
            fence = Some(ticks.to_string());
            continue;
        }
        out += &short_line(line);
    }
    out
}

/// The note without the properties (tags and such) Obsidian keeps between two lines of "---" at
/// its start.
pub fn without_properties(text: &str) -> &str {
    let rest = text.trim_start_matches('\u{feff}');
    let Some((first, rest)) = rest.split_once('\n') else {
        return text;
    };
    if first.trim_end() != "---" {
        return text;
    }
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        at += line.len();
        if line.trim_end() == "---" {
            return &rest[at..];
        }
    }
    text
}

pub fn has_data(text: &str) -> bool {
    text.contains("```compressed-json") || runs(text).any(is_data)
}

/// Pieces of a text that only have letters data is written in (base64).
fn runs(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '+' && c != '/')
        .filter(|run| run.len() >= LONG)
}

/// A row of DNA is long too, but has few kinds of letters.
fn is_data(run: &str) -> bool {
    run.bytes().collect::<HashSet<_>>().len() > 30
}

fn short_line(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    for run in runs(line).filter(|r| is_data(r)) {
        let Some((before, after)) = rest.split_once(run) else {
            break;
        };
        // "data:image/png;base64," says what comes next.
        let kept = match before.rfind("data:") {
            Some(at) if before.ends_with(";base64,") => &before[..at],
            _ => before,
        };
        out += kept;
        rest = after.trim_start_matches('=');
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(letters: usize) -> String {
        const KINDS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        (0..letters)
            .map(|i| KINDS[(i * 37 + i / 64) % 64] as char)
            .collect()
    }

    #[test]
    fn takes_out_pictures_and_drawings() {
        let picture = format!(
            "ATP ![cell](data:image/png;base64,{}==) and more\n",
            data(5000)
        );
        assert_eq!(without_data(&picture), "ATP ![cell]() and more\n");
        let two = format!("a {} b {} c", data(300), data(400));
        assert_eq!(without_data(&two), "a  b  c");
        let drawing = format!(
            "## Text Elements\nKrebs cycle ^x1\n%%\n## Drawing\n```compressed-json\n{}\n\n{}\n```\n%%\nafter",
            data(256),
            data(40)
        );
        let left = "## Text Elements\nKrebs cycle ^x1\n%%\n## Drawing\n%%\nafter";
        assert_eq!(without_data(&drawing), left);
    }

    #[test]
    fn keeps_what_someone_wrote() {
        let address = format!(
            "https://example.com/{}",
            "some-page/and_another?x=1&".repeat(20)
        );
        for text in [
            "ACGTTGCA".repeat(100),
            "a".repeat(5000),
            "細胞は生命の基本単位".repeat(100),
            address,
            "```json\n{\"a\": 1}\n```\n".into(),
        ] {
            assert_eq!(without_data(&text), text);
        }
    }
}
