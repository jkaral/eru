//! Pictures with their names and a text about each: "[Picture]", "Mona Lisa, 1503" and "Oil on wood. …", and
//! then the next picture. The name is the question, and the picture belongs to what stands below it.

use super::{MOST_WORDS, title};
use crate::practise::letters;
use crate::practise::written::point;

/// No name of a picture is longer.
const LONGEST: usize = 100;
/// How many letters there have to be about a picture.
const TEXT: usize = 12;
/// What stands in front of a name below a picture. All but those at the end come with a number.
const FRONTS: &str = "figure fig abbildung abb figura image picture photo plate bild tableau";
const LABELS: [&str; 5] = ["title", "name", "titel", "titre", "título"];

#[derive(Debug, PartialEq)]
pub struct Caption<'a> {
    /// The line of its picture. Pictures next to each other share a name.
    pub picture: usize,
    pub at: usize,
    pub name: &'a str,
}

pub fn is_picture(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("[Picture") && line.ends_with(']')
        || line.starts_with("![") && line.ends_with([']', ')'])
}

/// The names below pictures. Empty when the note isn't a list of pictures: in a report they stand between
/// the paragraphs, and the text goes on below them.
pub fn captions<'a>(lines: &[(&'a str, bool)]) -> Vec<Caption<'a>> {
    let mut out = vec![];
    let mut from = 0;
    for at in 0..=lines.len() {
        let ends = lines
            .get(at)
            .is_none_or(|(l, code)| !code && title(l).is_some());
        if ends {
            let found = in_section(lines, from, at);
            out.extend(if found.is_empty() {
                without_pictures(lines, from, at)
            } else {
                found
            });
            from = at + 1;
        }
    }
    out
}

/// Those between two headings. All pictures there need a name, and nothing stands above the first.
fn in_section<'a>(lines: &[(&'a str, bool)], from: usize, to: usize) -> Vec<Caption<'a>> {
    let filled = (from..to).filter(|at| !lines[*at].0.trim().is_empty());
    let filled: Vec<usize> = filled.collect();
    let pictured = |i: usize| {
        let line = filled.get(i).map(|at| lines[*at]);
        line.is_some_and(|(l, code)| !code && is_picture(l))
    };
    let mut out: Vec<Caption> = vec![];
    let mut i = 0;
    while i < filled.len() {
        let first = i;
        while pictured(i) {
            i += 1;
        }
        let Some(at) = filled.get(i).copied().filter(|_| i > first) else {
            return vec![];
        };
        let Some(name) = name(lines[at].0).filter(|_| !lines[at].1) else {
            return vec![];
        };
        i += 1;
        let start = i;
        while i < filled.len() && !pictured(i) {
            i += 1;
        }
        let text = filled[start..i].iter().map(|at| lines[*at].0);
        let text: usize = text.map(|l| letters(l, char::is_alphabetic)).sum();
        if text < TEXT || out.iter().any(|c| c.name == name) {
            return vec![];
        }
        out.push(Caption {
            picture: filled[first],
            at,
            name,
        });
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

/// A PDF doesn't say where its pictures are. Then "Figure 1: Mona Lisa", "Figure 2: Guernica" and so on
/// have to stand above all text, each with something about it.
fn without_pictures<'a>(lines: &[(&'a str, bool)], from: usize, to: usize) -> Vec<Caption<'a>> {
    let filled = (from..to).filter(|at| !lines[*at].0.trim().is_empty());
    let mut filled: Vec<usize> = filled.collect();
    if filled
        .iter()
        .any(|at| lines[*at].1 || is_picture(lines[*at].0))
    {
        return vec![];
    }
    let found = |at: usize| Some((number(lines[at].0)?, name(lines[at].0)?));
    // The title of a PDF has no sign in front.
    let is_title = |l: &str| l.split_whitespace().count() <= MOST_WORDS && !l.ends_with(['.', ',']);
    if from == 0
        && filled
            .first()
            .is_some_and(|at| found(*at).is_none() && is_title(lines[*at].0.trim()))
    {
        filled.remove(0);
    }
    let mut out: Vec<Caption> = vec![];
    let mut numbers: Vec<usize> = vec![];
    let mut texts: Vec<usize> = vec![];
    for at in filled {
        let line = lines[at].0;
        if let Some((number, name)) = found(at) {
            if numbers.last().is_some_and(|last| last + 1 != number) {
                return vec![];
            }
            numbers.push(number);
            texts.push(0);
            out.push(Caption {
                picture: at,
                at,
                name,
            });
        } else if texts.is_empty() || speaks_of_one(line) {
            // A report goes on around its figures, and says what they show.
            return vec![];
        } else if let Some(text) = texts.last_mut() {
            *text += letters(line, char::is_alphabetic);
        }
    }
    // The page of a report can begin with two figures, but not its first page.
    let is_enough = out.len() > 2 || out.len() == 2 && numbers[0] == 1;
    if !is_enough || texts.iter().any(|text| *text < TEXT) {
        out.clear();
    }
    out
}

