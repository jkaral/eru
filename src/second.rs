//! Two readers make different mistakes. Where eru's own reader wasn't sure of a word ("[?]") and the
//! note app hid its reading of the same handwriting in the file, the two are compared. If they
//! agree, the word is right. If they don't, the note app's word is the better guess: on three
//! real pages of prose it was right for 13 of 22 words, and one right word became wrong.

use std::collections::HashSet;
use std::ops::Range;

const MARK: &str = "[?]";
/// How many words on each side are compared, to find the same place in the other text.
const AROUND: usize = 3;
/// How many of those have to be the same.
const SAME: usize = 3;

/// A word and where it stands, without the signs around it.
struct Word {
    at: Range<usize>,
    key: String,
}

/// What `read` says, after a look at `rough` for the words it marked.
pub fn opinion(read: &str, rough: &str) -> String {
    let (ours, theirs) = (words(read), words(rough));
    let mut text = String::with_capacity(read.len());
    let mut from = 0;
    for (i, word) in ours.iter().enumerate() {
        let mark = word.at.end..word.at.end + MARK.len();
        if read.get(mark.clone()) != Some(MARK) {
            continue;
        }
        let Some(other) = same_place(&ours, i, &theirs).map(|j| &theirs[j]) else {
            continue;
        };
        let (own, other_word) = (&read[word.at.clone()], &rough[other.at.clone()]);
        if other.key == word.key {
            text.push_str(&read[from..mark.start]);
        } else if is_better(own, other_word) {
            text.push_str(&read[from..word.at.start]);
            text.push_str(other_word);
            text.push_str(MARK);
        } else {
            continue;
        }
        from = mark.end;
    }
    text + &read[from..]
}

/// What eru read on a page with a lot of typed text, and behind it what the file says that isn't in
/// there. The reading comes first, because it has each answer under its question. What is typed is
/// never lost, also when the reader misread it or stopped halfway. What the note app hid there is left
/// out where eru read the same handwriting.
pub fn with_typed(read: &str, own: &str, hidden: &str) -> String {
    let all = bare(read);
    let lines: Vec<String> = read.lines().map(bare).collect();
    let mut before = String::new();
    let mut is_there = |line: &str| {
        let bare = bare(line);
        // A short one could be anywhere, such as the number of a question.
        let there = if line.split_whitespace().count() < 3 {
            lines.contains(&bare) || (!before.is_empty() && all.contains(&(before.clone() + &bare)))
        } else {
            all.contains(&bare)
        };
        before = bare;
        there
    };
    let behind: Vec<String> = hidden.lines().map(bare).collect();
    let typed = bare(own);
    let by_hand = |l: &&str| !typed.contains(&bare(l));
    let by_hand: Vec<&str> = read.lines().filter(by_hand).collect();
    let is_read = |l: &str| behind.contains(&bare(l)) && by_hand.iter().any(|r| is_like(l, r));
    let missing = own
        .lines()
        .filter(|l| !l.trim().is_empty() && !is_there(l) && !is_read(l));
    let mut text = vec![read.trim_end()];
    text.extend(missing);
    text.join("\n")
}

/// The words that only the note app read on a page. Each of them once.
pub fn only_in(rough: &str, text: &str) -> String {
    let words = |t: &str| -> Vec<String> {
        t.split(|c: char| !c.is_alphabetic())
            .filter(|w| w.chars().count() > 3)
            .map(str::to_lowercase)
            .collect()
    };
    let mut known: HashSet<String> = words(text).into_iter().collect();
    let new = words(rough).into_iter().filter(|w| known.insert(w.clone()));
    new.collect::<Vec<_>>().join(" ")
}

/// Are these two readings of the same handwriting? Then they share many pairs of letters.
fn is_like(rough: &str, read: &str) -> bool {
    let pairs = |text: &str| {
        let letters: Vec<char> = bare(text).to_lowercase().chars().collect();
        letters.windows(2).map(|p| (p[0], p[1])).collect::<Vec<_>>()
    };
    let (rough, read) = (pairs(rough), pairs(read));
    let same = rough.iter().filter(|p| read.contains(p)).count();
    same * 5 >= rough.len() * 2 && !rough.is_empty()
}

/// Only what is written: no spaces, no signs for headings, lists and bold.
fn bare(text: &str) -> String {
    let line = |l: &str| {
        let l = l.trim_start();
        l.strip_prefix("- ")
            .unwrap_or(l)
            .trim_start_matches(|c: char| c.is_whitespace() || "*#>|•·".contains(c))
            .replace(MARK, "")
            .chars()
            .filter(|c| !c.is_whitespace() && !"*|`".contains(*c))
            .map(|c| match c {
                '’' | '‘' => '\'',
                '“' | '”' => '"',
                '–' => '-',
                c => c,
            })
            .collect::<String>()
    };
    text.lines().map(line).collect()
}

/// Can `other` stand where eru read `own`? Short words, and letters and numbers in a heap, are more
/// often misread than not.
fn is_better(own: &str, other: &str) -> bool {
    let digits = |w: &str| w.chars().all(|c| c.is_ascii_digit());
    if digits(own) || digits(other) {
        return digits(own) && digits(other) && own.len() == other.len() && own.len() > 1;
    }
    let mut letters = other.chars().filter(|c| !"'’-".contains(*c));
    letters.next().is_some_and(char::is_alphabetic)
        && letters.all(|c| c.is_alphabetic() && !c.is_uppercase())
        && other.chars().count() > 2
}

