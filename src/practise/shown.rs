//! A typed note the way it reads in the app it was written in, as HTML for eru's window: formulas,
//! tables, lists and bold words. Only what is made here gets into the page. HTML, links and
//! pictures in a note never do.

mod chemistry;
mod commands;
mod printed;

use std::ops::Range;
use std::sync::LazyLock;

use math_core::{LatexToMathML, MathCoreConfig, MathDisplay};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd, TextMergeWithOffset};

use super::apps::without_app_marks;
use super::{parts::marked_up, tag, without_id};
use crate::typed::{bracketed, without_properties};

/// Nobody writes a longer formula.
const LONGEST_FORMULA: usize = 4_000;

/// A note, or a part of one.
pub fn note(text: &str) -> String {
    let text = without_app_marks(without_properties(text));
    let text = readable(&with_dollars(&text));
    let mut out = String::with_capacity(text.len() * 2);
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
        | Options::ENABLE_WIKILINKS;
    let events = TextMergeWithOffset::new(Parser::new_ext(&text, options).into_offset_iter());
    // How many pictures around this. Their name isn't what the student wrote.
    let mut pictures = 0;
    let (mut code, mut head, mut quote, mut point) = (false, false, false, false);
    for (event, at) in events {
        if pictures > 0 && !matches!(event, Event::Start(Tag::Image { .. }) | Event::End(_)) {
            continue;
        }
        let first = std::mem::take(&mut quote);
        let starts_point = std::mem::take(&mut point);
        match event {
            Event::Start(Tag::Image { .. }) => pictures += 1,
            Event::End(TagEnd::Image) => pictures -= 1,
            Event::Start(Tag::CodeBlock(kind)) => {
                // Four spaces are how people line things up, not code.
                code = matches!(kind, CodeBlockKind::Fenced(_));
                out += if code { "<pre>" } else { "<p class=\"asis\">" };
            }
            Event::End(TagEnd::CodeBlock) => {
                out += if code { "</pre>" } else { "</p>" };
                code = false;
            }
            Event::Start(Tag::TableHead) => {
                head = true;
                out += "<tr>";
            }
            Event::End(TagEnd::TableHead) => {
                head = false;
                out += "</tr>";
            }
            Event::Start(Tag::List(Some(from))) => {
                out += &format!("<ol dir=\"auto\" start=\"{from}\">")
            }
            // "[[2,0],[0,3]]" is a matrix, and no note has a name like that.
            Event::Start(Tag::Link { dest_url, .. }) if is_matrix(&dest_url) => out += "[[",
            Event::End(TagEnd::Link) if text[..at.end].ends_with("]]") => {
                let inside = text[at.clone()].trim_matches(['[', ']']);
                out += if is_matrix(inside) { "]]" } else { "" };
            }
            Event::Start(tag) => {
                quote = matches!(tag, Tag::BlockQuote(_)) || first && matches!(tag, Tag::Paragraph);
                point = matches!(tag, Tag::Item) || starts_point && matches!(tag, Tag::Paragraph);
                if let Some(name) = element(&tag.to_end(), head) {
                    // A list in Arabic has its numbers on the right.
                    let side = ["ul", "table", "blockquote"].contains(&name);
                    out += &format!("<{name}{}>", if side { " dir=\"auto\"" } else { "" });
                }
            }
            Event::End(tag) => {
                if let Some(name) = element(&tag, head) {
                    out += &format!("</{name}>");
                }
            }
            Event::Text(words) if code => out += &escape(&words),
            // A task that was cancelled in Obsidian.
            Event::Text(words) if starts_point && words.starts_with("[-] ") => {
                out += &format!("☒ {}", styled(&words["[-] ".len()..]));
            }
            Event::Text(words) => out += &styled(if first { after_kind(&words) } else { &words }),
            Event::Code(words) => out += &format!("<code>{}</code>", escape(&words)),
            Event::InlineMath(_) | Event::DisplayMath(_) => {
                let block = matches!(event, Event::DisplayMath(_));
                // "$5-$10" are two prices.
                let price = !block && text[at.end..].starts_with(|c: char| c.is_ascii_digit());
                let whole = &text[at];
                let latex = whole.trim_matches('$');
                match formula(latex, block).filter(|_| !price) {
                    Some(math) => out += &math,
                    None => out += &escape(whole),
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => out += &without_tags(&html),
            Event::SoftBreak | Event::HardBreak => out += "<br>",
            Event::Rule => out += "<hr>",
            Event::TaskListMarker(done) => out += if done { "☑ " } else { "☐ " },
            Event::FootnoteReference(name) => out += &escape(&name),
        }
    }
    out
}

/// The text of a slide or a Word document. A line below a list there is a paragraph of its own. In
/// Markdown it would go on in the last point.
pub fn office(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut in_list = false;
    for line in text.split_inclusive('\n') {
        let listed = is_listed(line);
        if in_list && !listed && !line.trim().is_empty() {
            out.push('\n');
        }
        in_list = listed;
        out += line;
    }
    note(&lowered(&out, false))
}

/// The text of a typed page of a PDF.
pub fn printed(text: &str) -> String {
    note(&printed::as_markdown(text))
}

/// "- ATP", "2. ATP", "b) ATP" or "iv. ATP", the way `office.rs` writes a point of a list.
fn is_listed(line: &str) -> bool {
    let line = line.trim_start();
    let Some((sign, _)) = line.split_once(' ') else {
        return false;
    };
    let number = sign.strip_suffix(['.', ')']);
    sign == "-" || number.is_some_and(|n| n.len() <= 4 && n.chars().all(char::is_alphanumeric))
}

/// One line, such as a question or a heading. All of it is in bold already, so "**Why** did it start?"
/// loses its stars.
pub fn line(text: &str) -> String {
    let text = without_stars(text.trim());
    if text.contains(['$', '\\']) {
        return words_and_formulas(&text);
    }
    let mut out = String::new();
    let mut rest = &*text;
    while let Some((before, from)) = rest.split_once('`')
        && let Some((code, after)) = from.split_once('`')
        && !code.trim().is_empty()
    {
        out += &words_and_formulas(before);
        out += &format!("<code>{}</code>", escape(code));
        rest = after;
    }
    out + &words_and_formulas(rest)
}

/// "2 ** 3" and "a**b" keep theirs: bold begins at the start of a word.
fn without_stars(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, from)) = rest.split_once("**") {
        let inside = from.split_once("**").filter(|(inside, after)| {
            !inside.is_empty()
                && inside.trim() == *inside
                && !before.ends_with(char::is_alphanumeric)
                && !after.starts_with(char::is_alphanumeric)
                // In code they are a power.
                && before.matches('`').count().is_multiple_of(2)
        });
        out += before;
        match inside {
            Some((inside, after)) => {
                out += inside;
                rest = after;
            }
            None => {
                out += "**";
                rest = from;
            }
        }
    }
    out + rest
}

