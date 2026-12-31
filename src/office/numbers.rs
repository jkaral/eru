//! The numbers of numbered lists. Word and PowerPoint keep only how a list counts, so "3." is
//! nowhere in the file.

use std::cell::RefCell;
use std::collections::HashMap;

use anyhow::Result;
use roxmltree::{Document, Node};

use super::{child, named, value};

/// How many levels a list can have in Word.
const LEVELS: usize = 9;

/// How one level of a list counts.
struct Level {
    /// Such as "decimal" or "lowerLetter".
    format: String,
    start: usize,
    /// Such as "%1.%2)", with the number of the first and of the second level.
    text: String,
}

/// A list as a paragraph names it. Several can count on together.
struct List {
    counts_in: String,
    /// Levels where this one starts again, and with what.
    again: HashMap<usize, usize>,
}

/// The lists of a Word document, and how far they have counted.
#[derive(Default)]
pub struct Numbers {
    lists: HashMap<String, List>,
    levels: HashMap<(String, usize), Level>,
    /// The list and level that paragraphs with a style are in.
    styles: HashMap<String, (String, usize)>,
    counted: RefCell<Counted>,
}

#[derive(Default)]
struct Counted {
    at: HashMap<String, [Option<usize>; LEVELS]>,
    /// Lists that have started already.
    seen: Vec<String>,
}

impl Numbers {
    pub fn new(numbering: Option<&str>, styles: Option<&str>) -> Result<Self> {
        let mut out = Self::default();
        if let Some(xml) = numbering {
            out.read_lists(&Document::parse(xml)?);
        }
        if let Some(xml) = styles {
            out.read_styles(&Document::parse(xml)?);
        }
        Ok(out)
    }

    fn read_lists(&mut self, doc: &Document) {
        for list in doc.root_element().children() {
            if named(&list, "abstractNum") {
                let Some(id) = value(list, "abstractNumId") else {
                    continue;
                };
                for level in list.children().filter(|n| named(n, "lvl")) {
                    let Some(at) = number(value(level, "ilvl")) else {
                        continue;
                    };
                    let said = |name| child(level, name).and_then(|n| value(n, "val"));
                    let level = Level {
                        format: said("numFmt").unwrap_or("decimal").into(),
                        start: number(said("start")).unwrap_or(1),
                        text: said("lvlText").unwrap_or_default().into(),
                    };
                    self.levels.insert((id.into(), at), level);
                }
            } else if named(&list, "num") {
                let counts_in = child(list, "abstractNumId").and_then(|n| value(n, "val"));
                let (Some(id), Some(counts_in)) = (value(list, "numId"), counts_in) else {
                    continue;
                };
                let again = list.children().filter(|n| named(n, "lvlOverride"));
                let again = again.filter_map(|n| {
                    let start = child(n, "startOverride").and_then(|s| value(s, "val"));
                    Some((number(value(n, "ilvl"))?, number(start)?))
                });
                let list = List {
                    counts_in: counts_in.into(),
                    again: again.collect(),
                };
                self.lists.insert(id.into(), list);
            }
        }
    }

    fn read_styles(&mut self, doc: &Document) {
        let mut based_on = vec![];
        for style in doc.descendants().filter(|n| named(n, "style")) {
            let Some(id) = value(style, "styleId") else {
                continue;
            };
            if let Some((list, level)) = child(style, "pPr").and_then(|p| place(p, None)) {
                self.styles.insert(id.into(), (list.into(), level));
            } else if let Some(parent) = child(style, "basedOn").and_then(|n| value(n, "val")) {
                based_on.push((id, parent));
            }
        }
        // Styles made from other styles, a few steps deep.
        for _ in 0..5 {
            for (id, parent) in &based_on {
                if let Some(place) = self.styles.get(*parent).cloned() {
                    self.styles.insert((*id).into(), place);
                }
            }
        }
    }

    /// Is this paragraph in a list, with these settings (`pPr`)? Then its level, and the number
    /// that Word shows before it, if the list has numbers.
    pub fn next(&self, about: Node) -> Option<(usize, Option<String>)> {
        let style = child(about, "pStyle").and_then(|s| self.styles.get(value(s, "val")?));
        let (id, at) = place(about, style)?;
        Some((at, self.count(id, at)))
    }

