//! The parts of a typed note. A whole note is one page in eru, however long it is, and "what do you
//! remember about this?" is only a fair question about a part of it. The headings say where the
//! parts are. Where there are none, a long text is cut between its paragraphs.

mod captions;
pub mod cases;
mod names;
mod report;
mod statements;
mod unmarked;

use super::{cut, heading, letters, written};
use crate::ingest::is_flagged_in;
use crate::typed::{has_flashcards, without_properties};

/// With fewer letters than this under a heading, there is nothing to remember.
const EMPTY: usize = 8;
/// Text without a heading needs more to be worth a question.
const NO_HEADING: usize = 25;
/// Parts longer than this are cut, into pieces of about `PIECE`.
const LONG: usize = 2_400;
const PIECE: usize = 1_200;
/// How high a heading is that isn't written as one: below all others.
const OTHER: usize = 7;
/// Longer lines in bold or capitals are sentences.
const LONGEST_NAME: usize = 60;
/// A first line with more words than this is no title, unless it is written as one.
const MOST_WORDS: usize = 4;

#[derive(Debug, PartialEq)]
pub struct Part {
    /// "Krebs cycle: Steps": its heading, behind the one above it.
    pub name: String,
    pub text: String,
    /// The student marked something in it to come back to.
    pub marked: bool,
}

