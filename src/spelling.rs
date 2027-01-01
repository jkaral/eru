//! Words in a search that are on no page: typed wrong, or written right and misread by eru.
//! The search then also looks for the words in the notes that are spelled almost the same, and
//! "nonlinear" finds "non-linear".

mod families;
mod plurals;
mod verbs;

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::params;
use unicode_normalization::UnicodeNormalization;

use crate::db::{Db, is_common};
use crate::finding::{AT_ONCE, on_cores};

/// Shorter words have too many others that differ by one letter.
const SHORTEST: usize = 5;
/// The beginning of a word says enough from this length on: "bio", "chem".
const BEGINS: usize = 3;
/// How many words to try that begin like that.
const BEGUN: usize = 5;
/// From this length on, two letters may be wrong.
const LONG: usize = 8;
/// How many words to try for one that isn't in the notes.
const TRIES: usize = 3;
/// A search has a few words. AI apps sometimes send whole paragraphs, and those find pages anyway.
const MOST: usize = 12;
/// Words that change more than their ending. Each search for one also looks for the other.
const FORMS: &[(&str, &str)] = &[
    ("nucleus", "nuclei"),
    ("matrix", "matrices"),
    ("vertex", "vertices"),
    ("index", "indices"),
    ("axis", "axes"),
    ("radius", "radii"),
    ("vortex", "vortices"),
    ("appendix", "appendices"),
    ("focus", "foci"),
    ("fungus", "fungi"),
    ("maximum", "maxima"),
    ("minimum", "minima"),
    ("quantum", "quanta"),
    ("genus", "genera"),
    ("stratum", "strata"),
    ("medium", "media"),
    ("ovum", "ova"),
    ("locus", "loci"),
    ("cortex", "cortices"),
    ("helix", "helices"),
    ("apex", "apices"),
    ("corpus", "corpora"),
    ("mouse", "mice"),
    ("tooth", "teeth"),
    ("foot", "feet"),
    ("leaf", "leaves"),
    ("sulphur", "sulfur"),
    ("oestrogen", "estrogen"),
    ("oedema", "edema"),
    ("oesophagus", "esophagus"),
    ("grey", "gray"),
    ("colour", "color"),
    ("haemoglobin", "hemoglobin"),
    ("anaemia", "anemia"),
    ("foetus", "fetus"),
    ("tumour", "tumor"),
    ("fibre", "fiber"),
    ("litre", "liter"),
    ("metre", "meter"),
    ("aluminium", "aluminum"),
    ("caesium", "cesium"),
    ("sulphate", "sulfate"),
    ("criterion", "criteria"),
    ("phenomenon", "phenomena"),
    ("bacterium", "bacteria"),
    ("mitochondrion", "mitochondria"),
    ("hypothesis", "hypotheses"),
    ("diagnosis", "diagnoses"),
    ("stimulus", "stimuli"),
    ("bacillus", "bacilli"),
    ("leukaemia", "leukemia"),
    ("behaviour", "behavior"),
    ("centre", "center"),
    ("analyse", "analyze"),
    ("catalyse", "catalyze"),
    ("faeces", "feces"),
    ("ww1", "wwi"),
    ("ww2", "wwii"),
    ("half", "halves"),
    ("life", "lives"),
    ("wolf", "wolves"),
    ("knife", "knives"),
    ("shelf", "shelves"),
    ("self", "selves"),
    ("child", "children"),
    ("man", "men"),
    ("die", "dice"),
    ("quiz", "quizzes"),
    ("taxon", "taxa"),
    ("ganglion", "ganglia"),
    ("automaton", "automata"),
    ("polyhedron", "polyhedra"),
    ("stoma", "stomata"),
    ("schema", "schemata"),
    ("disc", "disk"),
    ("programme", "program"),
    ("tyre", "tire"),
    ("mould", "mold"),
    ("plough", "plow"),
    ("aetiology", "etiology"),
    ("adrenaline", "epinephrine"),
    ("noradrenaline", "norepinephrine"),
    ("goose", "geese"),
    ("ox", "oxen"),
    ("thief", "thieves"),
    ("loaf", "loaves"),
    ("calf", "calves"),
    ("hoof", "hooves"),
    ("louse", "lice"),
    ("draught", "draft"),
    ("cosy", "cozy"),
];

struct Missing {
    word: Vec<char>,
    /// How many letters may be different.
    allowed: usize,
    /// Same word with accents removed, so a hyphen or an apostrophe can be put back.
    plain: String,
}

/// What was found on the pages for the words of a search that are on none of them.
struct Seen {
    /// For every missing word: the words like it, with how many letters differ and how often
    /// they are written.
    close: Vec<HashMap<Vec<char>, (usize, usize)>>,
    /// The words that begin like it, for someone who hasn't typed all of it.
    begun: Vec<HashMap<Vec<char>, usize>>,
    halves: Vec<Option<(String, String)>>,
    number_halves: Vec<Option<(String, String)>>,
}

impl Seen {
    fn new(missing: usize, numbers: usize) -> Self {
        Seen {
            close: vec![HashMap::new(); missing],
            begun: vec![HashMap::new(); missing],
            halves: vec![None; missing],
            number_halves: vec![None; numbers],
        }
    }

