//! "5 amps" and "5 A", "30 degrees" and "30°", "10 meters per second" and "10 m/s": people type the
//! name of a unit, and the page has its sign, or the other way around.

use super::{as_unit, in_number, is_digit_or_point, is_unit};

/// Units whose sign is one capital letter: "5 a day" are no amperes. Then their names.
const CAPITALS: [(&str, &[&str]); 8] = [
    ("A", &["amp", "amps", "ampere", "amperes"]),
    ("C", &["coulomb", "coulombs"]),
    ("F", &["farad", "farads"]),
    ("H", &["henries", "henrys"]),
    ("T", &["tesla", "teslas"]),
    ("Wb", &["weber", "webers"]),
    ("Bq", &["becquerel", "becquerels"]),
    ("Sv", &["sievert", "sieverts"]),
];
const DEGREES: [&str; 3] = ["degree", "degrees", "deg"];
const DEGREE_SIGNS: [&str; 7] = [
    "°",
    "º",
    "^\\circ",
    "^{\\circ}",
    "^{\\degree}",
    "\\degree",
    "\\circ",
];
/// Speeds that have a short name of their own.
const SPEEDS: [(&str, &str, &str); 6] = [
    ("mph", "mi", "h"),
    ("kph", "km", "h"),
    ("kmh", "km", "h"),
    ("rpm", "rev", "min"),
    ("bpm", "beat", "min"),
    ("fps", "ft", "s"),
];

/// A number and what it counts.
#[derive(Debug, PartialEq)]
pub struct Amount {
    number: String,
    unit: Unit,
    /// "5A" can be the name of a question, so it only asks for the name of the unit.
    by_name: bool,
}

#[derive(Debug, PartialEq, Clone)]
enum Unit {
    Capital(&'static str),
    Degrees,
    Percent,
    /// "m" and 2 for square meters.
    Power(String, u8),
    /// Something for each of something else, and the power of that: "m", "s" and 2.
    Per(String, String, u8),
}

/// Those of a search.
pub fn asked(query: &str) -> Vec<Amount> {
    let mut out = vec![];
    for (from, number) in numbers(query) {
        if let Some((_, unit, by_name)) = unit_at(&query[from + number.len()..]) {
            out.push(Amount {
                number: number.into(),
                unit,
                by_name,
            });
        }
    }
    out
}

/// Where it stands in a text.
pub fn find(text: &str, asked: &Amount) -> Option<(usize, usize)> {
    text.match_indices(&asked.number).find_map(|(from, _)| {
        let end = from + asked.number.len();
        if is_inside(&text[..from]) {
            return None;
        }
        let (long, unit, by_name) = unit_at(&text[end..])?;
        let is_sign = matches!(unit, Unit::Capital(_)) && !by_name;
        let fits = unit == asked.unit && !(is_sign && !asked.by_name);
        // "Question 5A" and "Room 5A"
        let is_label = is_sign && long == 1 && text[..from].trim_end().ends_with(is_letter);
        (fits && !(is_label && is_named(&text[..from]))).then_some((from, end + long))
    })
}

fn is_letter(c: char) -> bool {
    c.is_alphabetic()
}

/// Is what stands in front of a number the kind of thing that has parts A and B?
fn is_named(before: &str) -> bool {
    let word = before.trim_end().rsplit(|c: char| !c.is_alphabetic());
    let word = word.into_iter().next().unwrap_or_default().to_lowercase();
    super::labels::is_name(&word)
        || [
            "room", "part", "section", "chapter", "class", "unit", "page",
        ]
        .contains(&word.as_str())
}

/// Does a number or a name go on here?
pub fn is_inside(before: &str) -> bool {
    in_number(before) || before.ends_with(|c: char| c.is_alphanumeric())
}

fn numbers(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let from = at + text[at..].find(|c: char| c.is_ascii_digit())?;
            let run = &text[from..];
            let end = run.find(|c| !is_digit_or_point(c)).unwrap_or(run.len());
            let number = run[..end].trim_end_matches(['.', ',']);
            at = from + end;
            if !is_inside(&text[..from]) {
                return Some((from, number));
            }
        }
    })
}

