//! Fractions. A PDF has "x + 1" and "2" on two lines of their own, and the bar between them is a
//! drawing. Read one after the other they say nothing: "f(x) = x + 1" and then "2". This finds the
//! bars, and writes "(x + 1)/2".

use super::limits;

/// A bar on the page: from where to where, and how high.
#[derive(Clone, Copy, Debug)]
pub struct Bar {
    pub from: f64,
    pub to: f64,
    pub y: f64,
}

/// A sign, or a whole fraction inside a larger one.
#[derive(Clone, Debug)]
pub struct Sign {
    /// Where it is in the text.
    pub at: std::ops::Range<usize>,
    /// Where it is on the page, and how large its font is.
    pub from: f64,
    pub to: f64,
    pub y: f64,
    pub size: f64,
    /// What a fraction reads.
    pub(super) text: Option<String>,
}

impl Sign {
    pub fn new(at: std::ops::Range<usize>, (from, y): (f64, f64), wide: f64, size: f64) -> Self {
        Self {
            at,
            from,
            to: from + wide,
            y,
            size,
            text: None,
        }
    }
}

/// How far below the bar of a fraction the rest of its line stands, next to the size of its letters.
pub const AXIS: f64 = 0.25;
/// Nobody writes more of them on one page. The bars of a drawing can be thousands.
const MOST_BARS: usize = 400;

pub struct Fraction {
    pub at: std::ops::Range<usize>,
    pub text: String,
    /// The line it belongs to.
    pub y: f64,
    pub size: f64,
}

/// Every place in the text that is a fraction, and what it reads.
pub fn find(text: &str, mut signs: Vec<Sign>, mut bars: Vec<Bar>) -> Vec<Fraction> {
    if bars.len() > MOST_BARS {
        bars.clear();
    }
    limits::find(text, &mut signs, &bars);
    // What stands inside another one has a shorter bar.
    bars.sort_by(|a, b| (a.to - a.from).total_cmp(&(b.to - b.from)));
    let is_root = |bar: &Bar| root_of(text, &signs, bar).is_some();
    let (roots, others): (Vec<Bar>, Vec<Bar>) = bars.into_iter().partition(is_root);
    let put = |found: Sign, signs: &mut Vec<Sign>| {
        signs.retain(|s| s.at.end <= found.at.start || s.at.start >= found.at.end);
        let place = signs.partition_point(|s| s.at.start < found.at.start);
        signs.insert(place, found);
    };
    let mut left = others.clone();
    let mut in_order: Vec<(Bar, bool)> = roots.into_iter().map(|b| (b, true)).collect();
    in_order.extend(others.into_iter().map(|b| (b, false)));
    in_order.sort_by(|(a, _), (b, _)| (a.to - a.from).total_cmp(&(b.to - b.from)));
    for (bar, is_root) in in_order {
        if is_root {
            if let Some(found) = root(text, &signs, bar) {
                put(found, &mut signs);
            }
        } else if let Some(found) = fraction(text, &signs, &left, bar) {
            left.retain(|b| b.y != bar.y || b.from != bar.from);
            put(found, &mut signs);
        }
    }
    let whole = signs.into_iter().filter_map(|s| {
        Some(Fraction {
            text: s.text?,
            at: s.at,
            y: s.y,
            size: s.size,
        })
    });
    whole.collect()
}

/// The "√" whose line this is.
fn root_of(text: &str, signs: &[Sign], bar: &Bar) -> Option<usize> {
    signs.iter().position(|s| {
        text.get(s.at.clone()) == Some("√")
            && (s.to - bar.from).abs() < s.size * 0.15
            && (s.y - bar.y).abs() < s.size * 1.2
    })
}

/// "√(x + 1)". Without the line, nothing says where the root ends.
fn root(text: &str, signs: &[Sign], bar: Bar) -> Option<Sign> {
    let sign = &signs[root_of(text, signs, &bar)?];
    let inside: Vec<&Sign> = signs
        .iter()
        .filter(|s| s.from > bar.from - s.size * 0.1 && s.to < bar.to + s.size * 0.1)
        .filter(|s| s.y < bar.y && bar.y - s.y < sign.size * 1.6)
        .collect();
    let under = Side::of(text, signs, &inside)?;
    let between = text.get(sign.at.end..under.at.start)?;
    let one = under.text.chars().all(char::is_alphanumeric);
    between.trim().is_empty().then(|| Sign {
        at: sign.at.start..under.at.end,
        from: sign.from,
        to: bar.to,
        y: under.y,
        size: under.size,
        text: Some(match one {
            true => format!("√{}", under.text),
            false => format!("√({})", under.text),
        }),
    })
}

