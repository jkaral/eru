//! Signs that Office keeps in its own way. Typing "-->" gives an arrow that is really the letter
//! "à" in the font Wingdings, a Greek letter can be an "a" in the font Symbol, and only its style
//! makes the 23 in 10²³ small.

use roxmltree::Node;

use super::{child, named, value};
use crate::pdftext::has_steps;

/// The text of a run, the way it looks.
pub fn text(node: Node) -> String {
    let text = node.text().unwrap_or_default();
    let run = node.parent().filter(|p| named(p, "r"));
    let Some(style) = run.and_then(|r| child(r, "rPr")) else {
        return text.to_string();
    };
    let text = match font(style) {
        Some((font, only_signs)) => in_font(text, font, only_signs),
        None => text.to_string(),
    };
    let is_first = |same: fn(Node) -> bool| same(style) && !run.is_some_and(|r| follows(r, same));
    if let Some(run) = run.filter(|_| is_raised(style)) {
        // Word cuts "n+1" in pieces when it checks the spelling.
        let (whole, is_last) = whole(run, is_raised);
        if !is_power(&whole) {
            return text;
        }
        let steps = has_steps(&whole);
        let open = match (is_first(is_raised), steps) {
            (true, true) => "^(",
            (true, false) => "^",
            _ => "",
        };
        return format!("{open}{text}{}", if steps && is_last { ")" } else { "" });
    }
    let Some(run) = run.filter(|_| is_lowered(style)) else {
        return text;
    };
    let next_to = |next: Option<Node>| next.filter(|n| named(n, "r")).map(written);
    let (whole, is_last) = whole(run, is_lowered);
    // What stands before all of it only matters in front.
    let is_first = is_first(is_lowered);
    let before = next_to(run.prev_sibling_element()).filter(|_| is_first);
    let on = before.unwrap_or_default();
    let index = is_index(&whole);
    if !index && !(is_first && is_base(&on, &whole)) {
        return text;
    }
    let one = whole.chars().all(char::is_alphanumeric);
    let steps = has_steps(&whole) || !one && !index;
    let after = next_to(run.next_sibling_element()).filter(|_| is_last && !steps);
    // "log_2 8" and "log_28" are two things.
    let close = after.is_some_and(|a| a.starts_with(char::is_alphanumeric));
    let open = match (is_first, steps) {
        (true, true) => "_(",
        (true, false) => "_",
        _ => "",
    };
    let end = match (is_last && steps, close) {
        (true, _) => ")",
        (_, true) => " ",
        _ => "",
    };
    format!("{open}{text}{end}")
}

/// Letters that stand above or below the line, between what is before and behind them.
pub fn raised(before: &str, letters: &str, behind: &str, up: bool) -> String {
    let steps = has_steps(letters);
    if up {
        return match (is_power(letters), steps) {
            (false, _) => letters.into(),
            (true, true) => format!("^({letters})"),
            (true, false) => format!("^{letters}"),
        };
    }
    let index = is_index(letters);
    if !index && !is_base(before, letters) {
        return letters.into();
    }
    if steps || !index && !letters.chars().all(char::is_alphanumeric) {
        return format!("_({letters})");
    }
    // "log_2 8" and "log_28" are two things.
    let close = behind.starts_with(char::is_alphanumeric);
    format!("_{letters}{}", if close { " " } else { "" })
}

/// The letters of a run, whatever they look like.
fn written(run: Node) -> String {
    let texts = run.children().filter(|n| named(n, "t"));
    texts.filter_map(|t| t.text()).collect()
}

/// Would these small letters below the line be read wrong without a "_"? "1010" in the binary
/// system is no 10102, and the logarithm of 8 with the base 2 is no "log28". "H2O" reads well.
pub fn is_base(before: &str, letters: &str) -> bool {
    const NAMES: [&str; 9] = [
        "lim", "log", "max", "min", "sup", "inf", "argmin", "argmax", "arg",
    ];
    let word = before
        .rsplit(|c: char| !c.is_ascii_alphabetic())
        .next()
        .unwrap_or_default();
    let number = letters.starts_with(|c: char| c.is_ascii_digit());
    NAMES.contains(&word) || number && before.ends_with(|c: char| c.is_ascii_digit())
}

/// Do these small letters below the line need a sign for it? "F_(n−1)" is another number than "Fn−1",
/// and the rate "k_−1" has nothing to do with k − 1.
pub fn is_index(letters: &str) -> bool {
    let letters = letters.trim_end();
    let short = letters.chars().count() <= 12 && !letters.contains(char::is_whitespace);
    let number = letters.trim_start_matches(['+', '-', '−', '–']);
    let signed = number.len() < letters.len() && number.starts_with(char::is_alphanumeric);
    // "H2(g)" is a gas.
    let state = ["(g)", "(l)", "(s)", "(aq)"]
        .iter()
        .any(|s| letters.ends_with(s));
    short && !state && !letters.starts_with('(') && (has_steps(letters) || signed)
}