fn words_and_formulas(text: &str) -> String {
    // A heading that is a formula has lost its "$".
    if !text.contains('$')
        && text.contains('\\')
        && let Some(math) = formula(text, false)
    {
        return math;
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some((place, math)) = next_formula(rest) {
        out += &styled(&rest[..place.start]);
        out += &math;
        rest = &rest[place.end..];
    }
    out + &styled(rest)
}

/// The same for a line of a PDF, where every small letter was printed as such.
pub fn printed_line(text: &str) -> String {
    lowered(&line(text), true).replace("\\_", "_")
}

/// The files with text that was laid out for paper or a screen.
#[derive(Clone, Copy, PartialEq)]
pub enum Printed {
    Pdf,
    Office,
}

/// The formulas in an excerpt from search, as they stand there and drawn. What was found stands
/// between two stars, also in the middle of a formula.
pub fn formulas(text: &str) -> Vec<(&str, String)> {
    let mut out = vec![];
    let mut rest = text;
    while let Some((place, math)) = next_formula(rest) {
        out.push((&rest[place.clone()], math));
        rest = &rest[place.end..];
    }
    out
}

/// The same for a page of which the file is known: only notes have LaTeX in them.
pub fn formulas_from(text: &str, printed: Option<Printed>) -> Vec<(&str, String)> {
    match printed {
        Some(from) => printed::formulas(text, from == Printed::Pdf),
        None => formulas(text),
    }
}

/// The first formula that can be drawn, and where it is.
fn next_formula(text: &str) -> Option<(Range<usize>, String)> {
    let mut at = 0;
    let mut bracketed = std::iter::from_fn(|| {
        let found = bracketed(&text[at..])?;
        let place = at + found.place.start..at + found.place.end;
        at = place.end;
        Some((place, formula(&found.latex.replace("**", ""), false)))
    });
    let bracketed = bracketed.find_map(|(place, math)| Some((place, math?)));
    let found = [bracketed, between_dollars(text)];
    found.into_iter().flatten().min_by_key(|f| f.0.start)
}

fn between_dollars(text: &str) -> Option<(Range<usize>, String)> {
    let mut from = 0;
    while let Some(at) = text[from..].find('$') {
        let start = from + at;
        let mark = if text[start..].starts_with("$$") {
            "$$"
        } else {
            "$"
        };
        from = start + mark.len();
        let Some(length) = text[from..].find(mark) else {
            continue;
        };
        let (latex, end) = (&text[from..from + length], from + length + mark.len());
        let spaced = latex.starts_with(' ') || latex.ends_with(' ');
        let price = text[end..].starts_with(|c: char| c.is_ascii_digit());
        if (mark == "$$" || !(spaced || price))
            && let Some(math) = formula(&latex.replace("**", ""), false)
        {
            return Some((start..end, math));
        }
    }
    None
}

/// The formulas in `\(…\)` and `\[…\]` between dollar signs, which Markdown knows.
fn with_dollars(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut words = String::new();
    let add = |words: &mut String, out: &mut String| {
        let mut rest = words.as_str();
        while let Some(found) = bracketed(rest) {
            let before = &rest[..found.place.start];
            let mark = if found.block { "$$" } else { "$" };
            *out += before;
            // Between two ` it is code.
            let line = before.rsplit('\n').next().unwrap_or_default();
            if line.matches('`').count() % 2 == 1 {
                *out += &rest[found.place.clone()];
            } else {
                *out += &[mark, found.latex.trim(), mark].concat();
            }
            rest = &rest[found.place.end..];
        }
        *out += rest;
        words.clear();
    };
    for (line, code) in marked_up(text) {
        if code {
            add(&mut words, &mut out);
            out += line;
        } else {
            words += line;
        }
    }
    add(&mut words, &mut out);
    out
}

/// Markdown that would hide words people wrote: "[ATP]: energy" is a link to nowhere. A table right
/// below other words would be read as more of them, so it gets an empty line above it.
fn readable(text: &str) -> String {
    let lines: Vec<(&str, bool)> = marked_up(text).collect();
    let mut in_table = false;
    let mut out = String::with_capacity(text.len() + 16);
    for (i, (line, code)) in lines.iter().enumerate() {
        let start = line.trim_start();
        let space = &line[..line.len() - start.len()];
        let above = i.checked_sub(1).map_or("", |i| lines[i].0.trim());
        let rule_above = i.checked_sub(1).is_some_and(|i| is_rule(lines[i].0));
        in_table = start.starts_with('|') && !code && (in_table || rule_above);
        let is_table = start.starts_with('|') && lines.get(i + 1).is_some_and(|l| is_rule(l.0));
        if !code && is_table && !above.is_empty() && !above.starts_with(['|', '>']) {
            out.push('\n');
        }
        if !code && start.starts_with('[') && start.contains("]:") && !is_address(start, text) {
            out += &format!("{space}\\{start}");
        } else if in_table && !code {
            out += &one_cell_each(line);
        } else if !code {
            // The end of the line is how Markdown knows where one stops.
            let words = without_id(line);
            out += words;
            out += if words.len() < line.len() && line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
        } else {
            out += line;
        }
    }
    out
}

/// A row of a table in which "|" inside a formula doesn't start a new cell: P(A|B) and |x|. The last
/// cells would be lost.
fn one_cell_each(row: &str) -> String {
    let mut out = String::with_capacity(row.len() + 8);
    let mut rest = row;
    while let Some((before, from)) = rest.find('$').map(|at| rest.split_at(at)) {
        out += before;
        let mark = if from.starts_with("$$") { "$$" } else { "$" };
        let inside = &from[mark.len()..];
        let formula = inside.find(mark).map(|end| inside.split_at(end));
        // The two "$" of "| $5 | $10 |" are prices.
        let formula = formula.filter(|(f, after)| {
            let price = after[mark.len()..].starts_with(|c: char| c.is_ascii_digit());
            !f.is_empty() && f.trim() == *f && !price
        });
        let Some((formula, after)) = formula else {
            out += mark;
            rest = inside;
            continue;
        };
        let formula = formula.replace("\\|", "|").replace('|', "\\|");
        out += &[mark, &formula, mark].concat();
        rest = &after[mark.len()..];
    }
    out + rest
}

/// "[1]: https://…", where the address of a "[link][1]" in the text stands.
fn is_address(line: &str, text: &str) -> bool {
    line.split_once("]:").is_some_and(|(name, address)| {
        address.trim_start().starts_with("http") && text.contains(&format!("]{name}]"))
    })
}

/// "|---|:-:|", the line below the first row of a table.
fn is_rule(line: &str) -> bool {
    let line = line.trim();
    line.starts_with('|') && line.contains('-') && line.chars().all(|c| "|-: ".contains(c))
}

fn is_matrix(link: &str) -> bool {
    link.contains("],")
}

fn element(tag: &TagEnd, head: bool) -> Option<&'static str> {
    Some(match tag {
        TagEnd::Paragraph => "p",
        TagEnd::Heading(_) => "h4",
        TagEnd::BlockQuote(_) => "blockquote",
        TagEnd::List(true) => "ol",
        TagEnd::List(false) => "ul",
        TagEnd::Item => "li",
        TagEnd::Table => "table",
        TagEnd::TableRow => "tr",
        TagEnd::TableCell if head => "th",
        TagEnd::TableCell => "td",
        TagEnd::Emphasis => "em",
        TagEnd::Strong => "strong",
        TagEnd::Strikethrough => "s",
        _ => return None,
    })
}

