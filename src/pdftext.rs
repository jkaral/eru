//! PDFs store text the way it was printed. Many made with LaTeX have "fi" as one letter, put an
//! accent next to its letter, and split words over two lines. Then nobody finds "definition",
//! "Schrödinger" or "information" on the page. Some don't say which letters their signs are.

mod boxes;
mod formulas;
mod fractions;
mod headings;
mod layout;
mod letters;
mod limits;
mod lines;
mod names;
mod nuclides;
mod order;
mod rtl;
mod tables;
mod tex;
mod widths;

use std::collections::HashSet;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use anyhow::{Result, bail};
use lopdf::Document;

use crate::ingest::unless_it_panics;
use crate::office;
use crate::pdfscan;
pub use fractions::has_steps;
pub use rtl::from_right;

/// The text of every page of a PDF. A page that can't be read has none.
pub fn pages(pdf: &[u8]) -> Result<Vec<String>> {
    let doc = opened(pdf)?;
    let all: Vec<u32> = doc.get_pages().into_keys().collect();
    read(doc, all)
}

/// Only the hidden text of these pages (the first page is 0): what the note app made of handwriting.
pub fn hidden(pdf: &[u8], pages: &[usize]) -> Result<Vec<String>> {
    let mut doc = opened(pdf)?;
    let all = doc.get_pages();
    let numbers: Vec<u32> = pages.iter().map(|&p| p as u32 + 1).collect();
    for page in numbers.iter().filter_map(|n| all.get(n)) {
        pdfscan::hidden::keep(&mut doc, *page)?;
    }
    read(doc, numbers)
}

fn opened(pdf: &[u8]) -> Result<Document> {
    let mut doc = Document::load_mem(pdf)?;
    if doc.is_encrypted() {
        doc.decrypt("")?;
    }
    Ok(doc)
}

fn read(mut doc: Document, numbers: Vec<u32>) -> Result<Vec<String>> {
    letters::repair(&mut doc);
    names::repair(&mut doc);
    widths::repair(&mut doc);
    lines::repair(&mut doc);
    let read = |n: u32| {
        unless_it_panics(|| {
            let mut page = order::Page::default();
            pdf_extract::output_doc_page(&doc, &mut page, n)?;
            let text = nuclides::marked(&page.finish()?);
            Ok(rtl::in_reading_order(&doc, n, text)?)
        })
    };
    let texts: Vec<Result<String>> = numbers.into_iter().map(read).collect();
    if !texts.iter().any(Result::is_ok) {
        bail!("none of its pages have text that can be read");
    }
    let mut texts: Vec<String> = texts.into_iter().map(Result::unwrap_or_default).collect();
    repair(&mut texts);
    Ok(texts)
}

/// Put the text of the pages of one PDF back into ordinary words.
pub fn repair(pages: &mut [String]) {
    for page in pages.iter_mut() {
        // The mark for where a word may be split is only printed where it is.
        if page.contains("\u{ad}\n") {
            *page = page.replace("\u{ad}\n", "-\n");
        }
        if page.contains(printed) {
            *page = letters(page);
        }
        // Browsers print this sign where they split a word.
        if page.contains("\u{2010}\n") {
            *page = page.replace("\u{2010}\n", "-\n");
        }
    }
    if !pages.iter().any(|p| p.contains("-\n")) {
        return;
    }
    // Whether "in-" and "deed" are one word, the rest of the document says best.
    let mut known = HashSet::new();
    for page in pages.iter() {
        known.extend(whole_lines(page).flat_map(words));
    }
    for page in pages {
        if page.contains("-\n") {
            *page = whole_words(page, &known);
        }
    }
}

/// Is this the same text, read better? Spaces, new lines, accents and the signs for powers and
/// fractions don't count.
pub fn same_words(a: &str, b: &str) -> bool {
    fn words(text: &str) -> impl Iterator<Item = char> {
        let signs = |c: char| c.is_whitespace() || "^_()/`".contains(c) || mark(c).is_some();
        let plain = text
            .nfd()
            .filter(move |c| !signs(*c) && !is_combining_mark(*c));
        plain.map(|c| if c == '°' { 'o' } else { c })
    }
    words(a).eq(words(b))
}