    fn count(&self, id: &str, at: usize) -> Option<String> {
        let list = self.lists.get(id)?;
        let level = |at: usize| self.levels.get(&(list.counts_in.clone(), at));
        let mut counted = self.counted.borrow_mut();
        let starts = !counted.seen.iter().any(|s| s == id);
        if starts {
            counted.seen.push(id.into());
        }
        let counts = counted.at.entry(list.counts_in.clone()).or_default();
        for (&again, &start) in list.again.iter().filter(|(l, _)| starts && **l < LEVELS) {
            // The next one adds 1.
            counts[again] = start.checked_sub(1);
        }
        let start = |at: usize| list.again.get(&at).copied().or(level(at).map(|l| l.start));
        counts[at] = Some(counts[at].map_or(start(at).unwrap_or(1), |n| n + 1));
        counts[at + 1..].fill(None);
        let level_here = level(at).filter(|l| !matches!(l.format.as_str(), "bullet" | "none"))?;
        let mut text = level_here.text.clone();
        for (i, count) in counts.iter().enumerate().take(at + 1) {
            let n = count.or(start(i)).unwrap_or(1);
            let format = level(i).map_or("decimal", |l| &l.format);
            text = text.replace(&format!("%{}", i + 1), &written(n, format));
        }
        Some(text.trim().to_string()).filter(|t| !t.is_empty())
    }
}

/// The list and the level in these settings (`pPr`), or else those of the style. The list "0"
/// takes a paragraph out of the list of its style.
fn place<'a>(about: Node<'a, '_>, style: Option<&'a (String, usize)>) -> Option<(&'a str, usize)> {
    let set = child(about, "numPr");
    let said = |name| set.and_then(|n| value(child(n, name)?, "val"));
    let id = said("numId").or(style.map(|s| s.0.as_str()))?;
    let level = number(said("ilvl")).or(style.map(|s| s.1)).unwrap_or(0);
    (id != "0").then_some((id, level.min(LEVELS - 1)))
}

/// The number before a paragraph on a slide. PowerPoint counts the ones before it in the same box.
pub fn on_slide(paragraph: Node) -> Option<String> {
    let kind = |p: Node| -> Option<(String, usize)> {
        let auto = child(child(p, "pPr")?, "buAutoNum")?;
        let start = number(auto.attribute("startAt")).unwrap_or(1);
        Some((auto.attribute("type")?.into(), start))
    };
    let level = |p: Node| number(child(p, "pPr").and_then(|a| a.attribute("lvl"))).unwrap_or(0);
    let (name, start) = kind(paragraph)?;
    let before = paragraph.prev_siblings().skip(1).filter(|p| named(p, "p"));
    let same = before
        .filter(|p| level(*p) <= level(paragraph))
        .take_while(|p| level(*p) == level(paragraph) && kind(*p) == Some((name.clone(), start)))
        // An empty line has no number yet.
        .filter(|p| p.descendants().any(|t| named(&t, "t")))
        .count();
    let format = match name.as_str() {
        n if n.starts_with("alphaLc") => "lowerLetter",
        n if n.starts_with("alphaUc") => "upperLetter",
        n if n.starts_with("romanLc") => "lowerRoman",
        n if n.starts_with("romanUc") => "upperRoman",
        _ => "decimal",
    };
    let number = written(start + same, format);
    Some(match name.as_str() {
        n if n.ends_with("ParenBoth") => format!("({number})"),
        n if n.ends_with("ParenR") => format!("{number})"),
        _ => format!("{number}."),
    })
}

fn number(text: Option<&str>) -> Option<usize> {
    text?.parse().ok().filter(|n| *n < 1_000_000)
}

/// 3 as "3", "c" or "iii".
pub fn written(n: usize, format: &str) -> String {
    match format {
        "lowerLetter" | "upperLetter" if (1..=26 * 5).contains(&n) => {
            // After z come aa, bb and cc.
            let letter = char::from(b'a' + ((n - 1) % 26) as u8).to_string();
            let letters = letter.repeat((n - 1) / 26 + 1);
            if format == "upperLetter" {
                letters.to_uppercase()
            } else {
                letters
            }
        }
        "lowerRoman" if (1..4000).contains(&n) => roman(n),
        "upperRoman" if (1..4000).contains(&n) => roman(n).to_uppercase(),
        _ => n.to_string(),
    }
}