/// `left` are the bars that weren't used so far.
fn fraction(text: &str, signs: &[Sign], left: &[Bar], bar: Bar) -> Option<Sign> {
    let inside = |s: &&Sign| {
        let middle = (s.from + s.to) / 2.;
        bar.from < middle && middle < bar.to
    };
    // In a fraction of fractions, what is behind the next bar belongs to that one.
    let behind = |s: &Sign| {
        let middle = (s.from + s.to) / 2.;
        let between = |y: f64| (y - bar.y) * (y - s.y) < 0. && y != bar.y;
        let over = |b: &&Bar| b.from < middle && middle < b.to;
        left.iter().filter(over).any(|b| between(b.y))
    };
    let near = |s: &&Sign| (s.y - bar.y).abs() < s.size * 2.4 && !behind(s);
    let (above, below): (Vec<&Sign>, Vec<&Sign>) = signs
        .iter()
        .filter(inside)
        .filter(near)
        .partition(|s| s.y >= bar.y);
    let (above, below) = (
        Side::of(text, signs, &closest(above, bar.y)?)?,
        Side::of(text, signs, &closest(below, bar.y)?)?,
    );
    let size = above.size.max(below.size);
    // The bar is as long as the longer one of them, and both stand in its middle. The lines of a
    // table and the one below a title aren't.
    let longer = (above.to - above.from).max(below.to - below.from);
    let fits = (-0.2..0.6).contains(&((bar.to - bar.from - longer) / size));
    let in_middle = |s: &Side| ((s.from + s.to) - (bar.from + bar.to)).abs() < size * 0.4;
    // Nothing goes on beside them on their own lines, as it does next to underlined words.
    let alone = |side: &Side| {
        !signs.iter().any(|s| {
            let beside = s.to > bar.from - size * 0.12 && s.from < bar.to + size * 0.12;
            !(side.at.contains(&s.at.start)) && (s.y - side.y).abs() < size * 0.1 && beside
        })
    };
    // The line below a word is closer to it. Browsers print small fractions just as close, but there what
    // is below hangs right from the bar, and the next line of a text doesn't.
    let over = above.y - bar.y;
    let hangs = bar.y - below.y < below.size * 0.88;
    let is_apart = over > above.size * 0.18 || over > above.size * 0.1 && hangs;
    if !(is_apart
        && fits
        && in_middle(&above)
        && in_middle(&below)
        && alone(&above)
        && alone(&below))
    {
        return None;
    }
    let (first, second) = if above.at.start < below.at.start {
        (&above, &below)
    } else {
        (&below, &above)
    };
    // Nothing else was printed between the two.
    let between = text.get(first.at.end..second.at.start)?;
    if !between
        .chars()
        .all(|c| c.is_whitespace() || "^_".contains(c))
    {
        return None;
    }
    Some(Sign {
        at: first.at.start..second.at.end,
        from: bar.from,
        to: bar.to,
        y: bar.y - size * AXIS,
        size,
        text: Some(format!(
            "{}/{}",
            in_brackets(&above.text, false),
            in_brackets(&below.text, true)
        )),
    })
}

/// The signs right next to the bar. Small letters stand a bit higher or lower than the others. The
/// next line of the text is further away.
fn closest(mut side: Vec<&Sign>, bar: f64) -> Option<Vec<&Sign>> {
    let away = |s: &Sign| (s.y - bar).abs();
    let mut rows = side.clone();
    rows.sort_by(|a, b| away(a).total_cmp(&away(b)));
    let first = rows.first().filter(|s| away(s) < s.size * 1.6)?;
    // Large signs, such as brackets around several lines, belong to something else.
    let large = first.size * 1.9;
    let far = rows.iter().fold(away(first), |far, s| {
        if s.size < large && away(s) - far < s.size * 0.6 {
            away(s)
        } else {
            far
        }
    });
    side.retain(|s| s.size < large && away(s) <= far);
    Some(side)
}