    fn look(&mut self, text: &str, missing: &[Missing], numbers: &[String]) {
        // Most pages have neither, and every page is looked at.
        if has_join(text) {
            for (first, second) in hyphened(text) {
                let mut joined = crate::finding::plain(first);
                joined.push_str(&crate::finding::plain(second));
                let words = missing.iter().map(|m| &m.plain).zip(&mut self.halves);
                let numbers = numbers.iter().zip(&mut self.number_halves);
                for (want, halves) in words.chain(numbers) {
                    if halves.is_none() && joined == *want {
                        *halves = Some((first.into(), second.into()));
                    }
                }
            }
        }
        if missing.is_empty() {
            return;
        }
        for word in words(text) {
            let found = self.close.iter_mut().zip(&mut self.begun);
            for (m, (close, begun)) in missing.iter().zip(found) {
                if begins(&m.word, word) {
                    *begun.entry(lower(word)).or_default() += 1;
                }
                if !could_be(m, word) {
                    continue;
                }
                let letters = lower(word);
                if let Some((_, times)) = close.get_mut(&letters) {
                    *times += 1;
                } else {
                    let wrong = different(&m.word, &letters);
                    if wrong <= m.allowed {
                        close.insert(letters, (wrong, 1));
                    }
                }
            }
        }
    }

    /// What was found on pages after these.
    fn add(&mut self, after: Seen) {
        for (all, more) in self.close.iter_mut().zip(after.close) {
            for (word, (wrong, times)) in more {
                all.entry(word).or_insert((wrong, 0)).1 += times;
            }
        }
        for (all, more) in self.begun.iter_mut().zip(after.begun) {
            for (word, times) in more {
                *all.entry(word).or_default() += times;
            }
        }
        for (first, later) in self.halves.iter_mut().zip(after.halves) {
            *first = first.take().or(later);
        }
        for (first, later) in self.number_halves.iter_mut().zip(after.number_halves) {
            *first = first.take().or(later);
        }
    }
}

impl Db {
    /// The search, followed by words from the notes for those that are on no page.
    pub fn with_close_words(&self, query: &str) -> Result<String> {
        let mut out = query.to_string();
        for (first, second) in hyphened(query).take(MOST) {
            let whole = format!("{first}{second}");
            if whole.chars().count() >= SHORTEST && self.is_written(&whole)? {
                out.push(' ');
                out += &whole;
            }
        }
        // "Wave length" and "wavelength", "my function" and "myFunction".
        for (first, second) in side_by_side(query).take(MOST) {
            let whole = format!("{first}{second}");
            // Of the words with one letter in front, only "x ray" and "e mail".
            let letter = ["x", "e"].iter().any(|l| first.eq_ignore_ascii_case(l));
            let long = letter && second.chars().count() >= 3
                || first.chars().count() >= 2 && whole.chars().count() >= SHORTEST;
            if long && self.is_written(&whole)? {
                out.push(' ');
                out += &whole;
            }
        }
        // "Get user name" and "getUserName".
        let all: Vec<&str> = query.split_whitespace().take(MOST).collect();
        for three in all.windows(3) {
            let whole = three.concat();
            let plain = whole.chars().all(char::is_alphabetic) && whole.chars().count() >= LONG;
            if plain && self.is_written(&whole)? {
                out.push(' ');
                out += &whole;
            }
        }
        // "myFunction" can be "my_function" in the note.
        for word in words(query).take(MOST) {
            let parts = humps(word);
            if parts.contains(' ') && !self.is_written(word)? && self.is_written(&parts)? {
                out.push(' ');
                out += &parts;
            }
        }
        // "Lecture5" and "lecture 5", "BIO110" and "BIO 110", "sin30" and "sin 30°".
        for other in numbered(query).take(MOST) {
            if self.is_written(&other)? {
                out.push(' ');
                out += &other;
            }
        }
        for word in words(query).take(MOST) {
            if let Some(other) = other_form(word)
                && !words(&out).any(|w| w.eq_ignore_ascii_case(other))
            {
                out.push(' ');
                out.push_str(other);
            }
        }
        for word in words(query).filter(|w| !is_common(w)).take(MOST) {
            for other in verbs::forms(&word.to_lowercase()) {
                if !words(&out).any(|w| w.eq_ignore_ascii_case(other)) && self.is_written(other)? {
                    out.push(' ');
                    out += other;
                }
            }
        }
        for word in words(query).filter(|w| !is_common(w)).take(MOST) {
            for other in spellings(&word.to_lowercase()) {
                if !words(&out).any(|w| w.eq_ignore_ascii_case(&other))
                    && self.is_written(&other)?
                {
                    out.push(' ');
                    out += &other;
                }
            }
        }
        for (signs, forms) in plurals::LANGUAGES {
            let mut is_used = false;
            for sign in signs {
                is_used = is_used || self.is_written(sign)?;
            }
            if !is_used {
                continue;
            }
            for word in words(query).filter(|w| !is_common(w)).take(MOST) {
                for other in forms(&crate::finding::plain(word)) {
                    if !words(&out).any(|w| w.eq_ignore_ascii_case(&other))
                        && self.is_written(&other)?
                    {
                        out.push(' ');
                        out += &other;
                    }
                }
            }
        }
        // "Lec 5" for "Lecture 5" in the name of a notebook.
        for word in self.words_for_places(query)?.iter().take(MOST) {
            out.push(' ');
            out += word;
        }
        // "Evolve" for "evolution", when the word itself is nowhere.
        let mut related: Vec<&str> = vec![];
        for word in words(query).filter(|w| !is_common(w)).take(MOST) {
            let family = self.family_of(word)?;
            if !family.is_empty() && !self.is_written(word)? {
                related.push(word);
                for other in family {
                    out.push(' ');
                    out += &other;
                }
            }
        }
        let mut missing: Vec<Missing> = vec![];
        // A digit stays a digit: only a hyphen or an apostrophe may be put back, and only for
        // three signs or more. "h2" is left alone, and "covid19" is not "covid-20".
        let mut numbers: Vec<String> = vec![];
        for word in words(query).take(MOST) {
            let letters = lower(word);
            if letters.iter().any(|c| c.is_ascii_digit()) {
                let plain = crate::finding::plain(word);
                if letters.len() >= 3
                    && !numbers.iter().any(|n| n == &plain)
                    && !self.is_written(word)?
                {
                    numbers.push(plain);
                }
                continue;
            }
            // "How" is not the beginning of "however".
            let common = letters.len() < SHORTEST && is_common(word);
            if letters.len() >= BEGINS
                && !common
                && letters.iter().all(|c| c.is_alphabetic())
                && !missing.iter().any(|m| m.word == letters)
                && !related.contains(&word)
                && !self.is_written(word)?
            {
                let allowed = match letters.len() {
                    ..SHORTEST => 0,
                    SHORTEST..LONG => 1,
                    _ => 2,
                };
                missing.push(Missing {
                    word: letters,
                    allowed,
                    plain: crate::finding::plain(word),
                });
            }
        }
        if missing.is_empty() && numbers.is_empty() {
            return Ok(out);
        }
        let mut seen = Seen::new(missing.len(), numbers.len());
        let mut pages = self.conn.prepare("SELECT text FROM pages")?;
        let mut rows = pages.query([])?;
        loop {
            let mut texts: Vec<String> = vec![];
            while texts.len() < AT_ONCE
                && let Some(row) = rows.next()?
            {
                texts.push(row.get(0)?);
            }
            let parts = on_cores(&texts, |part| {
                let mut seen = Seen::new(missing.len(), numbers.len());
                part.iter()
                    .for_each(|text| seen.look(text, &missing, &numbers));
                seen
            });
            parts.into_iter().for_each(|part| seen.add(part));
            if texts.len() < AT_ONCE {
                break;
            }
        }
        let Seen {
            close,
            begun,
            halves,
            number_halves,
        } = seen;
        for ((close, begun), halves) in close.into_iter().zip(begun).zip(halves) {
            if let Some((first, second)) = halves {
                out += &format!(" {first} {second}");
                continue;
            }
            if !begun.is_empty() {
                let begun = begun.into_iter().map(|(word, times)| (times, word));
                push_most(&mut out, begun.collect(), BEGUN);
                continue;
            }
            let Some(least) = close.values().map(|(wrong, _)| *wrong).min() else {
                continue;
            };
            let best = close
                .into_iter()
                .filter(|(_, (wrong, _))| *wrong == least)
                .map(|(word, (_, times))| (times, word));
            push_most(&mut out, best.collect(), TRIES);
        }
        for (first, second) in number_halves.into_iter().flatten() {
            out += &format!(" {first} {second}");
        }
        Ok(out)
    }