/// Do these have the same letters, in whatever order?
pub fn same_letters(a: &str, b: &str) -> bool {
    let sorted = |text: &str| {
        let mut letters: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).collect();
        letters.sort_unstable();
        letters
    };
    sorted(a) == sorted(b)
}

/// Is most of what is printed on a page missing from its text? Then the PDF doesn't say which
/// letters its signs are, and only a look at the page helps. `printed` counts the bytes of the
/// signs: one or two for each.
pub fn is_lost(text: &str, printed: usize) -> bool {
    let known = |c: &char| !c.is_whitespace() && !unknown(*c);
    text.chars().filter(known).count() * 8 < printed
}

/// Could this line be "O S M O S I S"? Whether it is, the gaps between its letters tell.
pub fn is_spaced_out(line: &str) -> bool {
    let (mut pieces, mut letters) = (0, 0);
    for piece in line.split_whitespace() {
        pieces += 1;
        letters += usize::from(piece.chars().count() == 1 && piece.contains(char::is_alphabetic));
    }
    letters >= 5 && letters * 5 >= pieces * 3
}

/// Signs that a PDF doesn't give a letter for.
fn unknown(c: char) -> bool {
    matches!(c, '\u{fffd}' | '\u{e000}'..='\u{f8ff}') || c.is_control()
}

/// Letters that `letters` replaces.
fn printed(c: char) -> bool {
    matches!(c, 'ﬀ'..='ﬆ' | '\u{ad}')
        || shape(c)
        || in_maths(c)
        || empty(c)
        || mark(c).is_some()
        || office::is_private(c)
        || office::piece(c).is_some()
        || own_shape(c).is_some()
        || matches!(c, '\u{31f}' | '\u{33a}' | 'º' | '`')
}

/// Digits and capitals with a shape of their own: "1984" with some digits below the line, and small
/// capitals. Adobe has codes for them that aren't letters.
fn own_shape(c: char) -> Option<char> {
    let ascii = match c as u32 {
        n @ 0xf730..=0xf739 => n - 0xf700,
        n @ 0xf761..=0xf77a => n - 0xf700 - 0x20,
        _ => return None,
    };
    char::from_u32(ascii)
}