/// Where the words around number `i` of `ours` stand in `theirs`, if that is one place.
fn same_place(ours: &[Word], i: usize, theirs: &[Word]) -> Option<usize> {
    let count = |j: usize| {
        let same = |a: Option<usize>, b: Option<usize>| {
            let (a, b) = (ours.get(a?)?, theirs.get(b?)?);
            (a.key == b.key && !a.key.is_empty()).then_some(())
        };
        let before = |n| same(i.checked_sub(n), j.checked_sub(n)).is_some();
        let after = |n| same(Some(i + n), Some(j + n)).is_some();
        let next_to_it = before(1) || after(1);
        let all = (1..=AROUND).map(|n| usize::from(before(n)) + usize::from(after(n)));
        if next_to_it { all.sum() } else { 0 }
    };
    let mut best = (0, None);
    for j in 0..theirs.len() {
        let same = count(j);
        if same > best.0 {
            best = (same, Some(j));
        } else if same == best.0 {
            best.1 = None;
        }
    }
    best.1.filter(|_| best.0 >= SAME)
}

/// The words of a text, without formulas, tags and Markdown's own signs.
fn words(text: &str) -> Vec<Word> {
    let mut words = vec![];
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let rest = &text[i..];
        let line = rest.split('\n').next().unwrap_or(rest);
        if c == '<'
            && let Some(end) = line.find('>')
        {
            i += end + 1;
        } else if c == '$'
            && let Some(end) = line[1..].find('$')
        {
            // A formula keeps its place, and is like no word.
            words.push(Word {
                at: i..i,
                key: String::new(),
            });
            i += end + 2;
        } else if c.is_alphanumeric() {
            let mut end = i;
            let mut signs = rest.chars().peekable();
            while let Some(c) = signs.next() {
                let joins = "'’-".contains(c) && signs.peek().is_some_and(|n| n.is_alphanumeric());
                if !c.is_alphanumeric() && !joins {
                    break;
                }
                end += c.len_utf8();
            }
            let key = text[i..end]
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>();
            words.push(Word {
                at: i..end,
                key: key.to_lowercase(),
            });
            i = end;
        } else {
            i += c.len_utf8();
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_is_there_once_and_never_lost() {
        let own = "Cells\n• What bursts a red cell in\npure water?\n• Name the wall’s main sugar.\n7\nComment: ask again";
        let read = "# Cells\n\n- What bursts a red cell in pure water?\n\n*osmosis[?]*\n\n- Name the wall's main sugar.\n\n*cellulose, page 7*\n";
        assert_eq!(
            with_typed(read, own, ""),
            format!("{}\n7\nComment: ask again", read.trim_end()),
            "answers stay under their questions; a lone number and a comment are kept"
        );
        let halfway = "# Cells\n- What bursts a red cell in pure wafer?";
        assert_eq!(
            with_typed(halfway, own, ""),
            "# Cells\n- What bursts a red cell in pure wafer?\npure water?\n• Name the wall’s main sugar.\n7\nComment: ask again",
            "misread and never read"
        );
        let garbled = "osmasis\nbring lob coot";
        assert_eq!(
            with_typed(read, &format!("{own}\n{garbled}"), garbled),
            format!("{}\n7\nComment: ask again\nbring lob coot", read.trim_end()),
            "what eru read is there once, what it missed stays"
        );
        assert_eq!(
            with_typed("x = 4 + 1", "x = -4 + 1", ""),
            "x = 4 + 1\nx = -4 + 1"
        );
    }

    #[test]
    fn two_readers_know_more_than_one() {
        let rough =
            "Most birds never leave the island, and the Puffins lay 135 eggs by the sea oj in May";
        for (read, right) in [
            // The worst kind of mistake: it says the opposite.
            (
                "Most birds were[?] leave the island",
                "Most birds never[?] leave the island",
            ),
            (
                "and the **Puffins[?]** lay 130[?] eggs by the sea",
                "and the **Puffins** lay 135[?] eggs by the sea",
            ),
            // Nothing that helps: a short word, another place, no place.
            ("by the sea or[?] in May", "by the sea or[?] in May"),
            ("birds were[?] tired", "birds were[?] tired"),
            ("", ""),
        ] {
            assert_eq!(opinion(read, rough), right);
        }
        assert_eq!(opinion("no rough[?] text", ""), "no rough[?] text");
    }

    #[test]
    fn a_place_that_is_there_twice_says_nothing() {
        let rough = "we add the red acid to it, then we add the blue acid to it";
        let read = "we add the rod[?] acid to it";
        assert_eq!(opinion(read, rough), read);
    }

    #[test]
    fn formulas_and_tags_stay() {
        let read = "<td>so the force[?] is</td> $F[?] = ma$[?] and the mess[?] is constant";
        let rough = "so the force is F ma and the mass is constant";
        assert_eq!(
            opinion(read, rough),
            "<td>so the force is</td> $F[?] = ma$[?] and the mass[?] is constant"
        );
    }
}