    /// The words of a search with others of their family that are in the notes, when it has any.
    /// Pages with those come after the ones with the words themselves.
    pub fn with_families(&self, query: &str) -> Result<Option<String>> {
        let mut out = query.to_string();
        for word in words(query).filter(|w| !is_common(w)).take(MOST) {
            for other in self.family_of(word)? {
                out.push(' ');
                out += &other;
            }
        }
        Ok((out != query).then_some(out))
    }

    fn family_of(&self, word: &str) -> Result<Vec<String>> {
        let mut out = families::relatives(&word.to_lowercase());
        let mut problem = None;
        out.retain(|w| {
            self.is_written(w)
                .unwrap_or_else(|e| problem.replace(e).is_some())
        });
        problem.map_or(Ok(out), Err)
    }

    /// Is this word, or another form of it, on any page?
    fn is_written(&self, word: &str) -> Result<bool> {
        Ok(self
            .conn
            .prepare_cached("SELECT 1 FROM pages_fts WHERE pages_fts MATCH ?1 LIMIT 1")?
            .exists(params![format!("\"{word}\"")])?)
    }
}

/// Add the words that are written most often.
fn push_most(out: &mut String, mut words: Vec<(usize, Vec<char>)>, most: usize) {
    words.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (_, word) in words.into_iter().take(most) {
        out.push(' ');
        out.extend(word);
    }
}

/// Is this the beginning of the word? With one more letter it is another word: "WWII". Accents don't
/// count: the plural of "Haus" is "Häuser".
fn begins(start: &[char], word: &str) -> bool {
    let bare = |c: char| match c {
        c if c.is_ascii() => c.to_ascii_lowercase(),
        c => c.to_lowercase().nfd().next().unwrap_or(c),
    };
    let mut letters = word.chars().map(bare);
    start.iter().all(|c| letters.next() == Some(bare(*c))) && letters.nth(1).is_some()
}

/// The other listed form of this word, when it has one.
fn other_form(word: &str) -> Option<&'static str> {
    let word: String = word.chars().flat_map(char::to_lowercase).collect();
    FORMS.iter().find_map(|(one, other)| {
        if word == *one {
            Some(*other)
        } else if word == *other {
            Some(*one)
        } else {
            None
        }
    })
}

