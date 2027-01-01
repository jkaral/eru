//! Paragraphs that begin with their name: "**Encoding.** Turning what we see into …", as in a textbook.
//! Each is a part of the note. A list of short definitions isn't: it stays whole.

use super::{in_bold, is_name, title};
use crate::practise::letters;
use crate::practise::written::{indent, point};

/// These say what a paragraph is for, not what it is about.
const NO_NAMES: &str =
    "note notes example examples important remember warning tip hint remark proof
    exercise question answer solution source sources figure fig table summary nb ps";
/// How many letters the paragraphs have, on average. "**Osmosis:** water moves" is a definition, and with
/// a colon or a dash only a whole paragraph is something else.
const LONG: usize = 25;
const LONG_WITH_COLON: usize = 100;

/// The names, and where the text behind each of them begins. Empty when the note isn't written that way.
pub fn names<'a>(lines: &[(&'a str, bool)]) -> Vec<Option<(&'a str, usize)>> {
    // The name of the note can stand above them.
    let titles = lines.iter().filter(|(l, code)| !code && title(l).is_some());
    if titles.count() > 1 || lines.iter().any(|(l, code)| !code && in_bold(l).is_some()) {
        return vec![];
    }
    let found = lines.iter().map(|(l, code)| name(l).filter(|_| !code));
    let all: Vec<Option<(&str, usize, bool)>> = found.collect();
    let Some(first) = all.iter().position(Option::is_some) else {
        return vec![];
    };
    let count = all.iter().flatten().count();
    let others = lines[first..].iter().zip(&all[first..]);
    let others = others.filter(|((line, _), name)| {
        name.is_none() && !line.trim().is_empty() && point(line).is_none() && indent(line) == 0
    });
    let text = lines[first..]
        .iter()
        .map(|l| letters(l.0, char::is_alphabetic));
    let named = all
        .iter()
        .flatten()
        .map(|n| letters(n.0, char::is_alphabetic));
    let long = text.sum::<usize>().saturating_sub(named.sum());
    let has_stops = all.iter().flatten().all(|n| n.2);
    let least = if has_stops { LONG } else { LONG_WITH_COLON };
    if count < 2 || others.count() > count || long < least * count {
        return vec![];
    }
    let all = all.into_iter();
    all.map(|n| n.map(|(name, at, _)| (name, at))).collect()
}

/// "**Encoding.** Turning …", "**Encoding**: turning …" and "**Encoding** – turning …": the name, where the
/// text begins, and whether a full stop is between them.
fn name(line: &str) -> Option<(&str, usize, bool)> {
    let (name, rest) = line.strip_prefix("**")?.split_once("**")?;
    let text = rest.trim_start_matches([' ', ':', '.', '–', '—', '-']);
    let signs = &rest[..rest.len() - text.len()];
    let has_sign = name.ends_with(['.', ':']) || signs.contains(['.', ':', '–', '—', '-']);
    let has_stop = name.ends_with('.') || signs.starts_with('.');
    let bare = name.trim_end_matches(['.', ':']).trim();
    let first = bare
        .split(|c: char| !c.is_alphabetic())
        .next()?
        .to_lowercase();
    let is_it = has_sign
        && is_name(bare)
        && bare.starts_with(|c: char| c.is_alphanumeric() && !c.is_lowercase())
        && !bare.contains(['.', '?', '!', '='])
        && !NO_NAMES.split_whitespace().any(|n| n == first)
        && !text.trim().is_empty();
    is_it.then_some((bare, line.len() - text.len(), has_stop))
}

#[cfg(test)]
mod tests {
    use super::super::marked_up;
    use super::*;

    fn found(note: &str) -> Vec<&str> {
        let lines: Vec<(&str, bool)> = marked_up(note).collect();
        let all = names(&lines).into_iter().flatten();
        all.map(|(name, _)| name).collect()
    }

    #[test]
    fn paragraphs_that_begin_with_their_name_are_parts() {
        let note = "# Memory\n**Encoding.** Turning what we see into a form to store.\n\
                    **Storage**. Keeping it over time, for seconds or for years.\n";
        assert_eq!(found(note), ["Encoding", "Storage"]);
        let long = "Two blocks faced each other, so a small quarrel between two countries pulled in \
                    all of the others, one by one, within a few days.";
        let note = format!("**Alliances:** {long}\n\nMore of it.\n**Army** – {long}\n");
        assert_eq!(found(&note), ["Alliances", "Army"]);
    }

    #[test]
    fn other_notes_have_no_such_names() {
        for note in [
            "**Osmosis:** water moves through a membrane\n**Diffusion:** particles spread out\n",
            "**Only.** One paragraph begins with a name, and that is not enough.\n",
            "**Note.** Bring the blue notebook to the lab on Monday.\n**Tip.** Bring the goggles to the lab as well.\n",
            "## One\n**Encoding.** Turning what we see into a form to store.\n## Two\n**Storage.** Keeping it over time, for seconds or years.\n",
            "**Robespierre** did it, and nobody else could have done it.\n**Danton** helped him for a year and then no more.\n",
            "```\n**Encoding.** Turning what we see into a form to store.\n**Storage.** Keeping it over time, for years.\n```\n",
        ] {
            assert!(found(note).is_empty(), "{note}: {:?}", found(note));
        }
    }
}