/// "[!note] Exam", the first line of a box in Obsidian, is "Exam".
fn after_kind(words: &str) -> &str {
    let inside = words.strip_prefix("[!").and_then(|w| w.split_once(']'));
    match inside {
        Some((kind, after)) if kind.chars().all(|c| c.is_alphanumeric() || c == '-') => {
            after.trim_start_matches(['+', '-']).trim_start()
        }
        _ => words,
    }
}

fn formula(latex: &str, block: bool) -> Option<String> {
    static MATHS: LazyLock<Option<LatexToMathML>> =
        LazyLock::new(|| LatexToMathML::new(MathCoreConfig::default(), commands::all()).ok());
    // eru's window opens no links from notes.
    if latex.len() > LONGEST_FORMULA || latex.contains("\\href") || latex.contains("\\url") {
        return None;
    }
    if !commands::is_clear(latex) {
        return None;
    }
    let latex = commands::lined_up(chemistry::written_out(latex.trim())?);
    let made = |display| {
        let made = MATHS.as_ref()?.convert_with_local_state(&latex, display);
        made.ok().map(|m| m.mathml)
    };
    if block {
        return made(MathDisplay::Block);
    }
    // Several lines below each other only fit on their own, whatever the student typed.
    let lines = || {
        latex
            .starts_with("\\begin{")
            .then(|| made(MathDisplay::Block))
    };
    made(MathDisplay::Inline).or_else(|| lines()?)
}