/// Hebrew and Arabic letters the way they look at one place in a word.
fn shape(c: char) -> bool {
    matches!(c, '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

/// Letters of Word's formulas. "𝑥" is another sign than "x", so nobody could find it by typing.
fn in_maths(c: char) -> bool {
    matches!(c, '\u{1d400}'..='\u{1d7ff}' | 'ℎ')
}

/// The letters that one of these stands for.
fn ordinary(c: char) -> impl Iterator<Item = char> {
    // Word's font for formulas has its h at a place that no letter has.
    let c = if c == '\u{1d455}' { 'h' } else { c };
    c.nfkc()
}

/// Codes that show nothing. The database ends a text at the first one.
fn empty(c: char) -> bool {
    c.is_control() && !c.is_whitespace()
}

/// The accent that goes on top of a letter, for one that stands next to it.
fn mark(c: char) -> Option<char> {
    Some(match c {
        '¨' => '\u{308}',
        '´' => '\u{301}',
        'ˆ' => '\u{302}',
        '˜' => '\u{303}',
        'ˇ' => '\u{30c}',
        '˚' => '\u{30a}',
        '¸' => '\u{327}',
        '˝' => '\u{30b}',
        '˘' => '\u{306}',
        '¯' => '\u{304}',
        '˙' => '\u{307}',
        '˛' => '\u{328}',
        _ => return None,
    })
}

/// Typed text without what comes along when it is copied from a PDF or a web page and nobody sees:
/// "ﬁ" as one letter, wide letters, and marks inside words. The words couldn't be found.
pub fn as_typed(text: String) -> String {
    let joined = |c: char| matches!(c, 'ﬀ'..='ﬆ');
    let wide = |c: char| matches!(c, '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ');
    // Thai, Lao, Burmese and Khmer have no spaces between words, but sometimes this.
    let between_words = text.contains(
        |c| matches!(c, '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}'),
    );
    let unseen = |c: char| match c {
        '\u{200b}' => !between_words,
        _ => matches!(c, '\u{ad}' | '\u{2060}' | '\u{feff}'),
    };
    if !text.contains(|c| joined(c) || wide(c) || in_maths(c) || unseen(c)) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars().filter(|c| !unseen(*c)) {
        if joined(c) || wide(c) || in_maths(c) {
            out.extend(ordinary(c));
        } else {
            out.push(c);
        }
    }
    out
}

fn letters(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    let formulas = has_formulas(text);
    let mut gone = false;
    while let Some(c) = rest.next() {
        match c {
            '\n' if gone && line_is_empty(&out) => {
                out.truncate(out.trim_end_matches(' ').len());
                gone = false;
            }
            _ if !office::is_private(c)
                && let Some(piece) = office::piece(c) =>
            {
                gone |= piece.is_empty();
                out += piece;
            }
            _ if formulas && let Some(piece) = office::piece(c) => {
                gone |= piece.is_empty();
                out += piece;
            }
            _ if matches!(c, 'ﬀ'..='ﬆ') || shape(c) || in_maths(c) => out.extend(ordinary(c)),
            // Marks where a word may be split. It isn't printed.
            '\u{ad}' => {}
            _ if empty(c) => {}
            // Some fonts have the ring of "å" or the "o" of "1º" where degrees belong.
            '˚' | 'º' if is_degree(&out, c, rest.peek()) => out.push('°'),
            _ if let Some(plain) = own_shape(c) => out.push(plain),
            // LaTeX's other shapes of π and ρ. In phonetics these signs are below a letter.
            '\u{31f}' if !out.ends_with(char::is_alphabetic) => out.push('ϖ'),
            '\u{33a}' if !out.ends_with(char::is_alphabetic) => out.push('ϱ'),
            '`' if let Some(letter) = under_grave(&out, &mut rest.clone()) => {
                rest.next();
                out.push(letter);
            }
            _ if office::is_private(c) => {
                // More of them together are ordinary letters of a font that doesn't say which.
                let next = rest.peek().copied().unwrap_or('\n');
                let alone = !out.ends_with(office::is_private) && !office::is_private(next);
                let before = out.trim_end_matches(' ');
                let starts = next.is_whitespace() && (before.is_empty() || before.ends_with('\n'));
                let ends = next == '\n' && out.ends_with(' ');
                let sign = if formulas && !(starts || ends) {
                    office::in_formula(c)
                } else {
                    office::in_pdf(c, starts || ends).filter(|_| alone || formulas)
                };
                out.push(sign.unwrap_or(c));
            }
            _ => {
                // "it´s" has an apostrophe there. LaTeX writes ı for an i that will take an accent.
                let next = rest.peek().map(|l| if *l == 'ı' { 'i' } else { *l });
                let fits = |l: &char| c != '´' || "aeiouyAEIOUY".contains(*l);
                let whole = mark(c)
                    .zip(next.filter(fits))
                    .and_then(|(mark, letter)| unicode_normalization::char::compose(letter, mark));
                if whole.is_some() {
                    rest.next();
                }
                out.push(whole.unwrap_or(c));
            }
        }
    }
    out
}

/// The "è" of "Amp`ere". The same sign is a quote, and stands around code: then there is no letter in
/// front of it, or another one of them behind the letter.
fn under_grave(before: &str, after: &mut impl Iterator<Item = char>) -> Option<char> {
    let letter = after.next().filter(|c| "aeiouAEIOU".contains(*c))?;
    let alone = before.ends_with(char::is_alphabetic) && after.next() != Some('`');
    alone.then(|| unicode_normalization::char::compose(letter, '\u{300}'))?
}

/// Does "°" belong here, as in "37 °C" and "90°"? "1º" is "first" in Spanish.
fn is_degree(before: &str, sign: char, next: Option<&char>) -> bool {
    let is_unit = matches!(next, Some('C' | 'F'));
    let alone = sign == '˚' && !next.is_some_and(|c| c.is_alphabetic());
    let number = if is_unit {
        before.trim_end_matches(' ')
    } else {
        before
    };
    (is_unit || alone) && number.ends_with(|c: char| c.is_ascii_digit())
}

fn line_is_empty(text: &str) -> bool {
    text.trim_end_matches(' ').ends_with('\n')
}

/// Do the codes on this page come from the formulas of Word's old editor? There are signs such as
/// "=" and "×" among them then, and no words.
fn has_formulas(text: &str) -> bool {
    let (mut signs, mut all, mut run) = (0, 0, 0);
    for c in text.chars() {
        let code = if office::is_private(c) {
            c as u32 - 0xf000
        } else {
            0
        };
        let is_letter = matches!(code, 0x41..=0x5a | 0x61..=0x7a);
        run = if is_letter { run + 1 } else { 0 };
        if run > 3 {
            return false;
        }
        all += usize::from(code > 0x20);
        signs += usize::from(matches!(
            code,
            0x28..=0x2d | 0x3c..=0x3e | 0xa3 | 0xb1..=0xb4 | 0xb6 | 0xb9..=0xbb | 0xd1 | 0xd7
                | 0xe5..=0xf2 | 0xf6..=0xfe
        ));
    }
    signs > 0 && all >= 3
}

/// The text without the halves of split words, which would count as words.
fn whole_lines(text: &str) -> impl Iterator<Item = &str> {
    let letter = |c: char| c.is_alphabetic();
    let splits = text.matches("-\n").count();
    text.split("-\n").enumerate().map(move |(i, piece)| {
        let piece = piece.trim_start_matches('\n');
        let piece = if i > 0 {
            piece.trim_start_matches(letter)
        } else {
            piece
        };
        if i < splits {
            piece.trim_end_matches(letter)
        } else {
            piece
        }
    })
}

/// All words, in small letters. "mixed-mode" is one, and so are "mixed" and "mode".
fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !c.is_alphabetic() && c != '-')
        .flat_map(|w| {
            let parts = w.contains('-').then(|| w.split('-')).into_iter().flatten();
            std::iter::once(w).chain(parts)
        })
        .filter(|w| !w.is_empty() && !w.ends_with('-'))
        .map(str::to_lowercase)
}

