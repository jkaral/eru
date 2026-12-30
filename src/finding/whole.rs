//! Excerpts that end next to a formula instead of in the middle of it. Half a formula can't be
//! drawn, and an AI app can't read it.

use std::ops::Range;

use crate::typed::bracketed;

/// An excerpt grows by this much at most, in bytes. It stops before a longer formula.
const LONGEST: usize = 240;

/// Where an excerpt starts and ends so that it cuts no formula. What was found stays in it.
pub fn whole(text: &str, excerpt: Range<usize>, found: Range<usize>) -> Range<usize> {
    let (mut start, mut end) = (excerpt.start, excerpt.end);
    for formula in formulas(text) {
        let short = formula.len() <= LONGEST;
        if formula.start < start && start < formula.end {
            if short {
                start = formula.start;
            } else if formula.end <= found.start {
                start = formula.end;
            }
        }
        if formula.start < end && end < formula.end {
            if short {
                end = formula.end;
            } else if formula.start >= found.end && formula.start > start {
                end = formula.start;
            }
        }
    }
    start..end
}

/// The same for an excerpt that SQLite made, which has signs around every word that was found.
pub fn whole_snippet(text: &str, snippet: &str) -> String {
    const DOTS: &str = " … ";
    let marks = ['\u{2}', '\u{3}'];
    let inside = snippet.strip_prefix(DOTS).unwrap_or(snippet);
    let inside = inside.strip_suffix(DOTS).unwrap_or(inside);
    let plain = inside.replace(marks, "");
    let (Some(from), Some(first), Some(last)) = (
        text.find(&plain),
        inside.find(marks[0]),
        inside.rfind(marks[1]),
    ) else {
        return snippet.to_string();
    };
    let to = from + plain.len();
    let after = inside.len() - last - marks[1].len_utf8();
    let whole = whole(text, from..to, from + first..to - after);
    if whole == (from..to) {
        return snippet.to_string();
    }
    // Nothing that was found is in what goes, so no signs either.
    let less = |a: usize, b: usize| a.saturating_sub(b);
    let kept = &inside[less(whole.start, from)..inside.len() - less(to, whole.end)];
    [
        if whole.start > 0 { DOTS } else { "" },
        &text[whole.start.min(from)..from],
        kept,
        &text[to..whole.end.max(to)],
        if text[whole.end..].trim().is_empty() {
            ""
        } else {
            DOTS
        },
    ]
    .concat()
}

/// Formulas as eru's reader and Markdown apps write them. "$5 and $10" are prices.
fn formulas(text: &str) -> Vec<Range<usize>> {
    let mut found = vec![];
    let mut from = 0;
    while let Some(at) = text[from..].find('$') {
        let start = from + at;
        let block = text[start..].starts_with("$$");
        let mark = if block { "$$" } else { "$" };
        from = start + mark.len();
        let Some(length) = text[from..].find(mark) else {
            continue;
        };
        let (latex, end) = (&text[from..from + length], from + length + mark.len());
        let formula = if block {
            !latex.trim().is_empty() && !latex.contains("\n\n")
        } else {
            let price = text[end..].starts_with(|c: char| c.is_ascii_digit());
            !latex.is_empty() && latex.trim() == latex && !latex.contains('\n') && !price
        };
        if formula {
            found.push(start..end);
            from = end;
        }
    }
    let mut at = 0;
    while let Some(formula) = bracketed(&text[at..]) {
        found.push(at + formula.place.start..at + formula.place.end);
        at += formula.place.end;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is left of a text, cut around the word "here" to the letters between the two bars.
    fn cut(marked: &str) -> String {
        let start = marked.find('|').unwrap();
        let end = marked.rfind('|').unwrap() - 1;
        let text = marked.replace('|', "");
        let found = text.find("here").unwrap();
        text[whole(&text, start..end, found..found + 4)].to_string()
    }

    #[test]
    fn a_formula_is_in_an_excerpt_whole_or_not_at_all() {
        assert_eq!(
            cut("so $$a = \\fr|ac{1}{2}$$ here| it is"),
            "$$a = \\frac{1}{2}$$ here"
        );
        assert_eq!(cut("so |here $x^|2$ it is"), "here $x^2$");
        assert_eq!(cut("|here $|$x^2$$ it is"), "here $$x^2$$");
        assert_eq!(cut(r"|here \(x^|2\) it is"), r"here \(x^2\)");
        // What was found is in the formula itself.
        assert_eq!(cut("a $$\\te|xt{here} + |1$$ b"), "$$\\text{here} + 1$$");
        // Too long to show.
        let long = "x + ".repeat(80);
        assert_eq!(cut(&format!("|here is $${long}|1$$")), "here is ");
        assert_eq!(cut(&format!("$${long}|1$$ and here|")), " and here");
        // Better than nothing.
        let text = format!("$${long}$$");
        assert_eq!(whole(&text, 0..50, 0..0), 0..50);
    }

    #[test]
    fn prices_and_lone_dollars_change_nothing() {
        assert_eq!(cut("for $5 o|r here $10| now"), "r here $10");
        assert_eq!(cut("a $$ sig|n\n\nhere $$ an|d"), "n\n\nhere $$ an");
        assert_eq!(cut("it |costs here $|5"), "costs here $");
    }

    #[test]
    fn an_excerpt_keeps_the_signs_around_what_was_found() {
        let text = "Then é $$\\frac{a}{b}$$ is the ratio of both $x^{2}$ and more";
        assert_eq!(
            whole_snippet(text, " … b}$$ is the \u{2}ratio\u{3} of both $x … "),
            " … $$\\frac{a}{b}$$ is the \u{2}ratio\u{3} of both $x^{2}$ … ",
        );
        assert_eq!(
            whole_snippet("the ratio is $x^{2}$\n", "the \u{2}ratio\u{3} is $x … "),
            "the \u{2}ratio\u{3} is $x^{2}$",
        );
        let same = " … is the \u{2}ratio\u{3} of … ";
        assert_eq!(whole_snippet(text, same), same);
        let long = format!("$${}1$$ é the ratio", "x + ".repeat(80));
        assert_eq!(
            whole_snippet(&long, " … x + 1$$ é the \u{2}ratio\u{3}"),
            " …  é the \u{2}ratio\u{3}",
        );
    }
}