/// The unit right behind a number: how far it goes, and whether its name is written.
fn unit_at(text: &str) -> Option<(usize, Unit, bool)> {
    let after = skip(text);
    let far = |rest: &str| text.len() - rest.len();
    for sign in DEGREE_SIGNS {
        if let Some(rest) = after.strip_prefix(sign) {
            return Some((far(rest), Unit::Degrees, false));
        }
    }
    for (sign, by_name) in [
        ("%", false),
        ("\\%", false),
        ("percent", true),
        ("per cent", true),
    ] {
        if let Some(rest) = after.strip_prefix(sign) {
            return Some((far(rest), Unit::Percent, by_name));
        }
    }
    if let Some((unit, power, rest)) = raised(after) {
        return Some((far(rest), Unit::Power(unit, power), false));
    }
    let (word, rest) = word(after);
    let lower = word.to_lowercase();
    if let Some((_, above, below)) = SPEEDS.iter().find(|(short, ..)| *short == lower) {
        let per = Unit::Per(above.to_string(), below.to_string(), 1);
        return Some((far(rest), per, false));
    }
    if let Some((below, power, rest)) = for_each(rest)
        && let Some(above) = counted(&lower)
    {
        return Some((far(rest), Unit::Per(above, below, power), false));
    }
    if DEGREES.contains(&lower.as_str()) {
        return Some((far(rest), Unit::Degrees, true));
    }
    let (sign, names) =
        (CAPITALS.iter()).find(|(sign, names)| *sign == word || names.contains(&lower.as_str()))?;
    // "5 A-levels" and "5 C's"
    let ends = !rest.starts_with(['-', '\'', '’', '+', '#', '_', '^']);
    let by_name = names.contains(&lower.as_str());
    let is_alone = !rest.starts_with(|c: char| c.is_alphanumeric());
    ((ends || by_name) && is_alone).then_some((far(rest), Unit::Capital(sign), by_name))
}

/// "m²", "cm^3", "square meters", "cubic centimeters" and "cc".
fn raised(text: &str) -> Option<(String, u8, &str)> {
    let (first, rest) = word(text);
    let power = match first.to_lowercase().as_str() {
        "square" | "sq" => 2,
        "cubic" | "cu" => 3,
        "cc" | "ccm" => return Some(("cm".into(), 3, rest)),
        _ => 1,
    };
    let (unit, power, rest) = if power > 1 {
        let (unit, rest) = word(skip(rest.strip_prefix('.').unwrap_or(rest)));
        (unit, power, rest)
    } else {
        let (power, rest) = power_at(rest)?;
        (first, u8::try_from(power).ok()?, rest)
    };
    let unit = counted(&unit.to_lowercase())?;
    // Of a time nobody says the area: "10 s^2" is part of a sum.
    let is_length = ["m", "cm", "mm", "km", "dm", "nm", "μm", "ft", "mi"].contains(&unit.as_str());
    let goes_on = rest.starts_with(['/', '^']) || rest.starts_with(|c: char| c.is_alphanumeric());
    (is_length && power > 1 && !goes_on).then_some((unit, power, rest))
}

/// "/s", " per second", "/s²" and " s^{-2}": of what, its power, and the rest of the text.
fn for_each(text: &str) -> Option<(String, u8, &str)> {
    let after = skip(text);
    let front = (after.strip_prefix('/')).or_else(|| after.strip_prefix("per "));
    if let Some(front) = front {
        let (mut below, mut rest) = word(skip(front));
        let mut power = match below.to_lowercase().as_str() {
            "square" => 2,
            "cubic" => 3,
            _ => 1,
        };
        if power > 1 {
            (below, rest) = word(skip(rest));
        } else if let Some((written, end)) = power_at(rest)
            && written > 0
        {
            (power, rest) = (written.unsigned_abs(), end);
        }
        return Some((each(below)?, power, rest));
    }
    let (below, rest) = word(after);
    let (power, rest) = power_at(rest)?;
    (power < 0).then_some((each(below)?, power.unsigned_abs(), rest))
}

/// "²", "^2", "^{-1}", "⁻¹" or " squared".
fn power_at(text: &str) -> Option<(i8, &str)> {
    const POWERS: [(&str, i8); 6] = [
        (" squared", 2),
        (" cubed", 3),
        ("²", 2),
        ("³", 3),
        ("2", 2),
        ("3", 3),
    ];
    let text = text.strip_prefix('}').unwrap_or(text);
    for (sign, power) in POWERS {
        if let Some(rest) = text.strip_prefix(sign) {
            return Some((power, rest));
        }
    }
    let small = |c: &str| ["¹", "²", "³"].iter().position(|s| *s == c);
    if let Some(rest) = text.strip_prefix('⁻') {
        let sign = rest.chars().next()?;
        let power = small(sign.encode_utf8(&mut [0; 4]))? as i8 + 1;
        return Some((-power, &rest[sign.len_utf8()..]));
    }
    let rest = text.strip_prefix('^')?;
    let inside = rest.strip_prefix('{').unwrap_or(rest);
    let digits = inside.strip_prefix(['-', '−']).unwrap_or(inside);
    let power = digits.chars().next()?.to_digit(10).filter(|n| *n < 4)? as i8;
    let end = &digits[1..];
    let end = match inside.len() < rest.len() {
        true => end.strip_prefix('}')?,
        false => end,
    };
    let is_below = digits.len() < inside.len();
    Some((if is_below { -power } else { power }, end))
}