/// The parts of a typed note, in order. Empty when it's short enough to be asked about whole. `file`
/// is the title of the note's file, if it says something.
pub fn parts(note: &str, file: Option<&str>) -> Vec<Part> {
    let body = without_properties(note);
    let has_cards = has_flashcards(note);
    let is_flagged = |text: &str| is_flagged_in(text, has_cards);
    // A mark in its properties is about the whole note.
    let all_marked = is_flagged(&note[..note.len() - body.len()]);
    let mut out = vec![];
    for section in sections(body) {
        let least = if section.name.is_empty() {
            NO_HEADING
        } else {
            EMPTY
        };
        let marked = section.marked || is_flagged(&section.text);
        if letters(&section.text, char::is_alphanumeric) < least && !marked {
            continue;
        }
        let pieces = pieces(&section.text);
        let file = file.filter(|_| pieces.len() == 1 && !has_title(&section.text));
        for (i, text) in pieces.into_iter().enumerate() {
            let first = heading(&text);
            let name = match (section.name.as_str(), i) {
                ("", _) if let Some(file) = file => file.to_string(),
                ("", _) => first,
                (name, 0) => name.to_string(),
                (name, _) if first.is_empty() => format!("{name}, part {}", i + 1),
                (name, _) => format!("{name}: {first}"),
            };
            out.push(Part {
                name: cut(&name),
                marked: all_marked || (i == 0 && section.marked) || is_flagged(&text),
                text,
            });
        }
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

/// Every part with something in it, also when there is only one.
pub fn filled(body: &str) -> Vec<Part> {
    let has_text = |s: &Section| letters(&s.text, char::is_alphanumeric) >= EMPTY;
    let all = sections(body).into_iter().filter(has_text);
    all.map(|s| Part {
        name: if s.name.is_empty() {
            heading(&s.text)
        } else {
            cut(&s.name)
        },
        text: s.text,
        marked: s.marked,
    })
    .collect()
}

/// Does a note begin with a sentence, and not with a title? In Obsidian the title is the name of the
/// file. The first sentence as a question would give the answer away.
pub fn begins_with_text(note: &str, first: &str) -> bool {
    let all = sections(without_properties(note));
    let top = &all[0];
    letters(&top.text, char::is_alphanumeric) > 0
        && heading(&top.text) == first
        && !has_title(&top.text)
}

/// Is the first line of a text a title, such as "Krebs cycle", with something below it?
fn has_title(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let Some(first) = lines.next() else {
        return false;
    };
    let is_plain = |c: char| c.is_alphanumeric() || " -'’()/&".contains(c);
    let is_point = first.starts_with(['-', '(']) || first.starts_with(|c: char| c.is_ascii_digit());
    let is_short = first.split_whitespace().count() <= MOST_WORDS && first.chars().all(is_plain);
    is_short && !is_point && lines.next().is_some()
}

/// The one part of a note that has something in it, when `first`, the first heading there is, has
/// nothing below it. A template that was only partly filled in is about what was filled in.
pub fn only_filled(note: &str, first: &str) -> Option<String> {
    let has_text = |s: &Section| letters(&s.text, char::is_alphanumeric) >= EMPTY;
    let (mut filled, empty): (Vec<_>, Vec<_>) = sections(without_properties(note))
        .into_iter()
        .partition(has_text);
    let is_empty = empty.iter().any(|s| !s.is_title && cut(&s.name) == first);
    let only = filled.pop().filter(|_| filled.is_empty() && is_empty)?;
    (!only.name.is_empty()).then(|| cut(&only.name))
}

struct Section {
    name: String,
    /// The name of the whole note, and not of a part.
    is_title: bool,
    marked: bool,
    text: String,
}

fn sections(body: &str) -> Vec<Section> {
    let all: Vec<(&str, bool)> = marked_up(body).collect();
    let mut lines: Vec<(&str, Option<(usize, &str)>)> = vec![];
    let statements: Vec<Option<(&str, usize)>> = (0..all.len())
        .map(|i| {
            let above = i.checked_sub(1).map_or("", |i| all[i].0);
            let (line, code) = all[i];
            statements::statement(line, above).filter(|_| !code)
        })
        .collect();
    let has_statements = statements.iter().flatten().count() > 1;
    let report = report::labels(&all);
    let is_report = report.iter().any(Option::is_some);
    let has_others = is_report || has_statements || !cases::names(&all).is_empty();
    let names = if has_others {
        vec![]
    } else {
        names::names(&all)
    };
    let mut skip = false;
    for (i, (line, code)) in all.iter().enumerate() {
        if std::mem::take(&mut skip) {
            continue;
        }
        let above = i.checked_sub(1).map_or("", |i| all[i].0);
        let below = all.get(i + 1).map_or("", |l| l.0);
        let under = underlined(above, line, below).filter(|_| !code);
        // The line below the words is part of the heading.
        skip = under.is_some();
        let title = if *code { None } else { title(line) };
        let statement = statements[i].filter(|_| has_statements);
        if let Some((name, at)) = statement.or(report[i]).or_else(|| *names.get(i)?) {
            lines.push((&line[..at], Some((OTHER, name))));
            lines.push((&line[at..], None));
            continue;
        }
        lines.push((line, under.map(|level| (level, *line)).or(title)));
    }
    let captions = match all.len() == lines.len() {
        true => captions::captions(&all),
        false => vec![],
    };
    for caption in &captions {
        // The picture belongs to what stands below its name.
        lines[caption.picture..=caption.at].rotate_right(1);
        lines[caption.picture].1 = Some((OTHER, caption.name));
    }
    if captions.is_empty() && lines.iter().filter(|(_, title)| title.is_some()).count() < 2 {
        with_other_titles(&mut lines, &all);
    }
    // One heading above all others is the name of the note. It says nothing about a part.
    let levels = || lines.iter().filter_map(|(_, t)| t.map(|(level, _)| level));
    let top = levels().min().unwrap_or(0);
    let named = levels().filter(|l| *l == top).count() == 1;

    let mut out = vec![Section {
        name: String::new(),
        is_title: false,
        marked: false,
        text: String::new(),
    }];
    let mut above: Vec<(usize, String)> = vec![];
    for (line, title) in lines {
        let Some((level, words)) = title else {
            let section = out.last_mut().expect("there is always one");
            section.text += line;
            continue;
        };
        // "pH" is a name too.
        // "Q: What is an acid?" is a question without its "Q".
        let bare = words.trim_start_matches(['#', ' ']);
        let words = super::answered::question(bare).unwrap_or(words);
        let own = match heading(words) {
            name if name.is_empty() => cut(words.trim()),
            name => name,
        };
        above.retain(|(l, _)| *l < level);
        let name = match above.last() {
            Some((l, parent)) if !(named && *l == top) && !parent.is_empty() => {
                format!("{parent}: {own}")
            }
            _ => own.clone(),
        };
        above.push((level, own));
        out.push(Section {
            name,
            is_title: named && level == top,
            marked: is_flagged_in(words, false),
            text: String::new(),
        });
    }
    if is_report && report::is_head(&out[0].text) {
        out[0].text.clear();
    }
    out
}

/// Without headings, people write the names of parts in bold or in capitals, on lines of their own.
fn with_other_titles<'a>(
    lines: &mut [(&'a str, Option<(usize, &'a str)>)],
    all: &[(&'a str, bool)],
) {
    if all.len() != lines.len() {
        return;
    }
    let cases = cases::names(all);
    if !cases.is_empty() {
        for (at, name) in cases {
            lines[at].1 = Some((OTHER, name));
        }
        return;
    }
    for title in [in_bold, in_capitals] {
        let found = |at: usize| -> Option<&'a str> {
            let above = at.checked_sub(1).map_or("", |at| all[at].0);
            let is_first = above.trim().is_empty() || lines[at - 1].1.is_some();
            // There has to be a text below it: "THE END" has none.
            let has_text = all.get(at + 1).is_some_and(|l| title(l.0).is_none());
            let is_free = !all[at].1 && lines[at].1.is_none() && is_first && has_text;
            title(lines[at].0).filter(|_| is_free)
        };
        let names: Vec<(usize, &str)> = (0..lines.len())
            .filter_map(|at| Some((at, found(at)?)))
            .collect();
        if names.len() >= 2 {
            for (at, name) in names {
                lines[at].1 = Some((OTHER, name));
            }
            return;
        }
    }
    for (at, deep, name) in unmarked::titles(all) {
        // The one heading of the note stays above them.
        if lines[at].1.is_none() {
            lines[at].1 = Some((OTHER + deep, name));
        }
    }
}

/// "**Mitosis**" and "**Mitosis:**"
fn in_bold(line: &str) -> Option<&str> {
    let line = line.trim_end().trim_end_matches(':');
    let mark = ["**", "__"].into_iter().find(|m| line.starts_with(m))?;
    let name = line.strip_prefix(mark)?.strip_suffix(mark)?;
    let name = name.trim().trim_end_matches(':');
    (!name.contains(mark) && is_name(name)).then_some(name)
}

/// "PHOTOSYNTHESIS" and "KREBS CYCLE (2):"
fn in_capitals(line: &str) -> Option<&str> {
    let name = line.trim_end().trim_end_matches(':');
    let is_other = name.starts_with(|c: char| c.is_whitespace() || "|>-*+#=$`\\[<".contains(c));
    let has_small = name.contains(char::is_lowercase) || name.contains(['=', '|', '→']);
    let large = name.chars().filter(|c| c.is_uppercase()).count();
    (!is_other && !has_small && large >= 3 && is_name(name)).then_some(name)
}

fn is_name(name: &str) -> bool {
    name.chars().count() <= LONGEST_NAME && name.contains(char::is_alphabetic)
}

/// How high a heading is that has a line of "===" or "---" below it instead of "#" in front.
fn underlined(above: &str, line: &str, below: &str) -> Option<usize> {
    let words = line.trim();
    let below = below.trim();
    // The last line of a text, a point in a list or a row of a table is no heading.
    let is_other = words.starts_with(['#', '>', '|', '-', '*', '+', '=', '`', '~'])
        || line.starts_with("    ")
        || line.starts_with('\t');
    if words.is_empty() || is_other || !above.trim().is_empty() || below.len() < 2 {
        return None;
    }
    let only = |mark: char| below.chars().all(|c| c == mark);
    only('=').then_some(1).or_else(|| only('-').then_some(2))
}

/// Every line, and whether it's in a block of code, where "# " starts a comment.
pub fn marked_up(text: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut fence: Option<&str> = None;
    text.split_inclusive('\n').map(move |line| {
        let start = line.trim_start();
        // "```x = 1```" on one line is code inside a text, and no block starts there.
        let mark = ["```", "~~~"].into_iter().find(|f| {
            let after = start.strip_prefix(f).map(|a| a.trim_start_matches('`'));
            after.is_some_and(|a| *f == "~~~" || fence.is_some() || !a.contains('`'))
        });
        match (fence, mark) {
            (None, Some(_)) => fence = mark,
            (Some(open), Some(m)) if open == m => {
                fence = None;
                return (line, true);
            }
            _ => {}
        }
        (line, fence.is_some())
    })
}

/// "## Mitosis" is a heading of level 2, "#biology" is a tag.
fn title(line: &str) -> Option<(usize, &str)> {
    let line = of_point(line);
    let words = line.trim_start_matches('#');
    let level = line.len() - words.len();
    ((1..=6).contains(&level) && words.starts_with([' ', '\t']) && !words.trim().is_empty())
        .then_some((level, words))
}

/// In Logseq everything is a point of a list, its headings too: "- ## Mitosis".
pub fn of_point(line: &str) -> &str {
    let words = line.trim_start().strip_prefix("- ");
    words.filter(|w| w.starts_with('#')).unwrap_or(line)
}

/// A long text in pieces, cut between paragraphs where it can be.
fn pieces(text: &str) -> Vec<String> {
    if text.chars().count() <= LONG {
        return vec![tidy(text)];
    }
    let mut out = vec![String::new()];
    let mut size = 0;
    for (line, code) in marked_up(text) {
        let blank = line.trim().is_empty();
        // Not in a table, or between a point and what belongs to it.
        let whole = !line.starts_with([' ', '\t', '|']);
        if !code && (size >= PIECE && blank || size >= PIECE * 3 / 2 && whole) {
            out.push(String::new());
            size = 0;
        }
        size += line.chars().count();
        *out.last_mut().expect("there is always one") += line;
    }
    // A few lines at the end stay with what comes before them.
    if size < PIECE / 4
        && out.len() > 1
        && let Some(rest) = out.pop()
        && let Some(last) = out.last_mut()
    {
        *last += &rest;
    }
    out.iter().map(|p| tidy(p)).collect()
}

/// Without empty lines around it. The first line keeps the space it starts with.
fn tidy(text: &str) -> String {
    let start = text
        .split_inclusive('\n')
        .take_while(|l| l.trim().is_empty())
        .map(str::len)
        .sum();
    let text = &text[start..];
    // The points below another one stood further to the right.
    if text.starts_with([' ', '\t']) && written::point(text).is_some() {
        return written::tidy(&text.split_inclusive('\n').collect::<Vec<_>>());
    }
    // "**Elasticity**" with ": how much demand changes" below it
    let text = text.strip_prefix(": ").unwrap_or(text);
    text.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(note: &str) -> Vec<Part> {
        super::parts(note, None)
    }

    fn names(note: &str) -> Vec<String> {
        parts(note).into_iter().map(|p| p.name).collect()
    }

    #[test]
    fn the_headings_of_logseq_are_points() {
        let note = "- # Mitosis\n\t- Makes two cells\n\t- Keeps the number\n- # Meiosis\n\t- Makes four cells\n";
        let found = parts(note);
        let found: Vec<(&str, &str)> = found.iter().map(|p| (&*p.name, &*p.text)).collect();
        let wanted = [
            ("Mitosis", "- Makes two cells\n- Keeps the number"),
            ("Meiosis", "Makes four cells"),
        ];
        assert_eq!(found, wanted);
    }

    #[test]
    fn a_note_has_the_parts_its_headings_say() {
        let note = "---\ntags: [bio]\n---\n# Cells\nThe smallest thing that lives, says the book.\n\
                    ## Krebs cycle\n### Steps\n1. Citrate forms from acetyl-CoA\n### Yield ??\n2 ATP\n\
                    ## Code\n```\n# not a heading\nprint(cells)\n```\n#biology is a tag\n## Later\n";
        let found = parts(note);
        let names: Vec<_> = found.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Cells",
                "Krebs cycle: Steps",
                "Krebs cycle: Yield ??",
                "Code"
            ]
        );
        assert_eq!(found[1].text, "1. Citrate forms from acetyl-CoA");
        assert!(found[3].text.contains("# not a heading") && found[3].text.contains("#biology"));
        let marked: Vec<_> = found.iter().map(|p| p.marked).collect();
        assert_eq!(marked, [false, false, true, false]);
    }

    #[test]
    fn code_on_one_line_does_not_hide_the_headings_below() {
        let note = "# Loops\n```for i in 1..3 {}``` runs it twice\n# Lists\n```\n# a comment\n```\n\
                    push adds one\n# Maps\nkeys and values";
        assert_eq!(names(note), ["Loops", "Lists", "Maps"]);
    }

    #[test]
    fn a_line_below_the_words_makes_a_heading() {
        let note = "Eigenvalues\n===========\n\nDefinition\n----------\nA scalar with Av = λv\n\n\
                    Example\n---\nThe matrix has 2 and 3\n";
        let found = parts(note);
        assert_eq!(names(note), ["Definition", "Example"]);
        assert_eq!(found[0].text, "A scalar with Av = λv");
        // These lines are between two texts, or belong to a table, a list or code.
        for text in [
            "The first text\ngoes on here\n---\nand a second text begins",
            "- one point in a list\n---\n- another point in a list",
            "Term | Meaning\n--- | ---\nATP | the energy of a cell",
            "```\n\nTitle\n-----\nthe rest of it\n\nOther\n-----\nmore\n```",
            "Before the line\n\n---\n\nafter the line",
        ] {
            assert!(parts(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn names_in_bold_or_capitals_are_headings_too() {
        for note in [
            "# Cells\n\n**Mitosis**\nmakes two cells\n\n**Meiosis:**\n\nmakes four of them",
            "Bio notes\n\nMITOSIS\nmakes two cells\n\nMEIOSIS:\nmakes four of them",
            "MITOSIS\nmakes two **cells**\n\nMEIOSIS\nmakes four of them",
        ] {
            let found = parts(note);
            let both: Vec<_> = found
                .iter()
                .map(|p| (p.name.to_lowercase(), p.text.replace("**", "")))
                .collect();
            let wanted = [
                ("mitosis", "makes two cells"),
                ("meiosis", "makes four of them"),
            ];
            assert_eq!(both, wanted.map(|(a, b)| (a.into(), b.into())), "{note}");
        }
        // With headings, what is in bold is a part of the text.
        let note = "# Cells\n**Mitosis**\nmakes two cells\n\n**Meiosis**\nmakes four\n# Plants\nthey have walls";
        assert_eq!(names(note), ["Cells", "Plants"]);
        for text in [
            "**One in bold**\nand the text that belongs to it",
            "Some text\n**in bold**\nand more of it\n**again**\nand more",
            "é\n\nDNA\n\nÉ",
            "```\nSELECT\na, b\n\nFROM\nthe_table\n```",
            "X = 3Y\nis a line\n\nY = 4Z\nis another line of it",
        ] {
            assert!(parts(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn an_outline_is_asked_point_by_point() {
        let found = parts(
            "- Causes\n\t- Bank failures\n\t\t- in 1930\n\t- Tariffs\n- New Deal\n\t- Social Security\n",
        );
        let found: Vec<_> = found.iter().map(|p| (&*p.name, &*p.text)).collect();
        let causes = "- Bank failures\n\t- in 1930\n- Tariffs";
        assert_eq!(found, [("Causes", causes), ("New Deal", "Social Security")]);
    }

    #[test]
    fn the_colon_of_a_definition_stays_out() {
        let found =
            parts("**Supply**\n: what is for sale\n\n**Demand**\n: what people want to buy\n");
        let found: Vec<_> = found.iter().map(|p| (&*p.name, &*p.text)).collect();
        let wanted = [
            ("Supply", "what is for sale"),
            ("Demand", "what people want to buy"),
        ];
        assert_eq!(found, wanted);
    }

    #[test]
    fn a_short_note_stays_whole() {
        assert!(parts("# Osmosis\nWater moves to where there is more salt").is_empty());
        assert!(parts("Only a few lines\n\nwithout any headings").is_empty());
        assert!(parts("").is_empty());
    }

    #[test]
    fn long_text_is_cut_between_paragraphs() {
        let about = |what: &str| format!("{what} is first.\n{}\n\n", "More words. ".repeat(60));
        let kinds = ["Alpha", "Beta", "Gamma", "Delta"].map(about).concat();
        assert_eq!(names(&kinds), ["Alpha is first.", "Gamma is first."]);
        let under = format!("# Decay\n## Kinds\n{kinds}## Uses\nCarbon dating, smoke detectors");
        assert_eq!(names(&under), ["Kinds", "Kinds: Gamma is first.", "Uses"]);
        // Nothing is lost.
        let all: String = parts(&kinds).iter().map(|p| p.text.as_str()).collect();
        let count = |t: &str| t.split_whitespace().count();
        assert!(count(&all) + 1 >= count(&kinds));
        // One line of any length can't be cut.
        assert!(parts(&"word ".repeat(2_000)).is_empty());
    }

    #[test]
    fn a_mark_in_the_properties_is_about_every_part() {
        let note =
            "---\nstatus: \"#review\"\n---\n# pH\nthe first part of it\n# C4\nthe second part";
        assert!(parts(note).iter().all(|p| p.marked) && parts(note).len() == 2);
    }

    #[test]
    fn theorems_and_definitions_are_parts() {
        let note = "# Analysis\n\nAbout sequences.\n\n**Theorem 2.1 (Bolzano).** It converges.\n\n\
            *Proof.* Halve it.\n\n**Lemma 2.2.** It is bounded.\n\n\
            **Definition 2.3.** A sequence is *Cauchy* if it gets close.\n";
        let found = parts(note);
        let found: Vec<(&str, &str)> = found.iter().map(|p| (&*p.name, &*p.text)).collect();
        let proof = "It converges.\n\n*Proof.* Halve it.\n\n**Lemma 2.2.** It is bounded.";
        let wanted = [
            ("Analysis", "About sequences."),
            ("Theorem 2.1 (Bolzano)", proof),
            ("Cauchy", "A sequence is *Cauchy* if it gets close."),
        ];
        assert_eq!(found, wanted);
        // One alone can be a paragraph like any other.
        assert!(
            parts("# Analysis\n\n**Theorem (Bolzano).** It converges to one point.\n").is_empty()
        );
    }

    #[test]
    fn a_lab_report_is_asked_label_by_label() {
        let note = "# Lab 3: Titration\n\n**Aim:** find how strong an acid is.\n\n**Method:**\n1. Rinse it.\n\n\
            **Results:** 24.3 mL were needed.\n\n## Sources of error\nThe end is hard to see.\n";
        let found = parts(note);
        let found: Vec<(&str, &str)> = found.iter().map(|p| (&*p.name, &*p.text)).collect();
        let wanted = [
            ("Aim", "find how strong an acid is."),
            ("Method", "1. Rinse it."),
            ("Results", "24.3 mL were needed."),
            ("Sources of error", "The end is hard to see."),
        ];
        assert_eq!(found, wanted);
        // Who wrote it and when is nothing to remember.
        let note = "Lab 4: Osmosis\nName: Anna Smith\nDate: 3 March\n\nAim: see it happen.\n\
            Procedure: weigh it twice.\nResults: it fell by 8%.\n";
        assert_eq!(names(note), ["Aim", "Procedure", "Results"]);
    }
}