/// Does this mean something else when it stands above the line? "1st" and "2e" read well without a
/// sign for it, "x^n" doesn't.
pub fn is_power(raised: &str) -> bool {
    raised.starts_with(|c: char| c.is_ascii_digit() || "+-−–".contains(c)) || is_variable(raised)
}

/// Do these small letters make a power, as in "2^n", "3^(x+1)" and "2^(log n)"? "1st", "2ième" and
/// "5e" read well without, and "45a" has a footnote.
pub fn is_variable(letters: &str) -> bool {
    let letters = letters.trim();
    // "e^iθ", and the derivative "f^(n)". "(1)" is a footnote.
    let greek = letters.contains(|c| matches!(c, 'α'..='ω'));
    if greek && letters.chars().count() <= 6 || matches!(letters, "(n)" | "(k)" | "(i)" | "(j)") {
        return true;
    }
    let word = letters.split(|c: char| !c.is_alphabetic()).next();
    word.is_some_and(|w| match w {
        "log" | "ln" => true,
        _ => matches!(w.len(), 1 | 2) && w.chars().all(|c| "ijkmnpxtNT".contains(c)),
    })
}

/// Word's "Insert symbol", as in `<w:sym w:font="Symbol" w:char="F061"/>`.
pub fn symbol(node: Node) -> Option<char> {
    let code = u32::from_str_radix(value(node, "char")?, 16).ok()?;
    let c = char::from_u32(code)?;
    match sign(c, value(node, "font")?) {
        Some(sign) => Some(sign),
        // Other fonts have ordinary letters there.
        None => Some(c).filter(|c| !is_private(*c)),
    }
}

/// The font of a run if it has signs in place of letters. PowerPoint also names it for the words
/// that were typed behind the sign, so there it counts only for signs that stand alone.
fn font<'a>(style: Node<'a, '_>) -> Option<(&'a str, bool)> {
    let known = |f: &&str| matches!(*f, "Symbol" | "Wingdings");
    if let Some(font) = child(style, "sym").and_then(|s| value(s, "typeface")) {
        return Some((font, true)).filter(|(f, _)| known(f));
    }
    let word = child(style, "rFonts").and_then(|f| value(f, "ascii"));
    let slide = || child(style, "latin").and_then(|f| value(f, "typeface"));
    word.or_else(slide).filter(known).map(|f| (f, false))
}

fn in_font(text: &str, font: &str, only_signs: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    let mut before = ' ';
    while let Some(c) = rest.next() {
        let alone = !before.is_alphanumeric() && !rest.peek().is_some_and(|c| c.is_alphanumeric());
        let is_sign = is_private(c) || !only_signs || (!c.is_ascii() && alone);
        out.push(sign(c, font).filter(|_| is_sign).unwrap_or(c));
        before = c;
    }
    out
}

/// The same for a PDF, which doesn't name the font. At the start of a line some of them are the dots
/// and squares of a list, in the middle of one the same code is a Greek letter.
pub fn in_pdf(c: char, starts_line: bool) -> Option<char> {
    if !is_private(c) {
        return None;
    }
    let listed = "lnoqruv\u{9f}\u{a7}\u{a8}\u{b7}\u{d8}";
    if starts_line && listed.chars().any(|l| l as u32 + 0xf000 == c as u32) {
        return Some('•');
    }
    sign(c, "Wingdings").or_else(|| sign(c, "Symbol"))
}

/// The same on a page with formulas from Word's old editor. All of its codes are from one font.
pub fn in_formula(c: char) -> Option<char> {
    sign(c, "Symbol")
}

/// A piece of a bracket that is as high as several lines. Such a bracket is printed as a top, a
/// bottom and what goes between. The top stands for all of it, and the others for nothing.
pub fn piece(c: char) -> Option<&'static str> {
    // Where the font for symbols has them, and where Adobe and Unicode do.
    let at = match c as u32 {
        n @ 0xf0e6..=0xf0ef => n - 0xf0e6,
        n @ 0xf0f3..=0xf0fe => n - 0xf0f3 + 13,
        n @ 0xf8eb..=0xf8f4 => n - 0xf8eb,
        n @ 0xf8f5..=0xf8fe => n - 0xf8f5 + 15,
        n @ 0x239b..=0x239d => n - 0x239b,
        n @ 0x239e..=0x23a0 => n - 0x239e + 16,
        n @ 0x23a1..=0x23a3 => n - 0x23a1 + 3,
        n @ 0x23a4..=0x23a6 => n - 0x23a4 + 19,
        n @ 0x23a7..=0x23aa => n - 0x23a7 + 6,
        n @ 0x23ab..=0x23ad => n - 0x23ab + 22,
        _ => return None,
    };
    let pieces = [
        "(", "", "", "[", "", "", "{", "", "", "", "", "", "", "∫", "", "", ")", "", "", "]", "",
        "", "}", "", "",
    ];
    pieces.get(at as usize).copied()
}