/// What stands above the bar, or below it.
pub struct Side {
    pub at: std::ops::Range<usize>,
    pub text: String,
    pub from: f64,
    pub to: f64,
    pub y: f64,
    pub size: f64,
}

impl Side {
    /// `None` if it isn't one piece of the text.
    pub fn of(text: &str, all: &[Sign], signs: &[&Sign]) -> Option<Self> {
        let (first, last) = (signs.first()?, signs.last()?);
        let at = first.at.start..last.at.end;
        let count = all.iter().filter(|s| at.contains(&s.at.start)).count();
        if count != signs.len() {
            return None;
        }
        let (mut out, mut end) = (String::new(), at.start);
        let mut power: Option<(usize, &Sign)> = None;
        // How large the last one was.
        let mut before: Option<f64> = None;
        for sign in signs {
            if let Some((start, first)) = power
                && (sign.size > first.size * 1.1
                    || first.y - sign.y > first.size * 0.3
                    // Smaller ones above it are its own power.
                    || sign.y - first.y > first.size * 0.3 && sign.size > first.size * 0.9)
            {
                end_power(&mut out, start);
                power = None;
            }
            out += &text.get(end..sign.at.start)?.replace('\n', " ");
            let small =
                |out: &str| out.ends_with('_') && before.is_some_and(|b| sign.size < b * 0.9);
            if power.is_none() && (out.ends_with('^') || small(&out)) {
                power = Some((out.len(), sign));
            }
            out += match &sign.text {
                Some(fraction) => fraction,
                None => text.get(sign.at.clone())?,
            };
            end = sign.at.end;
            before = Some(sign.size);
        }
        if let Some((start, _)) = power {
            end_power(&mut out, start);
        }
        // The columns of a table are further apart than the words of a fraction.
        let far = |two: &[&Sign]| two[1].from - two[0].to > two[0].size.max(two[1].size) * 0.9;
        if signs.windows(2).any(far) {
            return None;
        }
        let words: Vec<&str> = out.split_whitespace().collect();
        let out = words.join(" ");
        // The small letters above and below the others don't say which line this is.
        let size = signs.iter().map(|s| s.size).fold(0., f64::max);
        let y = signs.iter().find(|s| s.size > size * 0.9)?.y;
        (!out.is_empty()).then(|| Self {
            at,
            text: out,
            from: signs.iter().map(|s| s.from).fold(f64::INFINITY, f64::min),
            to: signs.iter().map(|s| s.to).fold(f64::NEG_INFINITY, f64::max),
            y,
            size,
        })
    }
}

fn end_power(out: &mut String, start: usize) {
    if has_steps(&out[start..]) {
        out.insert(start, '(');
        out.push(')');
    }
}

/// Does this power need brackets? "e^x−1" would be another number than "e^(x−1)".
pub fn has_steps(power: &str) -> bool {
    // The last one is a charge, as in "SO4^2−".
    let inside = power.trim_end().trim_end_matches(['+', '−', '-', '–']);
    let mut signs = inside.chars().skip(1);
    // Not in "^2,3" and "^6-9", which are the numbers of sources.
    let some = inside.contains(char::is_alphabetic);
    let is_whole = inside.starts_with('(') && inside.ends_with(')');
    let steps = signs.any(|c| "^+−=/·×<>→|".contains(c) || some && "-–,".contains(c));
    // "x^2n" could be x^2 times n.
    let after = inside.trim_start_matches(['+', '−', '-', '–']);
    let several = after.len() < inside.len() || after.starts_with(|c: char| c.is_ascii_digit());
    let steps = steps || some && several && after.chars().nth(1).is_some();
    steps && !is_whole && !inside.contains('\n')
}

