//! Arabic, Hebrew and Persian. Most PDFs store their letters from left to right, the way the ink
//! lies on the page, so the text comes out backwards. This goes by where every letter is printed
//! and puts the lines back in reading order.

use lopdf::Document;
use pdf_extract::{MediaBox, OutputDev, OutputError, Transform};
use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// The text of page `n`, turned around if it came out backwards.
pub fn in_reading_order(doc: &Document, n: u32, text: String) -> Result<String, OutputError> {
    if !text.contains(from_right) {
        return Ok(text);
    }
    Ok(with_points_in_front(&turned(doc, n, text)?))
}

/// A list that goes from the right has its points on the right, and some programs leave them on the left.
/// Either way they come before the words.
fn with_points_in_front(text: &str) -> String {
    const POINTS: [char; 8] = ['•', '◦', '▪', '●', '○', '■', '–', '➢'];
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let words = line.trim();
        let point = words.chars().next_back().filter(|c| POINTS.contains(c));
        let before = point.map(|p| &words[..words.len() - p.len_utf8()]);
        let before =
            before.filter(|b| b.ends_with(' ') && b.contains(from_right) && !b.starts_with(POINTS));
        match (point, before) {
            (Some(point), Some(before)) => {
                out += &format!("{point} {}", before.trim_end());
                out += &line[line.trim_end().len()..];
            }
            _ => out += line,
        }
    }
    out
}

/// The sign for "no space here" between two parts of a Persian word takes no room. Where it does, the PDF
/// has one sign for it and for a space.
pub fn with_spaces(letters: &str, width: f64) -> &str {
    if letters == "\u{200c}" && width > 0.1 {
        " "
    } else {
        letters
    }
}

fn turned(doc: &Document, n: u32, text: String) -> Result<String, OutputError> {
    let mut page = Page::default();
    pdf_extract::output_doc_page(doc, &mut page, n)?;
    let backwards = page.is_backwards();
    let new = page.text();
    // Hidden text can lie anywhere, so what the words look like counts more.
    let gain = 2 * (order(&new) - order(&text)) + if backwards { 1 } else { -1 };
    if gain <= 0 {
        return Ok(text);
    }
    Ok(turned_lines(&text, &new).unwrap_or(new))
}

/// The text with its lines from the right as they are in `new`. The other lines stay the way they
/// are, because their formulas are written out already. Nothing when a line isn't in both.
fn turned_lines(text: &str, new: &str) -> Option<String> {
    let letters = |line: &str| -> Vec<char> {
        let signs = line.nfkc().filter(|c| c.is_alphanumeric());
        let mut signs: Vec<char> = signs.collect();
        signs.sort_unstable();
        signs
    };
    let turned = new.lines().filter(|l| l.contains(from_right));
    let mut turned: Vec<_> = turned.map(|l| (letters(l), l)).collect();
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if line.contains(from_right) {
            let signs = letters(line);
            let at = turned.iter().position(|(other, _)| *other == signs)?;
            out += turned.remove(at).1;
        } else {
            out += line;
        }
        out.push('\n');
    }
    turned.is_empty().then_some(out)
}

/// A letter of a script that is read from right to left.
pub fn from_right(c: char) -> bool {
    matches!(bidi_class(c), BidiClass::R | BidiClass::AL)
}

/// How much the words look the right way round: some letters only end a word, and many Arabic words
/// begin with "ال".
fn order(text: &str) -> i32 {
    let last = |c: &char| "ךםןףץةىیے".contains(*c);
    let text: String = text.nfkc().filter(|c| !is_combining_mark(*c)).collect();
    let mut score = 0;
    for word in text.split(|c| !from_right(c)) {
        let letters: Vec<char> = word.chars().collect();
        if let [first, .., end] = &letters[..] {
            score += last(end) as i32 - last(first) as i32;
        }
        if letters.len() > 3 {
            score += letters.starts_with(&['ا', 'ل']) as i32;
            score -= letters.ends_with(&['ل', 'ا']) as i32;
        }
    }
    score
}

/// One printed sign, which can stand for more than one letter.
struct Sign {
    letters: String,
    start: f64,
    end: f64,
    down: f64,
    size: f64,
}

