//! Letters with a hat, a bar or another sign on top: x̄, p̂ and θ̃. A page writes them with a sign of
//! Unicode or as `\bar{x}`, and people search for "x bar".

use super::GREEK;
use unicode_normalization::UnicodeNormalization;

/// The signs, their LaTeX commands, and what people call them.
const TOPS: [(&[char], &[&str], &str); 5] = [
    (&['\u{302}'], &["hat", "widehat"], "hat"),
    (&['\u{304}', '\u{305}'], &["bar", "overline"], "bar"),
    (&['\u{303}'], &["tilde", "widetilde"], "tilde"),
    (&['\u{307}'], &["dot"], "dot"),
    (&['\u{20d7}'], &["vec", "overrightarrow"], "vec"),
];

/// A letter and what is on top of it, by its place in `TOPS`.
pub type Topped = (char, usize);

/// The ones in a text, and where they stand.
fn all(text: &str) -> impl Iterator<Item = ((usize, usize), Topped)> {
    let mut before = ' ';
    text.char_indices().filter_map(move |(at, c)| {
        let last = std::mem::replace(&mut before, c);
        if c == '\\' {
            return command(text, at);
        }
        if c.is_ascii() && !c.is_ascii_alphabetic() {
            return None;
        }
        let mut signs = std::iter::once(c).nfd();
        let letter = signs.next().filter(|c| c.is_alphabetic())?;
        let mut rest = text[at + c.len_utf8()..].chars();
        let (sign, end) = match signs.next() {
            Some(sign) => (sign, at + c.len_utf8()),
            None => {
                let sign = rest.next().filter(|c| !c.is_ascii())?;
                (sign, at + c.len_utf8() + sign.len_utf8())
            }
        };
        let top = TOPS.iter().position(|(signs, ..)| signs.contains(&sign))?;
        // "Forêt" and "año" are words: there it is a letter like any other.
        let in_word = last.is_alphabetic() || rest.next().is_some_and(char::is_lowercase);
        let is_letter = [letter, sign].into_iter().nfc().count() == 1;
        (!(is_letter && in_word)).then_some(((at, end), (letter, top)))
    })
}

/// `\bar{x}`, `\hat p` or `\hat{\theta}`, which starts here.
fn command(text: &str, at: usize) -> Option<((usize, usize), Topped)> {
    let name = |text: &str| text.find(|c: char| !c.is_ascii_alphabetic());
    let rest = &text[at + 1..];
    let (command, inside) = rest.split_at(name(rest)?);
    let top = TOPS.iter().position(|(_, all, _)| all.contains(&command))?;
    let inside = inside.trim_start_matches(['{', ' ']);
    let from = text.len() - inside.len();
    if let Some(greek) = inside.strip_prefix('\\') {
        let greek = &greek[..name(greek).unwrap_or(greek.len())];
        let (_, signs) = GREEK
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(greek))?;
        let is_capital = greek.starts_with(|c: char| c.is_ascii_uppercase());
        let end = from + 1 + greek.len();
        return Some(((at, end), (signs[usize::from(is_capital)], top)));
    }
    let letter = inside.chars().next().filter(|c| c.is_alphabetic())?;
    // `\overline{AB}` is a line from A to B.
    let more = inside[letter.len_utf8()..].starts_with(|c: char| c.is_alphabetic());
    (!more).then_some(((at, from + letter.len_utf8()), (letter, top)))
}

/// The ones a search asks for, also in words.
pub fn asked(query: &str) -> Vec<Topped> {
    let mut out: Vec<Topped> = all(query).map(|(_, topped)| topped).collect();
    let words: Vec<&str> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let top = |word: &str| {
        TOPS.iter()
            .position(|(.., name)| name.eq_ignore_ascii_case(word))
    };
    for two in words.windows(2) {
        let greek = GREEK.iter().find(|(n, _)| n.eq_ignore_ascii_case(two[0]));
        let mut letters = two[0].chars();
        let letter = match (greek, letters.next(), letters.next()) {
            (Some((_, signs)), ..) => signs[0],
            // "A hat" is one to wear.
            (_, Some(c), None) if c.is_alphabetic() && !"aAI".contains(c) => c,
            _ => continue,
        };
        // `\bar{x}` has them the other way around.
        if !query.contains('\\') {
            out.extend(top(two[1]).map(|top| (letter, top)));
        }
    }
    // Statistics has names for these. "What" and "that" are words.
    for word in words {
        if let Some(letter) = word.chars().next().filter(|c| "xyp".contains(*c)) {
            out.extend(top(&word[1..]).filter(|top| *top < 2).map(|t| (letter, t)));
        }
    }
    out
}

/// Where it stands in the text of the page.
pub fn find(text: &str, topped: Topped) -> Option<(usize, usize)> {
    all(text).find(|(_, one)| *one == topped).map(|(at, _)| at)
}
