//! "Carbon-14" and ¹⁴C are one isotope. This is the one with the name of the element; `isotope_of`
//! has those with its symbol.

/// Name, symbol, and the lightest and heaviest one that someone would look up. "Iron 2" is an ion.
const ELEMENTS: [(&str, &str, u32, u32); 41] = [
    ("hydrogen", "h", 1, 3),
    ("helium", "he", 3, 4),
    ("lithium", "li", 6, 7),
    ("beryllium", "be", 7, 10),
    ("boron", "b", 10, 11),
    ("carbon", "c", 11, 14),
    ("nitrogen", "n", 13, 15),
    ("oxygen", "o", 15, 18),
    ("fluorine", "f", 18, 19),
    ("neon", "ne", 20, 22),
    ("sodium", "na", 22, 24),
    ("magnesium", "mg", 24, 28),
    ("aluminum", "al", 26, 28),
    ("aluminium", "al", 26, 28),
    ("silicon", "si", 28, 32),
    ("phosphorus", "p", 30, 33),
    ("sulfur", "s", 32, 36),
    ("chlorine", "cl", 35, 37),
    ("argon", "ar", 36, 41),
    ("potassium", "k", 39, 42),
    ("calcium", "ca", 40, 48),
    ("iron", "fe", 52, 60),
    ("cobalt", "co", 56, 60),
    ("nickel", "ni", 56, 64),
    ("copper", "cu", 60, 67),
    ("krypton", "kr", 78, 92),
    ("rubidium", "rb", 82, 87),
    ("strontium", "sr", 84, 90),
    ("technetium", "tc", 95, 99),
    ("iodine", "i", 121, 135),
    ("xenon", "xe", 124, 140),
    ("cesium", "cs", 131, 137),
    ("caesium", "cs", 131, 137),
    ("barium", "ba", 130, 144),
    ("lead", "pb", 202, 214),
    ("polonium", "po", 208, 218),
    ("radon", "rn", 219, 222),
    ("radium", "ra", 223, 228),
    ("thorium", "th", 227, 234),
    ("uranium", "u", 232, 239),
    ("plutonium", "pu", 238, 242),
];
/// Hydrogen's have names of their own.
const HYDROGEN: [(&str, u32); 2] = [("deuterium", 2), ("tritium", 3)];

/// Names of an element, and the mass.
#[derive(Debug, Clone, PartialEq)]
pub struct Isotope {
    symbol: &'static str,
    mass: u32,
}

impl Isotope {
    /// "^14c", as `isotope_of` has it.
    pub fn formula(&self) -> String {
        format!("^{}{}", self.mass, self.symbol)
    }
}

/// Those that a search names, and those it has as a formula.
pub fn asked(query: &str, formulas: &[String]) -> Vec<Isotope> {
    let named = all(query).map(|(_, one)| one);
    let written = formulas.iter().filter_map(|formula| {
        let formula = formula.strip_prefix('^')?;
        let (mass, symbol) = formula.split_at(formula.find(|c: char| !c.is_ascii_digit())?);
        let mass = mass.parse().ok()?;
        let (_, symbol, ..) = element(mass, |_, s| s == symbol)?;
        Some(Isotope { symbol, mass })
    });
    named.chain(written).collect()
}

/// "Carbon 14" is no 14 of something.
pub fn is_one(name: &str, mass: u32) -> bool {
    element(mass, |n, _| name.eq_ignore_ascii_case(n)).is_some()
}

/// Where its name stands in a text.
pub fn find(text: &str, asked: &Isotope) -> Option<(usize, usize)> {
    all(text).find(|(_, one)| one == asked).map(|(at, _)| at)
}

fn element(
    mass: u32,
    is_it: impl Fn(&str, &str) -> bool,
) -> Option<(&'static str, &'static str, u32, u32)> {
    let mut all = ELEMENTS.iter();
    all.find(|(name, symbol, least, most)| (*least..=*most).contains(&mass) && is_it(name, symbol))
        .copied()
}

/// "Carbon 14", "carbon-14" and "tritium", with where each one stands.
fn all(text: &str) -> impl Iterator<Item = ((usize, usize), Isotope)> {
    let mut end = 0;
    text.split(|c: char| !c.is_alphabetic())
        .filter_map(move |word| {
            let from = end + text[end..].find(word).unwrap_or(0);
            let to = from + word.len();
            end = to;
            let named = HYDROGEN.iter().find(|(n, _)| word.eq_ignore_ascii_case(n));
            if let Some(&(_, mass)) = named {
                return Some(((from, to), Isotope { symbol: "h", mass }));
            }
            let rest = text[to..].strip_prefix([' ', '\u{a0}', '-', '‑', '–'])?;
            let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let mass = rest[..digits].parse().ok()?;
            let rest = &rest[digits..];
            // "Carbon 14%" and "iron 56.5" are amounts.
            let is_more = rest.starts_with(|c: char| c.is_alphanumeric() || c == '%')
                || rest.starts_with(['.', ','])
                    && rest[1..].starts_with(|c: char| c.is_ascii_digit());
            let (_, symbol, ..) = element(mass, |name, _| word.eq_ignore_ascii_case(name))?;
            (!is_more).then_some(((from, text.len() - rest.len()), Isotope { symbol, mass }))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_isotope_is_one_with_a_mass_it_can_have() {
        for (text, wanted) in [
            ("carbon 14", "^14c"),
            ("é Carbon-14 dating", "^14c"),
            ("uranium 235.", "^235u"),
            ("Tritium", "^3h"),
        ] {
            let found = asked(text, &[]);
            assert_eq!(found.len(), 1, "{text}");
            assert_eq!(found[0].formula(), wanted);
            let (from, to) = find(text, &found[0]).unwrap();
            assert!(text[from..to].len() > 6, "{text}");
        }
        for text in [
            "iron 2",
            "14 carbon",
            "carbon 14%",
            "oxygen 16.5 g",
            "carbon 140",
            "lead 5",
            "",
        ] {
            assert_eq!(asked(text, &[]), [], "{text}");
        }
        assert_eq!(asked("14C", &["^14c".into()]), asked("carbon 14", &[]));
    }
}