/// "x + 1" needs brackets next to a "/", and below it "2a" does too: x/2a can be read as half of
/// x times a. "dy", "V_max" and "f(x)" don't.
fn in_brackets(side: &str, is_below: bool) -> String {
    let root = side.strip_prefix('√').is_some_and(|under| {
        under.chars().all(char::is_alphanumeric)
            || under.starts_with('(') && under.find(')') == Some(under.len() - 1)
    });
    if root && is_below {
        return side.into();
    }
    let mut depth = 0;
    let one = side.chars().all(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        c.is_alphanumeric() || "()[]^_.,!′'".contains(c) || depth > 0
    });
    let letters = side.trim_start_matches(|c: char| c.is_alphabetic() || c == '_');
    let number = side
        .chars()
        .all(|c| c.is_ascii_digit() || ".,^".contains(c));
    let function = letters.starts_with('(') && letters.find(')') == Some(letters.len() - 1);
    let single = side.chars().filter(|c| c.is_alphabetic()).count() == 1
        && side.starts_with(char::is_alphabetic);
    let safe = letters.is_empty() || number || function || single || side.starts_with('[');
    if one && (safe || !is_below) {
        side.into()
    } else {
        format!("({side})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page with these words, each with its place and size, and bars.
    fn page(words: &[(f64, f64, f64, &str)], bars: &[(f64, f64, f64)]) -> Vec<String> {
        let (mut text, mut signs) = (String::new(), vec![]);
        for (x, y, size, word) in words {
            for (i, c) in word.chars().enumerate() {
                let at = text.len()..text.len() + c.len_utf8();
                text.push(c);
                if c != ' ' {
                    let place = (x + i as f64 * size / 2., *y);
                    signs.push(Sign::new(at, place, size / 2., *size));
                }
            }
            text.push('\n');
        }
        let bar = |&(from, to, y): &(f64, f64, f64)| Bar { from, to, y };
        let found = find(&text, signs, bars.iter().map(bar).collect());
        found.into_iter().map(|f| f.text).collect()
    }

    #[test]
    fn a_fraction_is_written_on_one_line() {
        let f = |above, below, wide| {
            page(
                &[(0., 104., 10., above), (0., 91., 10., below)],
                &[(0., wide, 100.)],
            )
        };
        assert_eq!(f("dy", "dx", 10.), ["dy/dx"]);
        assert_eq!(f("a+b", "c+d", 15.), ["(a+b)/(c+d)"]);
        assert_eq!(f("xy", "2a", 10.), ["xy/(2a)"]);
        assert_eq!(f("12", "15", 10.), ["12/15"]);
        // A small one of a browser, where the bar is right below the "1".
        let small = [(0., 101.2, 10., "1"), (0., 92., 10., "2")];
        assert_eq!(page(&small, &[(0., 5., 100.)]), ["1/2"]);
        let underlined = [(0., 101.2, 10., "1"), (0., 90., 10., "2")];
        assert!(page(&underlined, &[(0., 5., 100.)]).is_empty());
        // The bar is too long, or it's the line below a word.
        assert!(f("dy", "dx", 30.).is_empty());
        let under = page(
            &[(0., 101., 10., "word"), (0., 88., 10., "next")],
            &[(0., 20., 100.)],
        );
        assert!(under.is_empty());
        // Two rows of a table.
        assert!(f("ab     5", "cd     6", 40.).is_empty());
    }

    #[test]
    fn a_fraction_can_have_others_and_roots_in_it() {
        let words = [
            (0., 113., 10., "a"),
            (0., 100., 10., "b"),
            (0., 87., 10., "c"),
            (0., 74., 10., "d"),
        ];
        let bars = [(0., 5., 109.), (-1., 6., 96.), (0., 5., 83.)];
        assert_eq!(page(&words, &bars), ["(a/b)/(c/d)"]);
        let root = [(0., 104., 10., "√a+b"), (7.5, 91., 10., "2")];
        assert_eq!(
            page(&root, &[(5., 20., 112.), (0., 20., 100.)]),
            ["(√(a+b))/2"]
        );
    }

    #[test]
    fn only_powers_with_steps_get_brackets() {
        for power in [
            "t−1", "1/2", "−1/2", "n-1", "i,j", "t=1", "2n", "−kt", "x^2",
        ] {
            assert!(has_steps(power), "{power}");
        }
        for power in ["2−", "−3", "2,3", "6–9", "(t−1)", "n", "10", "−x", "th"] {
            assert!(!has_steps(power), "{power}");
        }
    }
}