/// Words with their ==highlights==, and what stands above or below the line: 10^23, Ca^2+, H~2~O.
fn styled(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    let mut rest = words;
    while let Some(at) = rest.find(['^', '=', '~']) {
        let (before, from) = rest.split_at(at);
        out += &escape(before);
        let bright = from.strip_prefix("==").and_then(|f| f.split_once("=="));
        if let Some((inside, after)) =
            bright.filter(|(i, _)| !i.is_empty() && i.trim() == *i && !i.contains('='))
        {
            out += &format!("<mark>{}</mark>", escape(inside));
            rest = after;
            continue;
        }
        // "[^1]" is the number of a footnote.
        let number = from.strip_prefix('^').and_then(|f| f.split_once(']'));
        let number = number.filter(|(n, _)| {
            before.ends_with('[')
                && !n.is_empty()
                && n.chars().all(|c| c.is_alphanumeric() || c == '-')
        });
        if let Some((number, after)) = number {
            out.pop();
            out += &format!("<sup>{number}</sup>");
            rest = after;
            continue;
        }
        let low = from.strip_prefix('~').and_then(|f| f.split_once('~'));
        let is_low = |low: &str| low.len() <= 4 && low.bytes().all(|b| b.is_ascii_alphanumeric());
        if let Some((low, after)) = low.filter(|(low, _)| !low.is_empty() && is_low(low))
            && before.ends_with(char::is_alphanumeric)
        {
            out += &format!("<sub>{low}</sub>");
            rest = after;
            continue;
        }
        let stands_on = before.ends_with(|c: char| c.is_alphanumeric() || ")]".contains(c));
        // The number of a source stands behind the end of a sentence.
        let digits = from[1..].bytes().take_while(u8::is_ascii_digit).count();
        let is_source =
            before.ends_with(['.', ',', ';', '"', '”', '’']) && (1..=3).contains(&digits);
        let long = power(&from[1..]).filter(|_| stands_on && from.starts_with('^'));
        let long = long.or((is_source && from.starts_with('^')).then_some(digits));
        if let Some(long) = long {
            out += &format!("<sup>{}</sup>", escape(&from[1..=long]));
            rest = &from[1 + long..];
            // Pandoc has a second one behind it: "x^2^".
            rest = rest.strip_prefix('^').unwrap_or(rest);
        } else {
            out += &from[..1];
            rest = &from[1..];
        }
    }
    out + &escape(rest)
}

/// Formulas of Word and PowerPoint have small letters below and above the line, which `office.rs`
/// writes as "E_d" and "e^(-x)". In a note someone typed, "x_1" stays the way they typed it. In a
/// PDF the power can come first ("x^2_i"), and every one of them was printed as such.
fn lowered(text: &str, in_pdf: bool) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(at) = rest.find(['_', '^']) {
        let (before, from) = rest.split_at(at);
        out += before;
        let small = if from.starts_with('_') {
            let below_power = in_pdf && out.ends_with("</sup>");
            let before = &text[..text.len() - from.len()];
            below(before, from, below_power).map(|(low, after)| ("sub", low, after))
        } else {
            let stands_on = |c: char| c.is_alphanumeric() || ")]|′".contains(c);
            let known = out.ends_with("</sub>") || in_pdf && out.ends_with(stands_on);
            let one = || power(&from[1..]).filter(|_| known);
            in_brackets(&from[1..])
                .or_else(|| Some(from[1..].split_at(one()?)))
                .or_else(|| one_letter(&from[1..]).filter(|_| known && in_pdf))
                .or_else(|| isotope(&out, &from[1..]))
                .or_else(|| with_greek(&from[1..]).filter(|_| known || out.ends_with(stands_on)))
                .map(|(high, after)| {
                    // The derivative "f^(n)" isn't the power "f^n".
                    let whole = &from[1..from.len() - after.len()];
                    let one = whole.starts_with('(') && high.chars().all(char::is_alphanumeric);
                    ("sup", if one { whole } else { high }, after)
                })
        };
        if let Some((tag, small, after)) = small {
            // Powers have powers too: "e^(−x^2)".
            let small = match small.contains('^') {
                true => lowered(small, true),
                false => small.to_string(),
            };
            out += &format!("<{tag}>{small}</{tag}>");
            rest = after;
        } else {
            // "_a_" would be slanted in Markdown.
            out += if in_pdf && from.starts_with('_') {
                "\\_"
            } else {
                &from[..1]
            };
            rest = &from[1..];
        }
    }
    out + rest
}

/// "14" of "^14C", and what is after it.
fn isotope<'a>(before: &str, text: &'a str) -> Option<(&'a str, &'a str)> {
    let element = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let (number, small) = (
        text.len() - element.len(),
        element.trim_start_matches(|c: char| c.is_ascii_uppercase()),
    );
    let one = element.len() - small.len() == 1;
    let end = small.trim_start_matches(|c: char| c.is_ascii_lowercase());
    let fits = one && small.len() - end.len() <= 1 && !end.starts_with(char::is_alphabetic);
    // "^238_92 U" has its protons too.
    let protons = element.strip_prefix('_');
    let fits = fits || protons.is_some_and(|p| p.starts_with(|c: char| c.is_ascii_digit()));
    let starts = !before.ends_with(|c: char| c.is_alphanumeric() || c == '>');
    ((1..=3).contains(&number) && fits && starts).then(|| text.split_at(number))
}

/// "iθ" of "iθ = 1", and what is after it.
fn with_greek(text: &str) -> Option<(&str, &str)> {
    let end = text.find(|c: char| !c.is_alphanumeric());
    let (high, after) = text.split_at(end.unwrap_or(text.len()));
    let greek = high.contains(|c| matches!(c, 'α'..='ω')) && high.chars().count() <= 6;
    greek.then_some((high, after))
}

/// "T" of "T a", and what is after it.
fn one_letter(text: &str) -> Option<(&str, &str)> {
    let mut signs = text.chars();
    let first = signs
        .next()
        .filter(|c| c.is_alphabetic() || "∞∗*′".contains(*c))?;
    let ends = !signs.next().is_some_and(char::is_alphanumeric);
    ends.then(|| text.split_at(first.len_utf8()))
}

