//! Arabic and Hebrew stick "the", "and", "in" and "to" to the front of a word, and leave out most
//! vowels. "الخلية" and "وللخلية" both say "خلية" (cell), and so does "خَلِيَّة".

use unicode_normalization::char::is_combining_mark;

/// The words in a question, without what is stuck to them.
pub fn words(query: &str) -> impl Iterator<Item = String> {
    all(query).map(|(from, to)| {
        let word = bare(&query[from..to]);
        let rest = ["ال", "ה"].iter().find_map(|the| word.strip_prefix(the));
        match rest {
            // "هل" is a word of its own, and "אור" doesn't begin with "the".
            Some(rest) if rest.chars().count() > 2 => rest.into(),
            _ => word,
        }
    })
}

/// Where the word stands in a text.
pub fn find(text: &str, word: &str) -> Option<(usize, usize)> {
    all(text).find(|&(from, to)| {
        let whole = bare(&text[from..to]);
        // Two letters are the start of too many words.
        let short = word.chars().count() < 3;
        whole
            .match_indices(word)
            .any(|(at, _)| is_stuck(&whole[..at]) && (!short || at + word.len() == whole.len()))
    })
}

/// Can this stand in front of a word?
fn is_stuck(front: &str) -> bool {
    let hebrew = front.chars().count() <= 3 && front.chars().all(|c| "ומשהכלב".contains(c));
    let rest = front.trim_start_matches(['و', 'ف']);
    let one = front.chars().count() - rest.chars().count() <= 1;
    let arabic = ["", "ال", "ب", "بال", "ك", "كال", "ل", "لل"].contains(&rest);
    hebrew || (one && arabic)
}

/// All words in these scripts, with their vowels.
fn all(text: &str) -> impl Iterator<Item = (usize, usize)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let from = at + text[at..].find(letter)?;
        let long = text[from..].find(|c| !letter(c) && !is_combining_mark(c));
        at = long.map_or(text.len(), |l| from + l);
        Some((from, at))
    })
}

/// Hebrew, Arabic, Persian and Urdu.
fn letter(c: char) -> bool {
    matches!(c, '\u{5d0}'..='\u{5f2}' | '\u{620}'..='\u{6ff}' | '\u{750}'..='\u{77f}')
        && c.is_alphabetic()
}

/// Without vowels, and with one way to write the letters that people write in several.
fn bare(word: &str) -> String {
    let one = |c| match c {
        'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
        'ى' | 'ی' => 'ي',
        'ک' => 'ك',
        'ة' => 'ه',
        c => c,
    };
    let kept = |c: &char| !is_combining_mark(*c) && *c != 'ـ';
    word.chars().filter(kept).map(one).collect()
}