/// The 2 of "Figure 2: Guernica"
fn number(line: &str) -> Option<usize> {
    let words = line.trim_matches(['*', '_', ' ', '\t', '\n', '\r']);
    let (front, rest) = words.split_at(words.find([' ', '.', '\u{a0}'])?);
    let front = front.to_lowercase();
    FRONTS.split_whitespace().find(|f| *f == front)?;
    let rest = rest.trim_start_matches(['.', ' ', '\u{a0}']);
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    let has_sign = rest[end..]
        .trim_start()
        .starts_with([':', '.', '-', '–', '—']);
    rest[..end].parse().ok().filter(|_| has_sign)
}

/// "as Figure 2 shows" and "(Fig. 2)"
fn speaks_of_one(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    words.windows(2).any(|pair| {
        let front = pair[0]
            .trim_matches(|c: char| !c.is_alphabetic())
            .to_lowercase();
        pair[1].starts_with(|c: char| c.is_ascii_digit())
            && FRONTS.split_whitespace().any(|f| f == front)
    })
}

/// "Mona Lisa, 1503" in "Figure 1: Mona Lisa, 1503" and in "*Mona Lisa, 1503*"
fn name(line: &str) -> Option<&str> {
    let marks = ['*', '_', ' ', '\t', '\n', '\r'];
    let words = line.trim_matches(marks);
    let name = bare(words).trim_matches(marks);
    let is_it = (2..=LONGEST).contains(&name.chars().count())
        && point(line).is_none()
        && name.starts_with(|c: char| c.is_alphanumeric() && !c.is_lowercase())
        && name.contains(char::is_alphabetic)
        && !name.ends_with(['.', ':', '?', '!', ',', ';', '|'])
        && !name.contains(". ");
    is_it.then_some(name)
}

fn bare(words: &str) -> &str {
    let (front, rest) = words.split_at(words.find([' ', '.', ':']).unwrap_or(words.len()));
    let front = front.to_lowercase();
    if LABELS.contains(&front.as_str()) {
        return rest.strip_prefix(':').unwrap_or(words);
    }
    if !FRONTS.split_whitespace().any(|f| f == front) {
        return words;
    }
    let rest = rest.trim_start_matches(['.', ' ', '\u{a0}']);
    let name =
        rest.trim_start_matches(|c: char| c.is_ascii_digit() || ".:-–— *_\u{a0}".contains(c));
    if rest.starts_with(|c: char| c.is_ascii_digit()) && !name.is_empty() {
        name
    } else {
        words
    }
}

#[cfg(test)]
mod tests {
    use super::super::{marked_up, parts};
    use super::*;

    fn found(note: &str) -> Vec<&str> {
        let lines: Vec<(&str, bool)> = marked_up(note).collect();
        captions(&lines).into_iter().map(|c| c.name).collect()
    }