/// What is counted: "m" for "meters". Words that are no unit count nothing.
fn counted(word: &str) -> Option<String> {
    let short = match word {
        "mile" | "miles" | "mi" => "mi",
        "feet" | "foot" => "ft",
        "revolution" | "revolutions" | "rev" | "revs" => "rev",
        "beat" | "beats" => "beat",
        "newton" => "n",
        _ => return Some(as_unit(word)).filter(|unit| is_unit(unit)),
    };
    Some(short.into())
}

/// Of what each: "s" for "second".
fn each(word: &str) -> Option<String> {
    match word.to_lowercase().as_str() {
        "second" | "sec" => Some("s".into()),
        "hr" => Some("h".into()),
        lower => counted(lower),
    }
}

/// The letters at the start, and the rest.
fn word(text: &str) -> (&str, &str) {
    text.split_at(text.find(|c: char| !is_letter(c)).unwrap_or(text.len()))
}

/// The text without spaces and what LaTeX puts between a number and its unit.
pub fn skip(mut text: &str) -> &str {
    const BETWEEN: [&str; 15] = [
        " ", "\u{a0}", "\u{2009}", "\u{202f}", "~", "$", "{", "}", "\\,", "\\;", "\\ ", "\\text",
        "\\mathrm", "\\rm", "\\cdot",
    ];
    while let Some(rest) = BETWEEN.iter().find_map(|sign| text.strip_prefix(sign)) {
        text = rest;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_is_found_by_its_name_and_by_its_sign() {
        for (query, text, yes) in [
            ("5 amps", "a current of 5 A flows", true),
            ("5amps", "I = 5A.", true),
            ("5 amperes", r"$I = 5\,\text{A}$", true),
            ("5 amps", r"$I = 5 \mathrm{~A}$", true),
            ("5 A", "a current of 5 amps", true),
            ("5 amps", "a fuse of 5 amperes", true),
            ("5 amps", "take 5 a day", false),
            ("5 amps", "Question 5A", false),
            ("5 amps", "in room 5A", false),
            ("5 amps", "she has 5 A-levels", false),
            ("5 amps", "1.5 A and 15 A, 5 Apples", false),
            ("1.5 amps", "about 1.5 A", true),
            ("2 coulombs", "a charge of 2 C", true),
            ("3 teslas", "a field of 3 T", true),
            ("30 degrees", "an angle of 30°", true),
            ("30 degrees", r"$\theta = 30^\circ$", true),
            ("30 degrees", r"$\theta = 30^{\circ}$", true),
            ("30°", "turned 30 degrees", true),
            ("30 degrees", "30 people, 130°", false),
            ("10 meters per second", "goes 10 m/s", true),
            ("10 metres per second", r"$10\,\text{m/s}$", true),
            ("10 m/s", "10 meters per second", true),
            ("10m/s", "10 m s⁻¹", true),
            ("10 m/s", r"$10 \text{ m s}^{-1}$", true),
            ("10 m/s", "falls at 10 m/s²", false),
            ("9.8 meters per second squared", "g = 9.8 m/s²", true),
            ("9.8 meters per second squared", "g = 9.8 m/s^2", true),
            ("9.8 meters per second squared", r"$9.8\,m/s^{2}$", true),
            ("9.8 m/s^2", "9.8 m s^-2", true),
            ("60 miles per hour", "at 60 mph", true),
            ("60 km/h", "at 60 kilometers per hour", true),
            ("18 grams per mole", "water has 18 g/mol", true),
            ("1 gram per cubic centimeter", "water has 1 g/cm³", true),
            ("300 rpm", "300 revolutions per minute", true),
            ("5 grams", "5 g/mol", false),
            ("5 square meters", "a room of 5 m²", true),
            ("5 square meters", r"$5\,\text{m}^2$", true),
            ("5 m^2", "a room of 5 square metres", true),
            ("5 sq ft", "a room of 5 ft²", true),
            ("10 cubic centimeters", "a cube of 10 cm³", true),
            ("10 cm3", "take 10 cc of it", true),
            ("5 square meters", "5 m, 15 m², 5 m³", false),
            ("20 percent", "rose by 20%", true),
            ("20%", "rose by 20 per cent", true),
            ("20 percent", r"rose by $20\%$", true),
            ("20 percent", "20 people, 120%", false),
        ] {
            let found = asked(query).iter().any(|a| find(text, a).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        for words in ["5 apples per week", "5 a day", "chapter 5", "x5 A", "", "5"] {
            assert!(asked(words).is_empty(), "{words}");
        }
        let text = r"é $5\,\text{A}$ is it";
        let (from, to) = find(text, &asked("5 amps")[0]).unwrap();
        assert_eq!(&text[from..to], r"5\,\text{A");
    }
}