/// "d" of "E_d", and what is after it. Longer words with "_" in them are names in a program.
fn below<'a>(before: &str, from: &'a str, stands_on: bool) -> Option<(&'a str, &'a str)> {
    let from = from.strip_prefix('_')?;
    let word_ends = |c: char| !c.is_alphanumeric() && c != '_';
    let word = before.rsplit(word_ends).next()?;
    let one = word.chars().count() == 1 && word.chars().all(char::is_alphabetic);
    let number = !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit());
    let names = ["lim", "log", "max", "min", "sup", "inf", "argmin", "argmax"];
    let stands_on = stands_on
        || before.ends_with(['∫', '∑', '∏', '∮'])
        || one
        || number
        // "CnH_(2n+2)"
        || from.starts_with('(') && word.ends_with(char::is_alphabetic)
        || names.contains(&word);
    let (low, after) = in_brackets(from).unwrap_or_else(|| {
        // "−1" of "k_−1".
        let number = from.trim_start_matches(['−', '-']);
        let end = number.find(word_ends).unwrap_or(number.len());
        from.split_at(from.len() - number.len() + end)
    });
    let short = !low.is_empty() && low.chars().count() <= 12 && !low.contains('_');
    (stands_on && short).then_some((low, after))
}

/// "i=1" of "(i=1)^9", and what is after it.
fn in_brackets(text: &str) -> Option<(&str, &str)> {
    let text = text.strip_prefix('(')?;
    let mut open = 1;
    let end = text.find(|c| {
        open += i32::from(c == '(') - i32::from(c == ')');
        open == 0
    })?;
    let (inside, after) = (&text[..end], &text[end + 1..]);
    let fits = |c: char| c.is_alphanumeric() || "()+-−–=,→∞/·×^| ".contains(c);
    let small = !inside.trim().is_empty() && inside.chars().count() <= 20;
    (small && inside.chars().all(fits)).then_some((inside, after))
}

/// How much of this stands above the line: "23" of "23 atoms", "2+" of "2+ ions", "2" of "2+x".
fn power(text: &str) -> Option<usize> {
    let sign = |t: &str| t.chars().next().filter(|c| "+-−–".contains(*c));
    let front = sign(text).map_or(0, char::len_utf8);
    let digits = text[front..].bytes().take_while(u8::is_ascii_digit).count();
    let long = front + digits;
    if digits == 0 {
        // "x^n", and the charge in "Na^+".
        let letter = text[front..]
            .chars()
            .next()
            .filter(char::is_ascii_lowercase);
        let long = front + letter.map_or(0, char::len_utf8);
        let ends = !text[long..].starts_with(char::is_alphanumeric);
        return (long > 0 && ends).then_some(long);
    }
    let charge = sign(&text[long..]).map_or(0, char::len_utf8);
    let next = text[long + charge..].trim_start();
    let more = text[long + charge..].starts_with(char::is_alphanumeric)
        || next.starts_with(|c: char| c.is_ascii_digit() || c == '(');
    Some(if front == 0 && charge > 0 && !more {
        long + charge
    } else {
        long
    })
}

/// What people write between HTML tags. What isn't a tag stays: "a <b and c> d".
fn without_tags(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out += &escape(&named_signs(&rest[..at]));
        rest = &rest[at..];
        if let Some(after) = tag(rest) {
            let whole = &rest[..rest.len() - after.len()];
            let kept = ["<sub>", "</sub>", "<sup>", "</sup>", "<mark>", "</mark>"];
            // Where a line ends, and a point of a list that has none of its own.
            let ends = [
                "</tr>", "</li>", "</h1>", "</h2>", "</h3>", "</h4>", "</h5>", "</h6>",
            ];
            if whole.starts_with("<br") || ends.contains(&whole) {
                out += "<br>";
            } else if whole.starts_with("<li") {
                out += "• ";
            } else if whole.starts_with("<mark ") {
                // Highlighters write the colour into it.
                out += "<mark>";
            } else if ["</td>", "</th>"].contains(&whole) {
                out.push(' ');
            } else if kept.contains(&whole) {
                out += whole;
            }
            rest = after;
        } else if let Some((_, after)) = rest.strip_prefix("<!--").and_then(|r| r.split_once("-->"))
        {
            rest = after;
        } else {
            out += "&lt;";
            rest = &rest[1..];
        }
    }
    out += &escape(&named_signs(rest));
    // A block of HTML comes line by line.
    match out.strip_suffix('\n') {
        Some("") => String::new(),
        Some(line) => format!("{line}<br>"),
        None => out,
    }
}