impl Sign {
    fn middle(&self) -> f64 {
        (self.start + self.end) / 2.
    }
}

#[derive(Default)]
struct Line {
    signs: Vec<Sign>,
    /// How far down it is, and how large its letters are.
    down: f64,
    size: f64,
}

#[derive(Default)]
struct Page(Vec<Line>);

impl OutputDev for Page {
    fn output_character(
        &mut self,
        at: &Transform,
        width: f64,
        _: f64,
        size: f64,
        letters: &str,
    ) -> Result<(), OutputError> {
        // Which way the signs go. A page can be turned, and hidden text can be mirrored.
        let (x, y) = (at.m11, at.m12);
        let length = x.hypot(y);
        if length == 0. {
            return Ok(());
        }
        let mirrored = at.m11 * at.m22 - at.m12 * at.m21 < 0.;
        let way = if mirrored { -1. } else { 1. };
        let (x, y) = (way * x / length, way * y / length);
        let size = (size * length).abs();
        let start = at.m31 * x + at.m32 * y;
        let end = start + way * width * size;
        let down = at.m31 * y - at.m32 * x;
        let near = |l: &Line| (l.down - down).abs() <= l.size.max(size) * 0.5;
        if !self.0.last().is_some_and(near) {
            self.0.push(Line {
                down,
                size,
                ..Line::default()
            });
        }
        if let Some(line) = self.0.last_mut() {
            line.size = line.size.max(size);
            line.signs.push(Sign {
                letters: with_spaces(letters, width).into(),
                start: start.min(end),
                end: start.max(end),
                down,
                size,
            });
        }
        Ok(())
    }