/// Join the words that were split at the end of a line.
fn whole_words(text: &str, known: &HashSet<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("-\n") {
        let (before, after) = (&rest[..at], rest[at + 1..].trim_start_matches('\n'));
        out += before;
        let start = before.rfind(|c: char| !c.is_alphabetic());
        let start = start.map_or(0, |i| {
            i + before[i..].chars().next().map_or(1, char::len_utf8)
        });
        let end = after
            .find(|c: char| !c.is_alphabetic())
            .unwrap_or(after.len());
        let (first, second) = (&before[start..], &after[..end]);
        if one_word(first, second, known) {
            out += second;
            // The line ends after the word.
            let left = after[end..].trim_start_matches(' ');
            let sign = left.find(|c: char| c.is_whitespace() || c.is_alphanumeric());
            let sign = sign.unwrap_or(left.len());
            out += &left[..sign];
            out.push('\n');
            rest = left[sign..].trim_start_matches([' ', '\n']);
        } else {
            out += "-\n";
            rest = &rest[at + 2..];
        }
    }
    out + rest
}

fn one_word(first: &str, second: &str, known: &HashSet<String>) -> bool {
    if first.chars().count() < 2
        || second.chars().count() < 2
        || !second.starts_with(char::is_lowercase)
    {
        return false;
    }
    let (first, second) = (first.to_lowercase(), second.to_lowercase());
    // The second half of "discov-ered" is no word, and the one of "mixed-mode" is.
    known.contains(&format!("{first}{second}"))
        || !(known.contains(&format!("{first}-{second}")) || known.contains(&second))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repaired(pages: &[&str]) -> Vec<String> {
        let mut pages: Vec<String> = pages.iter().map(|p| p.to_string()).collect();
        repair(&mut pages);
        pages
    }

    #[test]
    fn a_page_that_is_read_better_is_the_same_page() {
        assert!(same_words(
            "w \u{338}= 0 at 37 oC, ¯x",
            "w ≠ 0 at 37 °C, x\u{304}"
        ));
        assert!(!same_words("w = 0", "w = 1"));
    }

    #[test]
    fn joins_words_that_a_soft_hyphen_splits() {
        for (printed, text) in [
            ("The infor\u{ad}\nmation.", "The information.\n"),
            ("The infor\u{ad}\n\nmation.", "The information.\n"),
            // Some PDFs have this sign for every hyphen, so the word may really have one.
            (
                "A time-dependent wave. A time\u{ad}\ndependent field.",
                "A time-dependent wave. A time-\ndependent field.",
            ),
            ("Anti\u{ad}\nSemitism", "Anti-\nSemitism"),
            ("The infor-\nmation.", "The information.\n"),
            (
                "A time-dependent wave. A time-\ndependent field.",
                "A time-dependent wave. A time-\ndependent field.",
            ),
            ("nico\u{2010}\ntinamide", "nicotinamide\n"),
            ("a soft\u{ad}ware", "a software"),
        ] {
            assert_eq!(repaired(&[printed]), [text]);
        }
    }

    #[test]
    fn typed_words_are_the_ones_a_student_searches_for() {
        let typed = |text: &str| as_typed(text.to_string());
        assert_eq!(typed("an eﬃcient ﬂow"), "an efficient flow");
        assert_eq!(
            typed("photo\u{ad}synthesis, zero\u{200b}width"),
            "photosynthesis, zerowidth"
        );
        assert_eq!(typed("ＤＮＡ ２"), "DNA 2");
        assert_eq!(typed("𝐸 = ℎ𝑓, 𝛼 in ℝ, 𝗯𝗼𝗹𝗱"), "E = hf, α in ℝ, bold");
        assert_eq!(typed("𝑤\u{1d455}𝑒𝑛 𝑘 = 0"), "when k = 0");
        for same in [
            "x² ½ …",
            "می\u{200c}خواهم",
            "Schrödinger　方程式、",
            "ภาษา\u{200b}ไทย",
        ] {
            assert_eq!(typed(same), same);
        }
    }

    #[test]
    fn puts_printed_letters_back() {
        for (printed, text) in [
            (
                "The deﬁnition of a ﬂow, eﬃcient",
                "The definition of a flow, efficient",
            ),
            ("Schr¨odinger and Poincar´e", "Schrödinger and Poincaré"),
            ("soft\u{ad}ware", "software"),
            ("𝐸 = 𝑚𝑐^2 and 𝛼", "E = mc^2 and α"),
            // Lists from Word, and signs from its fonts.
            (
                "\u{f0b7} one\n\u{f0a7} two\n \u{f076} three",
                "• one\n• two\n • three",
            ),
            ("\u{f0fc} done \u{f0e0} next", "✓ done → next"),
            ("an \u{f061} particle, \u{f06c}/2", "an α particle, λ/2"),
            // Letters of a font that doesn't say which.
            ("a \u{f048}\u{f069} b", "a \u{f048}\u{f069} b"),
            // Maths, and accents that stand alone.
            ("x² ≤ ½ on ˜M, at 20 ˚C", "x² ≤ ½ on ˜M, at 20 °C"),
            ("5´ to 3´ end, and it´s", "5´ to 3´ end, and it´s"),
        ] {
            assert_eq!(repaired(&[printed]), [text]);
        }
    }

    #[test]
    fn a_grave_accent_goes_on_its_letter() {
        for (printed, text) in [
            ("Amp`ere", "Ampère"),
            ("d´ej`a vu", "déjà vu"),
            ("Poincar´e", "Poincaré"),
            ("`a", "`a"),
            ("type `a` here", "type `a` here"),
            ("x`a` here", "x`a` here"),
            ("the ``end''", "the ``end''"),
            ("5`a", "5`a"),
            ("it´s", "it´s"),
            ("the`cell'", "the`cell'"),
        ] {
            assert_eq!(repaired(&[printed]), [text]);
        }
        assert!(same_words("Amp`ere", "Ampère"));
    }

    #[test]
    fn formulas_of_words_old_editor_have_their_signs() {
        let mut page = [
            "a\u{f0e6}\u{f0f6} b\n\u{f0e7}\u{f0f7}\nx\u{f03d}\u{f02d}\u{f061} \u{f0b4} 2"
                .to_string(),
        ];
        repair(&mut page);
        assert_eq!(page[0], "a() b\nx=−α × 2");
        let mut angles = ["(\u{f066}\u{f02c} \u{f079}\u{f029}".to_string()];
        repair(&mut angles);
        assert_eq!(angles[0], "(φ, ψ)");
        // Letters of a font that doesn't say which.
        let page = ["\u{f054}\u{f068}\u{f065}\u{f06e}\u{f03d}".to_string()];
        let mut same = page.clone();
        repair(&mut same);
        assert_eq!(same, page);
        let mut latex =
            ["\u{f8eb}\n\u{f8ec}\n\u{f8ed}\n1 2\n3 4\n\u{f8f6}\n\u{f8f7}\n\u{f8f8}".to_string()];
        repair(&mut latex);
        assert_eq!(latex[0], "(\n1 2\n3 4\n)\n");
    }

    #[test]
    fn digits_and_letters_with_a_shape_of_their_own_are_plain() {
        let mut page = ["In \u{f731}\u{f739}\u{f738}\u{f734}, N\u{f761}\u{f774}\u{f76f}, \u{31f} = \u{33a}, t\u{31f}".into()];
        repair(&mut page);
        assert_eq!(page[0], "In 1984, NATO, ϖ = ϱ, t\u{31f}");
    }

    #[test]
    fn degrees_have_their_own_sign() {
        let mut page = ["36 ˚C, 31.4˚C, 90˚, 20 ºC, 1º, 5 ˚A, ˚C".to_string()];
        repair(&mut page);
        assert_eq!(page[0], "36 °C, 31.4°C, 90°, 20 °C, 1º, 5 Å, ˚C");
    }

    #[test]
    fn puts_an_accent_on_the_letter_beside_it() {
        for (printed, text) in [
            ("fran¸cais", "français"),
            ("Erd˝os", "Erdős"),
            ("˘a", "ă"),
            ("¯a", "ā"),
            ("˙z", "ż"),
            ("˛a", "ą"),
            ("Garc´ıa", "García"),
            ("na¨ıve", "naïve"),
            ("Schr¨odinger", "Schrödinger"),
            ("it´s", "it´s"),
            ("5´ and", "5´ and"),
            ("dx ˙ y", "dx ˙ y"),
            ("kır", "kır"),
        ] {
            assert_eq!(repaired(&[printed]), [text], "{printed}");
        }
    }

    #[test]
    fn powers_stay_powers() {
        let pdf = std::fs::read("tests/fixtures/powers.pdf").unwrap();
        assert_eq!(
            pages(&pdf).unwrap()[0].trim(),
            "One mole is 6.02 × 10^23 particles, on the 1st day.\n\n\
              SO4^2− and x^2 + 1, at 5 m s^−1 or e^x."
        );
    }

    #[test]
    fn knows_when_the_letters_are_missing() {
        assert_eq!(repaired(&["Lecture 1\n\0\0\u{1}\n"]), ["Lecture 1\n\n"]);
        // Two bytes for each sign.
        assert!(is_lost("Lecture 1\n\n", 1_900) && is_lost("\u{e001}\u{fffd} \u{e002}", 60));
        assert!(!is_lost("Water moves to where the salt is", 64) && !is_lost("", 0));
        assert!(!is_lost("Contents ........ 4", 38));
    }

    #[test]
    fn joins_words_split_over_two_lines() {
        let pages = [
            "The infor-\nmation in a time-\ndependent field, and in-\n\ndeed, a point-\nlike charge.",
            "A time-dependent wave. Information like this is a point of discussion.",
        ];
        assert_eq!(
            repaired(&pages)[0],
            "The information\nin a time-\ndependent field, and indeed,\na point-\nlike charge."
        );
        // Printed by a browser.
        let chrome = ["Made by nico\u{2010}\ntinamide. A well\u{2010}known one."];
        let whole = "Made by nicotinamide.\nA well\u{2010}known one.";
        assert_eq!(repaired(&chrome), [whole]);
        // Lists, sums and names.
        for text in [
            "-\nitem",
            "a -\nb",
            "2-\n3",
            "Anti-\nSemitism",
            "x-\ny",
            "-\n-\n",
        ] {
            assert_eq!(repaired(&[text]), [text]);
        }
    }
}