/// "&nbsp;" and the other names HTML has for signs. Next to a tag nothing else turns them back.
pub fn named_signs(text: &str) -> String {
    const NAMES: [(&str, &str); 12] = [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&apos;", "'"),
        ("&rarr;", "→"),
        ("&times;", "×"),
        ("&deg;", "°"),
        ("&ndash;", "–"),
        ("&mdash;", "—"),
        // The last one, so that "&amp;lt;" stays "&lt;".
        ("&amp;", "&"),
    ];
    let all = NAMES.iter().filter(|_| text.contains('&'));
    all.fold(text.to_string(), |t, (name, sign)| t.replace(name, sign))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_reads_like_in_the_app_it_is_from() {
        for (from, to) in [
            (
                "The **lipid** _bilayer_\nkeeps ions out",
                "<p>The <strong>lipid</strong> <em>bilayer</em><br>keeps ions out</p>",
            ),
            (
                "See [[Osmosis|osmosis]], [[ATP]] and [this](https://a.b).",
                "<p>See osmosis, ATP and this.</p>",
            ),
            ("![[pump.png]]\n![cell](cell.png)", "<p><br></p>"),
            (
                "> [!note]- Exam\n> Know it",
                "<blockquote dir=\"auto\"><p>Exam<br>Know it</p></blockquote>",
            ),
            (
                "- acids\n| Acid |\n|---|\n| Citric |\n",
                "<ul dir=\"auto\"><li>acids</li></ul><table dir=\"auto\"><tr><th>Acid</th></tr><tr><td>Citric</td></tr></table>",
            ),
            ("```\na\n| b |\n|---|\n```", "<pre>a\n| b |\n|---|\n</pre>"),
            (
                "- [x] read\n- [ ] write",
                "<ul dir=\"auto\"><li>☑ read</li><li>☐ write</li></ul>",
            ),
            (
                "- [-] read *it*\n- a [-] b\n\n[-] c",
                "<ul dir=\"auto\"><li>☒ read <em>it</em></li><li>a [-] b</li></ul><p>[-] c</p>",
            ),
            (
                "3. three",
                "<ol dir=\"auto\" start=\"3\"><li>three</li></ol>",
            ),
            (
                "|a|b|\n|-|-|\n|1|2|",
                "<table dir=\"auto\"><tr><th>a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table>",
            ),
            (
                "```rust\nlet a = b<c>;\n```",
                "<pre>let a = b&lt;c&gt;;\n</pre>",
            ),
            ("    lined up", "<p class=\"asis\">lined up</p>"),
            ("## Yield ??", "<h4>Yield ??</h4>"),
            (
                "==bright== and a == b == c",
                "<p><mark>bright</mark> and a == b == c</p>",
            ),
            (
                "H<sub>2</sub>O, x<sup class=\"a\">2",
                "<p>H<sub>2</sub>O, x2</p>",
            ),
            ("<details>\nmore\nwords\n</details>", "more<br>words<br>"),
            (
                "<table><tr><th>Acid</th><th>Where</th></tr><tr><td>Citric</td></tr></table>",
                "Acid Where <br>Citric <br>",
            ),
            (
                "a <mark style=\"background: #FFF3A3A6;\">pump</mark> and <kbd>Ctrl</kbd>",
                "<p>a <mark>pump</mark> and Ctrl</p>",
            ),
            (
                "<h2>Cells</h2>\n<ul><li>one</li><li>two</li></ul>",
                "Cells<br><br>• one<br>• two<br>",
            ),
            // Nothing that was written disappears.
            ("[ATP]: energy", "<p>[ATP]: energy</p>"),
            (
                "a < b, 2 * 3 * 4, x_1 and y_2",
                "<p>a &lt; b, 2 * 3 * 4, x_1 and y_2</p>",
            ),
            (
                "costs $5 and $10, or $5-$10",
                "<p>costs $5 and $10, or $5-$10</p>",
            ),
        ] {
            assert_eq!(note(from), to, "{from}");
        }
        assert_eq!(note("---\ntags: a\n---\nCells"), "<p>Cells</p>");
    }

    #[test]
    fn a_line_below_a_list_on_a_slide_stands_alone() {
        let slide = "Glucose\n  - splits\n  - twice\nThen pyruvate\n1. one\n2. two\nEnd";
        assert_eq!(
            office(slide),
            "<p>Glucose</p><ul dir=\"auto\"><li>splits</li><li>twice</li></ul><p>Then pyruvate</p>\
             <ol dir=\"auto\" start=\"1\"><li>one</li><li>two</li></ol><p>End</p>"
        );
        let table = "- one\n\n| a |\n| --- |\n| b |";
        assert_eq!(office(table), note(table));
    }

    #[test]
    fn a_formula_in_a_table_can_have_a_line_in_it() {
        let table = |row: &str| note(&format!("| Rule | Says |\n|---|---|\n{row}\n"));
        let drawn = table("| Bayes | $P(A|B)$ and $|x|$ | ");
        assert_eq!(drawn.matches("<td>").count(), 2, "{drawn}");
        assert_eq!(drawn.matches("<math").count(), 2, "{drawn}");
        // As the student may have written it for this reason.
        assert_eq!(
            table(r"| Bayes | $P(A\|B)$ |"),
            table("| Bayes | $P(A|B)$ |")
        );
        assert!(table("| $5 | $10 |").contains("<td>$5</td><td>$10</td>"));
    }

    #[test]
    fn the_number_of_a_source_stands_above_the_line() {
        assert_eq!(styled("So it is.^12 Then"), "So it is.<sup>12</sup> Then");
        assert_eq!(styled("a.^1234 b.^c"), "a.^1234 b.^c");
    }

    #[test]
    fn shows_what_word_has_below_a_letter() {
        for (typed, shown) in [
            ("K_m and V_max", "K<sub>m</sub> and V<sub>max</sub>"),
            ("|E_d|>1", "|E<sub>d</sub>|>1"),
            (
                "∫_0^1 x_1^2 dx",
                "∫<sub>0</sub><sup>1</sup> x<sub>1</sub><sup>2</sup> dx",
            ),
            ("∑_(i=1)^9 α", "∑<sub>i=1</sub><sup>9</sup> α"),
            ("e^(−x^2) = 1", "e<sup>−x<sup>2</sup></sup> = 1"),
            (
                "e^iθ = 1, f^(n)(x), R^(n×m)",
                "e<sup>iθ</sup> = 1, f<sup>(n)</sup>(x), R<sup>n×m</sup>",
            ),
            ("CnH_(2n+2)", "CnH<sub>2n+2</sub>"),
            (
                "^14C and ^235U, see ^1Abc",
                "<sup>14</sup>C and <sup>235</sup>U, see ^1Abc",
            ),
            ("^238_92 U", "<sup>238</sup><sub>92</sub> U"),
            ("k_−1, P_(A|B)", "k<sub>−1</sub>, P<sub>A|B</sub>"),
            ("lim_(x→0) e^(-x)", "lim<sub>x→0</sub> e<sup>-x</sup>"),
            ("log_2 8 and 10^23", "log<sub>2</sub> 8 and 10^23"),
            ("1010_2 is 10_10", "1010<sub>2</sub> is 10<sub>10</sub>"),
            (
                "snake_case, my_x, x_1_2, e^(f(x)), e^(f(x)",
                "snake_case, my_x, x_1_2, e<sup>f(x)</sup>, e^(f(x)",
            ),
            ("fill in ____ and _", "fill in ____ and _"),
        ] {
            assert_eq!(lowered(typed, false), shown);
        }
    }

    #[test]
    fn shows_the_formulas_of_a_pdf() {
        for (text, shown) in [
            (
                "∑_(t=1)^T β^(t−i)_2 · g^2_t = ∑_j y_j",
                "∑<sub>t=1</sub><sup>T</sup> β<sup>t−i</sup><sub>2</sub> · g<sup>2</sup><sub>t</sub> = ∑<sub>j</sub> y<sub>j</sub>",
            ),
            (
                "min_G max_D V, x^n",
                "min<sub>G</sub> max<sub>D</sub> V, x<sup>n</sup>",
            ),
            ("my_file_name.txt and a*b*c", "my_file_name.txt and a*b*c"),
        ] {
            assert_eq!(printed(text), format!("<p>{shown}</p>"));
        }
        assert_eq!(
            printed_line("Why ∑_(i=1)^n my_x < 3"),
            "Why ∑<sub>i=1</sub><sup>n</sup> my_x &lt; 3"
        );
        let program = "It sorts a list:\n\ndef f(items):\n    if a_b * c * d:\n        return 1\n\n    return 2\n\nDone_so_far";
        assert_eq!(
            printed(program),
            "<p>It sorts a list:</p><pre>def f(items):\n    if a_b * c * d:\n        return 1\n\n    return 2\n</pre><p>Done_so_far</p>"
        );
    }

    #[test]
    fn a_matrix_keeps_its_brackets() {
        for text in [
            "The matrix [[2,0],[0,3]] is diagonal",
            "The matrix [[2, 0], [0, 3]] is diagonal",
        ] {
            assert_eq!(note(text), format!("<p>{text}</p>"));
        }
        assert_eq!(note("[[A|the first]] and [[B]]"), "<p>the first and B</p>");
    }

    #[test]
    fn the_name_of_a_paragraph_is_not_shown() {
        assert_eq!(
            note("Cells divide ^a1b2c3\n\n- one ^def-1\n- two"),
            "<p>Cells divide</p><ul dir=\"auto\"><li>one</li><li>two</li></ul>"
        );
        assert_eq!(note("so 10 ^23 stays"), "<p>so 10 ^23 stays</p>");
    }

    #[test]
    fn the_numbers_of_footnotes_stand_above_the_line() {
        assert_eq!(
            note("Cells[^1] divide[^b].\n\n[^1]: The book"),
            "<p>Cells<sup>1</sup> divide<sup>b</sup>.</p><p><sup>1</sup>: The book</p>"
        );
        assert_eq!(note("a [^ b] c"), "<p>a [^ b] c</p>");
    }

    #[test]
    fn formulas_and_powers_are_drawn() {
        let half = note("so $\\frac{1}{2}$ of it");
        assert!(
            half.contains("<mfrac><mn>1</mn><mn>2</mn></mfrac>"),
            "{half}"
        );
        assert!(note("$$\nE = mc^2\n$$").contains("<math display=\"block\">"));
        assert!(line("What is $x^2$?").contains("<msup>"));
        assert!(line("**What** is $x^2$?").starts_with("What is "));
        for (text, shown) in [
            ("**Why** did it **start**?", "Why did it start?"),
            ("**Issue:** is it?", "Issue: is it?"),
            (
                "What does `a<b` do in `C`?",
                "What does <code>a&lt;b</code> do in <code>C</code>?",
            ),
            ("What is 2 ** 3 ** 2?", "What is 2 ** 3 ** 2?"),
            ("What is `2**3**2`?", "What is <code>2**3**2</code>?"),
            ("One ` alone", "One ` alone"),
        ] {
            assert_eq!(line(text), shown);
        }
        assert!(line("\\int_0^1 x dx").contains("<math"));
        assert!(line("$\\ce{H2O}$").contains("<msub>"));
        for (arrow, tag) in [
            ("->[heat]", "<mover>"),
            ("->[\\Delta]", "<mover>"),
            ("->[$\\Delta$][H2SO4]", "<munderover>"),
            ("<=>[H+][100 °C]", "<munderover>"),
            ("->[][Pt, 5 atm]", "<m"),
        ] {
            let drawn = line(&format!("$$\\ce{{2A {arrow} B2}}$$"));
            assert!(drawn.contains(tag) && !drawn.contains('$'), "{drawn}");
        }
        assert!(note("$\\begin{align} a &= b \\\\ c &= d \\end{align}$").contains("<mtable"));
        for known in [
            r"\SI{5}{m}",
            r"\qty{9.81}{m/s^2}",
            r"\pu{5 mol}",
            r"\dv{x}{t} + \pdv{f}{x}",
            r"\int x \dd x",
            r"\abs{x} = \norm{x}",
            r"\sum_{\substack{i\\j}} x",
            r"z \in \C, q \in \Q",
            r"\eval{x^2}_0",
            r"\cancelto{0}{x}",
            r"\widetilde{x} + \pmb{y} \mbox{ if } x",
            r"\sech x",
            r"\begin{split} a &= b \\ &= c \end{split}",
            r"\begin{eqnarray} a &=& b \end{eqnarray}",
            r"\begin{alignat}{2} a &= b \end{alignat}",
        ] {
            let drawn = note(&format!("$${known}$$"));
            assert!(drawn.contains("<math") && !drawn.contains('$'), "{known}");
        }
        // One thing in brackets is d/dx, and not a fraction with what comes behind it.
        assert_eq!(note(r"$\dv{x} f$"), r"<p>$\dv{x} f$</p>");
        // The way AI apps write them.
        for text in [
            r"so \( E = mc^2 \) holds",
            "so \\[\n  E = mc^2\n\\]\nholds",
            "- one\n  \\[ E = mc^2 \\]",
        ] {
            let drawn = note(text);
            let marks = ['\\', '$', '['];
            assert!(
                drawn.contains("<msup>") && !drawn.contains(marks),
                "{drawn}"
            );
        }
        let drawn = line(r"Why is \(x^2\) more than $x$?");
        assert!(drawn.starts_with("Why is <math>") && drawn.matches("<math").count() == 2);
        assert_eq!(
            note(r"see \[1\] and \(or not\)"),
            "<p>see [1] and (or not)</p>"
        );
        assert_eq!(note(r"`\(x^2\)`"), r"<p><code>\(x^2\)</code></p>");
        let rows = r"$$\begin{matrix} 1 \\[2pt] 2 \end{matrix}$$ and \(y^2\)";
        assert_eq!(note(rows).matches("<math").count(), 2);
        // What can't be drawn is shown as it was typed.
        assert_eq!(note("$\\nosuchthing{1}$"), "<p>$\\nosuchthing{1}$</p>");
        for (from, to) in [
            ("6.02 × 10^23 atoms", "6.02 × 10<sup>23</sup> atoms"),
            ("H~2~O and x^2^ is", "H<sub>2</sub>O and x<sup>2</sup> is"),
            ("~5 g or ~6 g", "~5 g or ~6 g"),
            ("m s^-1", "m s<sup>-1</sup>"),
            ("Ca^2+ and Na^+", "Ca<sup>2+</sup> and Na<sup>+</sup>"),
            (
                "x^2+1, x^2 + 1, x^n",
                "x<sup>2</sup>+1, x<sup>2</sup> + 1, x<sup>n</sup>",
            ),
            ("^_^ and a^bc", "^_^ and a^bc"),
            ("$5 to $10", "$5 to $10"),
        ] {
            assert_eq!(line(from), to, "{from}");
        }
    }

    #[test]
    fn formulas_in_an_excerpt_are_drawn() {
        let found =
            formulas(r"the $\frac{**velocity**}{2}$ is $5 or $6, $$ x^2 $$ and $\nosuch{1}$, $x");
        let places: Vec<&str> = found.iter().map(|(place, _)| *place).collect();
        assert_eq!(places, [r"$\frac{**velocity**}{2}$", "$$ x^2 $$"]);
        assert!(!found[0].1.contains('*'), "{}", found[0].1);
        assert!(found[1].1.contains("<msup>"), "{}", found[1].1);
    }

    #[test]
    fn formulas_in_an_excerpt_from_a_pdf_are_drawn() {
        let drawn = |text, from| -> String {
            let mut out = String::from(text);
            for (typed, math) in formulas_from(text, Some(from)) {
                out = out.replacen(typed, &math, 1);
            }
            out
        };
        assert_eq!(
            drawn(
                "so **g^2_t** ← ∑_(i=1)^n **moment**·x_i my_file <b_1",
                Printed::Pdf
            ),
            "so **g<sup>2</sup><sub>t</sub>** ← ∑<sub>i=1</sub><sup>n</sup> \
             moment·x<sub>i</sub> my_file &lt;b<sub>1</sub>"
        );
        assert_eq!(
            drawn("the **energy E_d** of my_file", Printed::Office),
            "the **energy E<sub>d</sub>** of my_file"
        );
        assert_eq!(
            drawn("β^(p(t−i))_2 |g|^p f^(n", Printed::Pdf),
            "β<sup>p(t−i)</sup><sub>2</sub> |g|<sup>p</sup> f^(n"
        );
    }

    #[test]
    fn nothing_from_a_note_becomes_part_of_the_page() {
        let bad = "<script>alert(1)</script>";
        for text in [
            bad.to_string(),
            format!("a {bad} b"),
            format!("$\\text{{{bad}}}$"),
            format!("$$\\operatorname{{{bad}}}$$"),
            format!("```\n{bad}\n```"),
            format!("`{bad}` =={bad}== x^2{bad}"),
            format!("|{bad}|\n|-|\n|{bad}|"),
            "<b onclick=alert(1)>bold</b> <img src=x onerror=alert(1)>".into(),
            "[a](javascript:alert(1)) $\\href{javascript:alert(1)}{a}$".into(),
            "$\\color{red\" onclick=\"alert(1)}{x}$".into(),
            "```\"><script>\nx\n```".into(),
        ] {
            for html in [note(&text), line(&text)] {
                let tags = html.split('<').skip(1);
                for t in tags {
                    let t = t.split('>').next().unwrap();
                    let bad = ["script", "img", "a "].iter().any(|b| t.starts_with(b));
                    assert!(!bad && !t.contains("onclick="), "{text} gives {html}");
                }
            }
        }
    }
}