fn roman(mut n: usize) -> String {
    const SIGNS: [(usize, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut out = String::new();
    for (worth, sign) in SIGNS {
        while n >= worth {
            out += sign;
            n -= worth;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTS: &str = r#"<w:numbering xmlns:w="w">
        <w:abstractNum w:abstractNumId="7">
          <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
          <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%2)"/></w:lvl>
          <w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="lowerRoman"/><w:lvlText w:val="%1.%3"/></w:lvl>
        </w:abstractNum>
        <w:abstractNum w:abstractNumId="8"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val="o"/></w:lvl></w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="7"/></w:num>
        <w:num w:numId="2"><w:abstractNumId w:val="8"/></w:num>
        <w:num w:numId="3"><w:abstractNumId w:val="7"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num>
        <w:num w:numId="4"><w:abstractNumId w:val="7"/></w:num></w:numbering>"#;

    #[test]
    fn lists_count_the_way_word_does() {
        let styles = r#"<w:styles xmlns:w="w">
            <w:style w:styleId="Number"><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style>
            <w:style w:styleId="Mine"><w:basedOn w:val="Number"/></w:style></w:styles>"#;
        let numbers = Numbers::new(Some(LISTS), Some(styles)).unwrap();
        for (list, level, shown) in [
            ("1", 0, Some("1.")),
            ("1", 0, Some("2.")),
            ("1", 1, Some("a)")),
            ("1", 1, Some("b)")),
            ("1", 2, Some("2.i")),
            // Bullets between them don't stop the counting.
            ("2", 0, None),
            ("1", 0, Some("3.")),
            ("1", 1, Some("a)")),
            // Another list that counts on, and one that starts again.
            ("4", 0, Some("4.")),
            ("3", 0, Some("1.")),
            ("3", 0, Some("2.")),
            ("no such list", 0, None),
        ] {
            assert_eq!(
                numbers.count(list, level).as_deref(),
                shown,
                "{list} {level}"
            );
        }
        let next = |settings: &str| {
            let xml = format!("<w:pPr xmlns:w='w'>{settings}</w:pPr>");
            numbers.next(Document::parse(&xml).unwrap().root_element())
        };
        assert_eq!(
            next("<w:pStyle w:val='Mine'/>"),
            Some((0, Some("3.".into())))
        );
        let out = "<w:pStyle w:val='Mine'/><w:numPr><w:numId w:val='0'/></w:numPr>";
        assert_eq!(next(out), None);
        assert_eq!(next(""), None);
    }

    #[test]
    fn numbers_are_written_as_letters_and_in_roman() {
        for (n, format, shown) in [
            (3, "lowerLetter", "c"),
            (28, "upperLetter", "BB"),
            (4, "lowerRoman", "iv"),
            (1999, "upperRoman", "MCMXCIX"),
            (0, "lowerRoman", "0"),
            (12, "decimalZero", "12"),
        ] {
            assert_eq!(written(n, format), shown);
        }
    }

    #[test]
    fn a_slide_counts_in_each_box() {
        let line = |kind: &str, level: usize| {
            format!(
                "<a:p><a:pPr lvl='{level}'><a:buAutoNum type='{kind}'/></a:pPr><a:r><a:t>x</a:t></a:r></a:p>"
            )
        };
        let xml = [
            "<a:txBody xmlns:a='a'>",
            &line("arabicPeriod", 0),
            &line("alphaLcParenR", 1),
            &line("alphaLcParenR", 1),
            "<a:p><a:pPr lvl='0'><a:buAutoNum type='arabicPeriod'/></a:pPr></a:p>",
            &line("arabicPeriod", 0),
            &line("alphaLcParenR", 1),
            "<a:p/>",
            &line("arabicPeriod", 0),
            "</a:txBody>",
        ]
        .concat();
        let doc = Document::parse(&xml).unwrap();
        let shown: Vec<Option<String>> = doc.root_element().children().map(on_slide).collect();
        let shown: Vec<&str> = shown.iter().map(|s| s.as_deref().unwrap_or("-")).collect();
        assert_eq!(shown, ["1.", "a)", "b)", "2.", "2.", "a)", "-", "1."]);
    }
}