/// Other ways to spell a word: "organisation" and "organization", "Straße" and "Strasse", "œuvre"
/// and "oeuvre". Most of them are no words, so only what is in the notes counts.
fn spellings(word: &str) -> Vec<String> {
    /// The end of a word in Britain, and in America.
    const ENDS: [(&str, &str); 13] = [
        ("ise", "ize"),
        ("ised", "ized"),
        ("ises", "izes"),
        ("ising", "izing"),
        ("isation", "ization"),
        ("isations", "izations"),
        ("yse", "yze"),
        ("ysed", "yzed"),
        ("ysing", "yzing"),
        ("our", "or"),
        ("ours", "ors"),
        ("ogue", "og"),
        ("ogues", "ogs"),
    ];
    /// One of something and more of it: a virus, a spectrum, a torus, a simplex. The search takes
    /// the "s" off every word, so "viruses" is no other form of "virus" to it.
    const MORE: [(&str, &str); 9] = [
        ("s", "ses"),
        // French, Spanish and Portuguese: animaux, luces, funções, animais.
        ("al", "aux"),
        ("z", "ces"),
        ("ão", "ões"),
        ("al", "ais"),
        ("um", "a"),
        ("us", "i"),
        ("ex", "ices"),
        ("ix", "ices"),
    ];
    /// One sign, and the letters people type when it isn't on their keyboard.
    const SIGNS: [(char, &str); 6] = [
        ('ß', "ss"),
        ('œ', "oe"),
        ('æ', "ae"),
        ('ä', "ae"),
        ('ö', "oe"),
        ('ü', "ue"),
    ];
    /// Letters with a line or without a dot, which count as others than the plain ones.
    const LINED: [(char, &str); 7] = [
        ('ø', "o"),
        ('ø', "oe"),
        ('ł', "l"),
        ('đ', "d"),
        ('ı', "i"),
        // Most Russians write it as the plain one.
        ('ё', "е"),
        // The same Greek letter, at the end of a word.
        ('ς', "σ"),
    ];
    let mut out: Vec<String> = vec![];
    for (sign, letters) in LINED {
        let lined = sign.to_string();
        // Every place, or only the first: "Łukasiewicz", "Bjørn Olsen".
        for other in [
            word.replace(sign, letters),
            word.replace(letters, &lined),
            word.replacen(letters, &lined, 1),
        ] {
            if other != word && !out.contains(&other) {
                out.push(other);
            }
        }
    }
    // "Four" and "for" are two words.
    if word.chars().count() >= SHORTEST {
        // "Photosynthese" and "Fotosynthese" are both right in German.
        out.extend([word.replace("ph", "f"), word.replacen('f', "ph", 1)]);
        for (one, other) in ENDS {
            for (from, to) in [(one, other), (other, one)] {
                out.extend(word.strip_suffix(from).map(|w| format!("{w}{to}")));
            }
        }
    }
    // "Mitotic" and "mitosis", "diagnostic" and "diagnosis". A critic is no crisis, a
    // hypothetical case no hypothesis, and genetics has nothing to do with Genesis.
    for (from, to) in [
        ("tic", "sis"),
        ("sis", "tic"),
        ("stic", "sis"),
        ("sis", "stic"),
    ] {
        let start = word.strip_suffix(from);
        let start = start.filter(|w| w.chars().count() >= 4 && !["gene", "hypothe"].contains(w));
        out.extend(start.map(|w| format!("{w}{to}")));
    }
    for (one, more) in MORE {
        for (from, to) in [(one, more), (more, one)] {
            let other = word.strip_suffix(from).map(|w| format!("{w}{to}"));
            // "Uses" is not more than one "us".
            out.extend(other.filter(|o| o.len() >= 3 && !o.ends_with("sses")));
        }
    }
    let typed = SIGNS.iter().fold(word.to_string(), |w, (sign, letters)| {
        w.replace(*sign, letters)
    });
    if typed != word {
        out.push(typed);
    }
    for (sign, letters) in SIGNS {
        // No word ends in "ü", and "value" would find itself again.
        if word.contains(letters) && (letters == "ss" || !word.ends_with(letters)) {
            out.push(word.replace(letters, &sign.to_string()));
        }
    }
    out
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

fn is_join(c: char) -> bool {
    matches!(
        c,
        '-' | '.' | '_' | '/' | '\u{ad}' | '\u{2010}' | '\u{2011}' | '\'' | '\u{2019}'
    )
}

/// A hyphen, an apostrophe or the point of "node.js", which can be ignored when both halves are one
/// word.
fn has_join(text: &str) -> bool {
    text.contains(is_join)
}

/// Words with a hyphen or an apostrophe in them, also when the second half is on the next line.
fn hyphened(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.char_indices()
        .filter(|(_, c)| is_join(*c))
        .filter_map(|(at, c)| {
            let after = &text[at + c.len_utf8()..];
            let after = after.trim_start_matches('\r');
            let after = after.strip_prefix('\n').unwrap_or(after);
            let first = text[..at].rsplit(|c: char| !c.is_alphanumeric()).next()?;
            let second = after.split(|c: char| !c.is_alphanumeric()).next()?;
            // "3.5" isn't 35.
            let letters =
                first.ends_with(char::is_alphabetic) && second.starts_with(char::is_alphabetic);
            let whole = letters || !matches!(c, '.' | '_' | '/');
            (whole && !first.is_empty() && !second.is_empty()).then_some((first, second))
        })
}

/// "my Function" for "myFunction".
fn humps(word: &str) -> String {
    let mut out = String::new();
    for c in word.chars() {
        if c.is_uppercase() && out.ends_with(char::is_lowercase) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Words with nothing but a space between them.
fn side_by_side(text: &str) -> impl Iterator<Item = (&str, &str)> {
    let is_word = |w: &str| !w.is_empty() && w.chars().all(char::is_alphabetic);
    let after = text.split_whitespace().skip(1);
    text.split_whitespace()
        .zip(after)
        .filter(move |(first, second)| is_word(first) && is_word(second))
}

/// The other way to write each word with a number behind it: with a space, or without one.
fn numbered(text: &str) -> impl Iterator<Item = String> {
    /// "CO2" and "O2" are formulas, so of the short words only these count.
    const SHORT: [&str; 6] = ["ln", "ph", "ex", "ch", "eq", "pg"];
    let is_name = |w: &str| {
        w.chars().all(char::is_alphabetic)
            && (w.chars().count() >= 3 || SHORT.iter().any(|s| w.eq_ignore_ascii_case(s)))
    };
    let apart = words(text).filter_map(move |word| {
        let (name, number) = word.split_at(word.find(|c: char| c.is_ascii_digit())?);
        is_name(name).then(|| format!("{name} {number}"))
    });
    let is_number = |w: &str| w.starts_with(|c: char| c.is_ascii_digit());
    let together = words(text)
        .zip(words(text).skip(1))
        .filter(move |(name, number)| is_name(name) && is_number(number))
        .map(|(name, number)| format!("{name}{number}"));
    apart.chain(together)
}

fn lower(word: &str) -> Vec<char> {
    word.chars().flat_map(char::to_lowercase).collect()
}

/// A quick look before counting: hardly anyone gets the first letter wrong, and asking for it
/// keeps "better" from finding "letter".
fn could_be(missing: &Missing, word: &str) -> bool {
    let first = word.chars().next().and_then(|c| c.to_lowercase().next());
    first == missing.word.first().copied()
        && word.chars().count().abs_diff(missing.word.len()) <= missing.allowed
}

/// Are these one word, one of them spelled wrong?
pub fn could_be_typo(one: &str, other: &str) -> bool {
    let (a, b) = (lower(one), lower(other));
    let long = a.len().min(b.len());
    let most = if long < SHORTEST {
        0
    } else if long < LONG {
        1
    } else {
        2
    };
    a.first() == b.first() && a.len().abs_diff(b.len()) <= most && different(&a, &b) <= most
}

/// How many letters are wrong, missing, extra or swapped with the one next to them.
fn different(a: &[char], b: &[char]) -> usize {
    let mut before: Vec<usize> = vec![];
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut now = vec![i];
        for j in 1..=b.len() {
            let wrong = usize::from(a[i - 1] != b[j - 1]);
            let mut least = (last[j] + 1).min(now[j - 1] + 1).min(last[j - 1] + wrong);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(before[j - 2] + 1);
            }
            now.push(least);
        }
        before = std::mem::replace(&mut last, now);
    }
    last[b.len()]
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn notes(pages: &[&str]) -> Db {
        let db = Db::open(Path::new(":memory:")).unwrap();
        for (i, text) in pages.iter().enumerate() {
            let input = crate::db::PageInput {
                notebook: "Notes",
                source_path: "/notes/Notes.md",
                page: i as i64 + 1,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&input, chrono::Utc::now()).unwrap();
        }
        db
    }

    #[test]
    fn small_words_of_a_question_stay_out() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        let page = crate::db::PageInput {
            notebook: "a",
            source_path: "a",
            page: 1,
            text: "What is chunking? They are done, it was given. Exam tip",
            image_path: None,
            flagged: false,
            handwritten: false,
            fingerprint: "",
        };
        db.upsert_page(&page, chrono::Utc::now()).unwrap();
        for query in ["when is my exam", "what was the exam", "how do i do this"] {
            assert_eq!(db.with_close_words(query).unwrap(), query);
        }
    }

    #[test]
    fn counts_wrong_letters() {
        let n = |a, b| different(&lower(a), &lower(b));
        assert_eq!(n("photosynthesis", "photosynthesis"), 0);
        assert_eq!(n("photosinthesis", "Photosynthesis"), 1);
        assert_eq!(n("acceleratoin", "acceleration"), 1);
        assert_eq!(n("mitocondira", "mitochondria"), 2);
        assert_eq!(n("", "abc"), 3);
    }

    #[test]
    fn looks_for_the_word_that_was_meant() {
        let db = notes(&["Acceleration is a change of velocity", "Mitosis\nmeiosis"]);
        let q = |q| db.with_close_words(q).unwrap();
        assert_eq!(q("acceleratoin graph"), "acceleratoin graph acceleration");
        // Words that are there, also in another form, stay alone.
        assert_eq!(q("mitosis accelerating"), "mitosis accelerating");
        // So do words that are simply not in the notes, short words and numbers.
        assert_eq!(
            q("osmosis volcano vela 12345"),
            "osmosis volcano vela 12345"
        );
        assert_eq!(
            q("\"; DROP -- 'velocityy"),
            "\"; DROP -- 'velocityy velocity"
        );
    }

    #[test]
    fn finds_the_other_form_of_a_word() {
        let pairs = [
            ("nucleus", "nuclei"),
            ("matrix", "matrices"),
            ("vertex", "vertices"),
            ("index", "indices"),
            ("axis", "axes"),
            ("radius", "radii"),
            ("vortex", "vortices"),
            ("appendix", "appendices"),
            ("focus", "foci"),
            ("fungus", "fungi"),
        ];
        for (one, other) in pairs {
            for (asked, written) in [(one, other), (other, one)] {
                let db = notes(&[written]);
                let q = db.with_close_words(asked).unwrap();
                let hits = db.search(&q, None, 5).unwrap();
                assert_eq!(hits.len(), 1, "{asked} -> {written}: {q}");
            }
        }
        for (asked, written) in [
            ("teaching", "He taught"),
            ("price growth rose", "They rise"),
        ] {
            let db = notes(&[written]);
            let q = db.with_close_words(asked).unwrap();
            assert_eq!(db.search(&q, None, 5).unwrap().len(), 1, "{asked}: {q}");
        }
        // Nothing is added that isn't in the notes.
        let db = notes(&["He taught"]);
        assert_eq!(db.with_close_words("bought").unwrap(), "bought");
        // A search that doesn't use these words stays as it was.
        let db = notes(&["osmosis volcano"]);
        assert_eq!(
            db.with_close_words("osmosis volcano").unwrap(),
            "osmosis volcano"
        );
        // The other form is added even when the typed word is already on a page.
        let db = notes(&["The matrix of a linear map"]);
        assert_eq!(db.with_close_words("matrix").unwrap(), "matrix matrices");
    }

    #[test]
    fn finds_more_forms_that_change_in_the_middle() {
        let pairs = [
            ("maximum", "maxima"),
            ("minimum", "minima"),
            ("quantum", "quanta"),
            ("genus", "genera"),
            ("stratum", "strata"),
            ("medium", "media"),
            ("ovum", "ova"),
            ("locus", "loci"),
            ("cortex", "cortices"),
            ("helix", "helices"),
            ("apex", "apices"),
            ("corpus", "corpora"),
            ("mouse", "mice"),
            ("tooth", "teeth"),
            ("foot", "feet"),
            ("leaf", "leaves"),
            ("bacterium", "bacteria"),
            ("crisis", "crises"),
            ("virus", "viruses"),
            ("lens", "lenses"),
            ("gas", "gases"),
            ("spectrum", "spectra"),
            ("torus", "tori"),
            ("mitosis", "mitotic"),
            ("photosynthesis", "photosynthetic"),
            ("diagnosis", "diagnostic"),
            ("simplex", "simplices"),
            ("child", "children"),
            ("life", "lives"),
            ("taxon", "taxa"),
        ];
        for (one, other) in pairs {
            for (asked, written) in [(one, other), (other, one)] {
                let db = notes(&[&format!("two {written}")]);
                let q = db.with_close_words(asked).unwrap();
                let hits = db.search(&q, None, 5).unwrap();
                assert_eq!(hits.len(), 1, "{asked} -> {written}: {q}");
            }
        }
    }

    #[test]
    fn finds_geese_when_someone_types_goose() {
        for (one, other) in [
            ("goose", "geese"),
            ("ox", "oxen"),
            ("thief", "thieves"),
            ("loaf", "loaves"),
            ("calf", "calves"),
            ("hoof", "hooves"),
            ("louse", "lice"),
            ("draught", "draft"),
            ("cosy", "cozy"),
            ("wolf", "wolves"),
            ("leaf", "leaves"),
        ] {
            for (asked, written) in [(one, other), (other, one)] {
                let db = notes(&[&format!("two {written} here")]);
                let q = db.with_close_words(asked).unwrap();
                let hits = db.search(&q, None, 5).unwrap();
                assert_eq!(hits.len(), 1, "{asked} -> {written}: {q}");
            }
        }
    }

    #[test]
    fn finds_both_spellings_when_both_are_written() {
        for (asked, written) in [
            ("organisation", "organization of cells"),
            ("organization", "organisation of cells"),
            ("polarised", "polarized light"),
            ("neighbour", "the neighbor of a vertex"),
            ("catalogue", "a catalog of stars"),
            ("Straße", "die Strasse ist lang"),
            ("Strasse", "die Straße ist lang"),
            ("oeuvre", "son œuvre complète"),
            ("œuvre", "son oeuvre complète"),
            ("Müller", "Mueller cells"),
            ("Mueller", "Müller cells"),
            ("Schroedinger", "the Schrödinger equation"),
            ("Orsted", "Ørsted found it"),
            ("Oersted", "Ørsted found it"),
            ("Ørsted", "Oersted found it"),
            ("lodz", "Łódź miasto"),
            ("Łukasiewicz", "Lukasiewicz logic"),
            ("Fotosynthese", "die Photosynthese"),
            ("Photosynthese", "die Fotosynthese"),
        ] {
            let db = notes(&[&format!("{asked} here"), written]);
            let q = db.with_close_words(asked).unwrap();
            let hits = db.search(&q, None, 5).unwrap();
            assert_eq!(hits.len(), 2, "{asked}: {q}");
        }
        // Other words that only look like it aren't added.
        let db = notes(&["four for two uses", "the blue true boss blu about us"]);
        for asked in ["four", "for", "true", "blue", "boss", "uses"] {
            assert_eq!(db.with_close_words(asked).unwrap(), asked);
        }
    }

    #[test]
    fn finds_the_other_form_in_other_languages() {
        let pairs = [
            ("animaux", "un animal"),
            ("luz", "las luces"),
            ("função", "as funções"),
            ("ёлка", "елка"),
            ("λόγος", "ο λόγοσ"),
            ("Haus", "Die Häuser"),
            ("Buch", "Viele Bücher"),
            ("pokój", "Dwa pokoje"),
        ];
        for (asked, written) in pairs {
            let db = notes(&[written]);
            let q = db.with_close_words(asked).unwrap();
            assert_eq!(db.search(&q, None, 5).unwrap().len(), 1, "{asked}: {q}");
        }
    }

    #[test]
    fn finds_more_of_something_in_other_languages() {
        let missed = |note: &str, one: &str, more: &str| -> Vec<String> {
            let both = [(one, more), (more, one)].into_iter();
            let missed = both.filter(|(asked, other)| {
                let db = notes(&[&format!("{note} {asked}"), other]);
                let q = db.with_close_words(asked).unwrap();
                db.search(&q, None, 5).unwrap().len() < 2
            });
            missed.map(|(a, b)| format!("{a} {b}")).collect()
        };
        let pairs = [
            (
                "het",
                "cel cellen, brief brieven, huis huizen, boom bomen, kind kinderen, eenheid eenheden, atoom atomen, wet wetten, kracht krachten, golf golven, getal getallen, ei eieren",
            ),
            (
                "und",
                "Zelle Zellen, Reaktion Reaktionen, Atom Atome, Haus Häuser, Forscherin Forscherinnen",
            ),
            (
                "della",
                "cellula cellule, libro libri, equazione equazioni, banco banchi",
            ),
            (
                "não",
                "papel papéis, homem homens, fóssil fósseis, lençol lençóis, azul azuis, pão pães, flor flores",
            ),
            ("una", "ley leyes, valor valores"),
            ("avec", "feu feux, travail travaux"),
        ];
        for (note, words) in pairs {
            for pair in words.split(", ") {
                let (one, more) = pair.split_once(' ').unwrap();
                assert_eq!(missed(note, one, more), Vec::<String>::new());
            }
        }
        // They are no plurals in English.
        for (one, more) in [("list", "listen"), ("pasta", "paste"), ("chick", "chicken")] {
            assert_eq!(missed("the", one, more).len(), 2, "{one}");
        }
    }

    #[test]
    fn finds_the_other_spelling() {
        let pairs = [
            ("sulphur", "sulfur dioxide"),
            ("sulfur", "sulphur dioxide"),
            ("oestrogen", "estrogen level"),
            ("estrogen", "oestrogen level"),
            ("oedema", "edema of the lung"),
            ("oesophagus", "the esophagus wall"),
            ("esophagus", "the oesophagus wall"),
            ("grey", "gray matter"),
            ("gray", "grey matter"),
            ("colour", "color wheel"),
        ];
        for (asked, written) in pairs {
            let db = notes(&[written]);
            let q = db.with_close_words(asked).unwrap();
            let hits = db.search(&q, None, 5).unwrap();
            assert_eq!(hits.len(), 1, "{asked} -> {written}: {q}");
        }
        let db = notes(&["the colour of it", "the color wheel"]);
        let q = db.with_close_words("colour").unwrap();
        assert_eq!(db.search(&q, None, 5).unwrap().len(), 2, "{q}");
    }

    #[test]
    fn finds_a_word_from_its_beginning() {
        for (asked, written) in [
            ("mitoch", "The mitochondria make ATP"),
            ("photosyn", "Photosynthesis in leaves"),
            ("bio", "Biology is about life"),
            ("lin alg", "the basics of linear algebra"),
        ] {
            let db = notes(&[written, "The kidney filters blood"]);
            let q = db.with_close_words(asked).unwrap();
            let hits = db.search(&q, None, 5).unwrap();
            assert_eq!(hits.len(), 1, "{asked}: {q}");
        }
        // It is a word of its own already, or too short to say something.
        let db = notes(&["a cell in cellulose", "to be or to begin"]);
        assert_eq!(db.with_close_words("cell").unwrap(), "cell");
        assert_eq!(db.with_close_words("or b").unwrap(), "or b");
        let db = notes(&["However, the theory is therefore right"]);
        assert_eq!(db.with_close_words("how theo").unwrap(), "how theo theory");
    }

    #[test]
    fn a_space_makes_no_difference() {
        for (asked, written) in [
            ("wave length", "the wavelength of light"),
            ("get user name", "x = getUserName(id)"),
            ("binary search tree", "class BinarySearchTree:"),
            ("data base index", "a Database has one"),
            ("my function", "call myFunction now"),
            ("time line of the war", "a timeline"),
            ("myFunction", "call my_function now"),
        ] {
            let db = notes(&[written]);
            let q = db.with_close_words(asked).unwrap();
            let hits = db.search(&q, None, 5).unwrap();
            assert_eq!(hits.len(), 1, "{asked}: {q}");
        }
        // "A part" and "apart" are something else.
        let db = notes(&["a part of it is apart"]);
        assert_eq!(db.with_close_words("a part").unwrap(), "a part");
    }

    #[test]
    fn a_number_can_stand_right_behind_a_word() {
        for (asked, written) in [
            ("lecture5", "Lecture 5: cells"),
            ("week 3", "Week3 is about cells"),
            ("fig3", "Fig. 3 shows it"),
            ("bio 110", "BIO110 with Dr. Lee"),
            ("sin30", "so sin 30° is a half"),
            ("cos 2x", "so cos2x is"),
            ("ln2", "ln 2 is 0.693"),
            ("ph 7", "at pH7 it stops"),
        ] {
            let db = notes(&[written, "5 and 3, 110, 30 and 2x, 2 and 7"]);
            let nothing = Path::new("/no/search/model");
            let hits = crate::embed::search(nothing, &db, asked, None, 5).unwrap();
            assert_eq!(hits[0].page, 1, "{asked}");
        }
        // A formula stays one.
        let db = notes(&["2 mol of CO, 2 of H"]);
        assert_eq!(db.with_close_words("CO2").unwrap(), "CO2");
        assert_eq!(db.with_close_words("lecture5").unwrap(), "lecture5");
    }

    #[test]
    fn a_hyphen_makes_no_difference() {
        let db = notes(&[
            "Non-linear systems",
            "Cooperative binding",
            "Photo-\nsynthesis needs light",
            "A list - of things",
            "A server in Node.js, 3.5 seconds",
            "First TCP/IP. Then my_variable",
        ]);
        let q = |q| db.with_close_words(q).unwrap();
        assert_eq!(q("nonlinear"), "nonlinear Non linear");
        assert_eq!(q("co-operative"), "co-operative cooperative");
        assert_eq!(q("photosynthesis"), "photosynthesis Photo synthesis");
        assert_eq!(q("listof"), "listof");
        assert_eq!(q("nodejs"), "nodejs Node js");
        assert_eq!(q("tcpip"), "tcpip TCP IP");
        assert_eq!(q("myvariable"), "myvariable my variable");
        assert_eq!((q("35"), q("ipthen")), ("35".into(), "ipthen".into()));
        assert_eq!(q("- -a a- non-linear"), "- -a a- non-linear");
        let nothing = Path::new("/no/search/model");
        let first = |q| crate::embed::search(nothing, &db, q, None, 5).unwrap()[0].page;
        assert_eq!((first("nonlinear"), first("co-operative")), (1, 2));
    }

    #[test]
    fn finds_a_page_that_eru_misread() {
        let db = notes(&["The mitochondna make ATP", "Ribosomes make proteins"]);
        let nothing = Path::new("/no/search/model");
        let hits = crate::embed::search(nothing, &db, "mitochondria", None, 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.contains("**mitochondna**"));
    }

    #[test]
    fn a_hyphen_or_an_apostrophe_is_still_the_word() {
        let rows = [
            ("covid19", "the covid-19 virus", true),
            ("cox2", "the COX-2 enzyme", true),
            ("il6", "the IL-6 level", true),
            ("lhopital", "use L'Hôpital here", true),
            ("lhopital", "use L\u{2019}Hôpital here", true),
            ("dalembert", "D'Alembert solved it", true),
            ("covid-19", "the covid19 virus", true),
            ("nonlinear", "a non-linear term", true),
            ("covid19", "the covid-20 virus", false),
            ("h2", "part h-2", false),
        ];
        for (search, page, found) in rows {
            let db = notes(&[page]);
            let q = db.with_close_words(search).unwrap();
            let hits = db.search(&q, None, 5).unwrap();
            assert_eq!(!hits.is_empty(), found, "{search} -> {page}: {q}");
        }
    }

    #[test]
    fn plurals_and_other_spellings_are_searched_together() {
        let both = [
            ("criterion", "criteria"),
            ("phenomenon", "phenomena"),
            ("bacterium", "bacteria"),
            ("mitochondrion", "mitochondria"),
            ("hypothesis", "hypotheses"),
            ("diagnosis", "diagnoses"),
            ("stimulus", "stimuli"),
            ("bacillus", "bacilli"),
            ("leukaemia", "leukemia"),
            ("behaviour", "behavior"),
            ("centre", "center"),
            ("analyse", "analyze"),
            ("catalyse", "catalyze"),
            ("faeces", "feces"),
            ("ww1", "wwi"),
            ("ww2", "wwii"),
        ];
        let found = |search: &str, pages: &[&str]| {
            let db = notes(pages);
            let q = db.with_close_words(search).unwrap();
            db.search(&q, None, 5).unwrap().len()
        };
        for (one, other) in both {
            for (search, second) in [(one, other), (other, one)] {
                let pages = [format!("two {second}"), format!("the {search} here")];
                let pages = pages.each_ref().map(|p| p.as_str());
                assert_eq!(found(search, &pages), 2, "{search} and {second}");
            }
        }
        for (search, page, hits) in [
            ("stimuli", "two stimulus", 1),
            ("WW2", "Causes of WWII", 1),
            ("causes of ww2", "Peace after WWII", 1),
            ("hypothesis", "two hypotheses", 1),
            ("ww2", "the ww2 front", 1),
            ("ww1", "Causes of WWII", 0),
            ("wwi", "Causes of WWII", 0),
            ("wwii", "Trenches in WWI", 0),
            ("hypothesis", "a hypothetical case", 0),
            ("centre", "a central force", 0),
        ] {
            assert_eq!(found(search, &[page]), hits, "{search} -> {page}");
        }
    }
}