/// Where Office puts the letters of such a font.
pub fn is_private(c: char) -> bool {
    ('\u{f000}'..='\u{f0ff}').contains(&c)
}

/// What a letter looks like in one of these fonts.
fn sign(c: char, font: &str) -> Option<char> {
    let code = match c as u32 {
        n @ 0xf000..=0xf0ff => n - 0xf000,
        n if n < 0x100 => n,
        _ => return None,
    };
    let at = |signs: &str, from: u32| signs.chars().nth((code - from) as usize);
    match (font, code) {
        ("Symbol", 0x20..=0x7e) => at(
            " !∀#∃%&∍()*+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_\u{203e}αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼",
            0x20,
        ),
        ("Symbol", 0xa1..=0xbe) => at("ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯", 0xa1),
        ("Symbol", 0xc0..=0xd9) => at("ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧", 0xc0),
        ("Symbol", 0xda..=0xe5) => at("∨⇔⇐⇑⇒⇓◊〈®©™∑", 0xda),
        ("Symbol", 0xf1) => Some('〉'),
        ("Symbol", 0xf2) => Some('∫'),
        ("Wingdings", 0x4a) => Some('☺'),
        ("Wingdings", 0x4c) => Some('☹'),
        ("Wingdings", 0xdf | 0xe7) => Some('←'),
        ("Wingdings", 0xe0 | 0xe8) => Some('→'),
        ("Wingdings", 0xe1 | 0xe9) => Some('↑'),
        ("Wingdings", 0xe2 | 0xea) => Some('↓'),
        ("Wingdings", 0xef) => Some('⇐'),
        ("Wingdings", 0xf0) => Some('⇒'),
        ("Wingdings", 0xf3) => Some('⇔'),
        ("Wingdings", 0xfb) => Some('✗'),
        ("Wingdings", 0xfc) => Some('✓'),
        _ => None,
    }
}

fn is_raised(style: Node) -> bool {
    let word = child(style, "vertAlign").and_then(|v| value(v, "val")) == Some("superscript");
    let slide = value(style, "baseline").is_some_and(|b| b.parse().is_ok_and(|b: i32| b > 0));
    word || slide || moved(style) > 3
}

fn is_lowered(style: Node) -> bool {
    let word = child(style, "vertAlign").and_then(|v| value(v, "val")) == Some("subscript");
    let slide = value(style, "baseline").is_some_and(|b| b.parse().is_ok_and(|b: i32| b < 0));
    word || slide || moved(style) < 0
}

/// Some programs move the text up or down instead, by half points.
fn moved(style: Node) -> i32 {
    let by = child(style, "position").and_then(|p| value(p, "val")?.parse().ok());
    by.unwrap_or_default()
}

/// All the small text that this run is a part of, and whether it ends here.
fn whole<'a, 'b>(run: Node<'a, 'b>, same: fn(Node) -> bool) -> (String, bool) {
    let mut first = run;
    while follows(first, same)
        && let Some(before) = first.prev_sibling_element()
    {
        first = before;
    }
    let next = |r: &Node<'a, 'b>| {
        let next = r.next_sibling_element().filter(|n| named(n, "r"))?;
        child(next, "rPr").is_some_and(same).then_some(next)
    };
    let all: Vec<Node> = std::iter::successors(Some(first), next).collect();
    (
        all.iter().copied().map(written).collect(),
        all.last() == Some(&run),
    )
}

/// Does this run go on with the small text of the one before?
fn follows(run: Node, same: fn(Node) -> bool) -> bool {
    run.prev_sibling_element()
        .filter(|before| named(before, "r"))
        .and_then(|before| child(before, "rPr"))
        .is_some_and(same)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_look_the_way_they_do_in_their_font() {
        for (letter, font, looks) in [
            ('a', "Symbol", Some('α')),
            ('\u{f06d}', "Symbol", Some('μ')),
            ('D', "Symbol", Some('Δ')),
            ('\u{f0ae}', "Symbol", Some('→')),
            ('\u{f0b3}', "Symbol", Some('≥')),
            ('\u{f0b9}', "Symbol", Some('≠')),
            ('\u{f0ce}', "Symbol", Some('∈')),
            ('\u{f0d6}', "Symbol", Some('√')),
            ('\u{f0de}', "Symbol", Some('⇒')),
            ('\u{f0e5}', "Symbol", Some('∑')),
            ('à', "Wingdings", Some('→')),
            ('x', "Arial", None),
        ] {
            assert_eq!(sign(letter, font), looks, "{letter:?} in {font}");
        }
    }
}