    #[test]
    fn a_picture_is_known_by_the_name_below_it() {
        let wanted = ["Mona Lisa, 1503", "Guernica, 1937"];
        for note in [
            "[Picture]\nMona Lisa, 1503\nOil on wood, by Leonardo.\n[Picture]\nGuernica, 1937\nOil on canvas, by Picasso.\n",
            "# Art\n\n[Picture: a woman]\n\nFigure 1: Mona Lisa, 1503\nOil on wood, by Leonardo.\n\n[Picture, see page 2]\n[Picture]\nFigure 2. Guernica, 1937\n- oil on canvas\n- by Picasso\n",
            "![[a.png]]\n**Mona Lisa, 1503**\nOil on wood, by Leonardo.\n\n![](b.png)\n*Guernica, 1937*\nOil on canvas, by Picasso.\n",
            "[Picture]\nTitle: Mona Lisa, 1503\nArtist: Leonardo da Vinci\n[Picture]\nTitle: Guernica, 1937\nArtist: Pablo Picasso\n",
        ] {
            assert_eq!(found(note), wanted, "{note}");
            let parts: Vec<_> = parts(note, None);
            let names: Vec<&str> = parts.iter().map(|p| &*p.name).collect();
            assert_eq!(names, wanted, "{note}");
            for part in parts {
                assert!(is_picture(part.text.lines().next().unwrap()), "{part:?}");
            }
        }
    }

    #[test]
    fn pictures_below_a_heading_belong_to_it() {
        let note = "# Art\n## Renaissance\n[Picture]\nMona Lisa\nOil on wood, by Leonardo.\n[Picture]\nPrimavera\nTempera, by Botticelli.\n\
                    ## Baroque\nThe light falls on a few faces, and all others stay dark.\n";
        let names: Vec<String> = parts(note, None).into_iter().map(|p| p.name).collect();
        let wanted = [
            "Renaissance: Mona Lisa",
            "Renaissance: Primavera",
            "Baroque",
        ];
        assert_eq!(names, wanted);
    }

    #[test]
    fn pictures_in_a_text_are_no_list() {
        for note in [
            "",
            "[Picture]\nMona Lisa, 1503\nOil on wood, by Leonardo.\n",
            "The cell has a membrane.\n[Picture]\nFigure 1: The membrane\nIt has two layers of lipids.\n[Picture]\nFigure 2: The nucleus\nIt holds the DNA of the cell.\n",
            "[Picture]\nMona Lisa, 1503\n[Picture]\nGuernica, 1937\n",
            "[Picture]\nIt was painted in Florence.\nOil on wood, by Leonardo.\n[Picture]\nGuernica, 1937\nOil on canvas, by Picasso.\n",
            "## One\n[Picture]\nFigure 1: Growth\nThe plants grew for a week.\n## Two\n[Picture]\nFigure 2: Loss\nThe plants lost their leaves.\n",
        ] {
            assert!(found(note).is_empty(), "{note}: {:?}", found(note));
        }
    }

    #[test]
    fn a_pdf_has_only_the_names_of_its_pictures() {
        let wanted = ["Mona Lisa, 1503", "Guernica, 1937"];
        for note in [
            "Art history: works\n\nFigure 1: Mona Lisa, 1503\n\nOil on wood, by Leonardo. It has soft\nedges.\n\nFigure 2: Guernica, 1937\n\nOil on canvas, by Picasso.\n",
            "# Art\n\nAbb. 1 – Mona Lisa, 1503\nOil on wood, by Leonardo.\nAbb. 2 – Guernica, 1937\nOil on canvas, by Picasso.\n",
        ] {
            assert_eq!(found(note), wanted, "{note}");
            let parts = parts(note, None);
            let names = parts
                .iter()
                .map(|p| &*p.name)
                .filter(|n| wanted.contains(n));
            assert_eq!(names.count(), 2, "{parts:?}");
        }
        for note in [
            // The page of a report
            "Growth of plants\n\nThe plants grew for a week.\n\nFigure 1: Growth\n\nThey lost their leaves after it.\n\nFigure 2: Loss\n\nNo plant was left in the end.\n",
            "Results\n\nFigure 1: Growth\n\nThe plants grew, as Figure 1 shows.\n\nFigure 2: Loss\n\nNo plant was left in the end.\n",
            "Figure 4: Growth\n\nThe plants grew for a week.\n\nFigure 5: Loss\n\nNo plant was left in the end.\n",
            "Figure 1: Growth\n\nFigure 2: Loss\n\nNo plant was left in the end.\n",
            "Art\n\nFigure 1 Mona Lisa\n\nOil on wood, by Leonardo.\n\nFigure 2 Guernica\n\nOil on canvas, by Picasso.\n",
        ] {
            assert!(found(note).is_empty(), "{note}: {:?}", found(note));
        }
    }
}