    fn begin_page(
        &mut self,
        _: u32,
        _: &MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

impl Page {
    /// Do most letters come from left to right, although they are read from the right?
    fn is_backwards(&self) -> bool {
        let pairs = self.0.iter().flat_map(|l| l.signs.windows(2));
        let read = |s: &Sign| s.letters.contains(from_right);
        let steps = pairs
            .filter(|p| read(&p[0]) && read(&p[1]))
            .map(|p| if p[1].start > p[0].start { 1 } else { -1 });
        steps.sum::<i32>() > 0
    }

    fn text(self) -> String {
        let mut out = String::new();
        let mut before: Option<(f64, f64)> = None;
        let lines: Vec<_> = self
            .0
            .into_iter()
            .map(|l| (l.down, l.size, l.in_print()))
            .collect();
        let all = lines.iter().flat_map(|(_, _, signs)| signs);
        let from_the_right = all.fold(0, |n, s| match side(s) {
            Some(true) => n + 1,
            Some(false) => n - 1,
            None => n,
        }) > 0;
        // Some PDFs store the bracket that is printed, others the one that was typed.
        let printed = lines.iter().fold(0, |n, (_, _, signs)| {
            match signs.iter().find(|s| *s == "(" || *s == ")") {
                Some(s) if signs.iter().any(|s| s.contains(from_right)) => {
                    n + if s == "(" { 1 } else { -1 }
                }
                _ => n,
            }
        }) > 0;
        for (down, size, signs) in lines {
            if let Some((above, height)) = before {
                let far = (down - above).abs() > height.max(size) * 1.5;
                out += if far { "\n\n" } else { "\n" };
            }
            before = Some((down, size));
            out += in_order(&signs, from_the_right, printed).trim();
        }
        out
    }
}

impl Line {
    /// The signs from left to right, with a space where there is one in print.
    fn in_print(mut self) -> Vec<String> {
        // A letter can stand under the next one, so their middles tell the order.
        self.signs.sort_by(|a, b| a.middle().total_cmp(&b.middle()));
        let mark = |s: &Sign| !s.letters.is_empty() && s.letters.chars().all(is_combining_mark);
        let (marks, mut signs): (Vec<Sign>, Vec<Sign>) = self.signs.into_iter().partition(mark);
        // An accent goes with the letter that it is on.
        for m in marks {
            let middle = m.middle();
            let off = |s: &Sign| (s.start - middle).max(middle - s.end);
            let letter = |s: &&mut Sign| s.letters.contains(char::is_alphabetic);
            let nearest = signs.iter_mut().filter(letter);
            if let Some(s) = nearest.min_by(|a, b| off(a).total_cmp(&off(b))) {
                s.letters += &m.letters;
            }
        }
        mark_powers(&mut signs, self.size);
        let mut out: Vec<String> = vec![];
        let (mut end, mut wide) = (0., false);
        for s in signs {
            // Word prints the space after a word on top of its last letter. And some PDFs don't say
            // how wide a letter is.
            let space = s.letters.chars().all(char::is_whitespace);
            let apart = match space {
                true => s.middle() > end,
                false => wide && s.start > end + self.size * 0.1,
            };
            if apart && out.last().is_some_and(|l| l != " ") {
                out.push(" ".into());
            }
            if !space {
                (end, wide) = (s.end, s.end > s.start);
                out.push(s.letters);
            }
        }
        out
    }
}

/// "10^8" where a small 8 stands above the line. Without it that is another number. The marks go to
/// the signs next to them, so that they stay there when the line is turned around.
fn mark_powers(signs: &mut [Sign], size: f64) {
    let Some(line) = signs.iter().find(|s| s.size > size * 0.9).map(|s| s.down) else {
        return;
    };
    let is_raised = |s: &Sign| {
        s.size < size * 0.9
            && (0.12..0.8).contains(&((line - s.down) / size))
            && !s.letters.contains(from_right)
    };
    let mut at = 1;
    while at < signs.len() {
        let long = signs[at..].iter().take_while(|s| is_raised(s)).count();
        let on = signs[at - 1].letters.ends_with(|c: char| {
            c.is_ascii_alphanumeric() || c == ')' || matches!(c, '\u{370}'..='\u{3ff}')
        });
        let small: String = signs[at..at + long]
            .iter()
            .map(|s| s.letters.as_str())
            .collect();
        let says = small.trim().contains(|c: char| c.is_ascii_alphanumeric());
        // "1st" reads well without it.
        let word = small.starts_with(char::is_alphabetic)
            && signs[at - 1]
                .letters
                .ends_with(|c: char| c.is_ascii_digit());
        if on && says && !word && !is_raised(&signs[at - 1]) {
            let inside = small.trim().trim_matches(['+', '-', '−', '–']);
            let whole = inside.chars().all(char::is_alphanumeric);
            signs[at - 1].letters += if whole { "^" } else { "^(" };
            if !whole {
                signs[at + long - 1].letters.push(')');
            }
        }
        at += long.max(1);
    }
}

/// Is this a letter that is read from the right?
fn side(sign: &str) -> Option<bool> {
    sign.chars().find_map(|c| match bidi_class(c) {
        BidiClass::R | BidiClass::AL => Some(true),
        BidiClass::L => Some(false),
        _ => None,
    })
}

/// A line in the order in which it is read, from its signs in the order in which they are printed.
fn in_order(signs: &[String], from_the_right: bool, printed: bool) -> String {
    let sides: Vec<bool> = signs.iter().filter_map(|s| side(s)).collect();
    if !sides.contains(&true) {
        return signs.concat();
    }
    let from_the_right = match (sides.first(), sides.last()) {
        (Some(true), Some(true)) => true,
        // A foreign word on both ends, or a sentence in English.
        (Some(false), Some(false)) => sides.iter().filter(|s| **s).count() * 2 > sides.len(),
        // Like the rest of the page.
        _ => from_the_right,
    };
    // Going from reading order to print turns the parts around, and so does going back.
    let first = |s: &String| {
        let c = s.chars().next().unwrap_or(' ');
        if c.is_control() { ' ' } else { c }
    };
    let line: String = signs.iter().map(first).collect();
    let base = if from_the_right {
        Level::rtl()
    } else {
        Level::ltr()
    };
    let info = BidiInfo::new(&line, Some(base));
    let Some(whole) = info.paragraphs.first() else {
        return signs.concat();
    };
    let levels = info.reordered_levels_per_char(whole, whole.range.clone());
    let mut out = String::new();
    for i in BidiInfo::reorder_visual(&levels) {
        match signs[i].as_str() {
            s if printed && levels[i].is_rtl() => out.extend(s.chars().map(other_way)),
            s => out += s,
        }
    }
    out
}

/// Brackets look the other way in a line that is read from the right.
fn other_way(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_of_a_list_from_the_right_come_first() {
        let list = "الخلية\n\nالخلية •\nيسمح – بذلك –\n• Water\nWater •\n• الطاقة •\n";
        let wanted = "الخلية\n\n• الخلية\n– يسمح – بذلك\n• Water\nWater •\n• الطاقة •\n";
        assert_eq!(with_points_in_front(list), wanted);
        assert_eq!(with_spaces("\u{200c}", 0.25), " ");
        assert_eq!(with_spaces("\u{200c}", 0.0), "\u{200c}");
    }

    #[test]
    fn a_power_stays_above_the_line() {
        let print = |words: &[(&str, f64)]| {
            let letters = words
                .iter()
                .flat_map(|(w, up)| w.chars().map(move |c| (c, *up)));
            let sign = |(i, (c, up)): (usize, (char, f64))| Sign {
                letters: c.to_string(),
                start: i as f64 * 5.,
                end: i as f64 * 5. + 5.,
                down: -up,
                size: if up > 0. { 6. } else { 10. },
            };
            let signs = letters.enumerate().map(sign).collect();
            let line = Line {
                signs,
                down: 0.,
                size: 10.,
            };
            Page(vec![line]).text()
        };
        assert_eq!(
            print(&[("m 10", 0.), ("−3", 4.), (" = לכ", 0.)]),
            "כל = m 10^−3"
        );
        assert_eq!(
            print(&[("e", 0.), ("x+1", 4.), (" ,1", 0.), ("st", 4.)]),
            "e^(x+1) ,1st"
        );
    }

    #[test]
    fn only_the_lines_from_the_right_are_turned() {
        let text = "x = (a)/(b)\n\nםלוש\nend";
        let new = "a\nx = b\nשלום\nend";
        assert_eq!(
            turned_lines(text, new).unwrap(),
            "x = (a)/(b)\n\nשלום\nend\n"
        );
        assert_eq!(turned_lines(text, "אחר"), None);
    }

    /// Signs with their left and right edge.
    fn line(signs: &[(&str, f64, f64)]) -> String {
        let signs = signs.iter().map(|&(letters, start, end)| Sign {
            letters: letters.into(),
            start,
            end,
            down: 0.,
            size: 10.,
        });
        let line = Line {
            signs: signs.collect(),
            down: 0.,
            size: 10.,
        };
        Page(vec![line]).text()
    }

    #[test]
    fn goes_by_where_the_letters_are() {
        // Word prints a space on top of the last letter, and stands letters under others.
        let word = [
            (" ", 0.1, 3.),
            ("ם", 0., 6.5),
            ("י", 6.5, 9.2),
            ("מ", 9.2, 15.8),
            (" ", 15.8, 19.),
            ("ש", 19., 26.),
        ];
        assert_eq!(line(&word), "ש מים");
        assert_eq!(line(&[("ر", 0., 7.), ("ا", 2., 4.), ("د", 7., 12.)]), "درا");
        // No width in the file, and an accent on its own.
        let odd = [
            ("ي", 0., 7.),
            ("ﻮ", 7., 7.),
            ("ﻠ", 12., 15.),
            ("\u{64e}", 13., 13.),
        ];
        assert_eq!(line(&odd), "ﻠ\u{64e}ﻮي");
    }

    #[test]
    fn keeps_numbers_and_english_as_they_are() {
        let read = |print: &str, printed| {
            let signs: Vec<String> = print.chars().map(String::from).collect();
            in_order(&signs, true, printed)
        };
        assert_eq!(read(".(PTA) 15% -ב הלוע", true), "עולה ב- 15% (PTA).");
        assert_eq!(read(")רפסב(", false), "(בספר)");
        assert_eq!(read("Only English (here)", true), "Only English (here)");
    }

    #[test]
    fn knows_which_way_words_go() {
        assert!(order("המים של הים") > 0 && order("םימה לש םיה") < 0);
        assert!(order("الخلية") > 0 && order("ةيلخلا") < 0);
        assert_eq!(order("Water"), 0);
    }
}
