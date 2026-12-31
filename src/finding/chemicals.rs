//! "Glucose" on a page is often only C₆H₁₂O₆, and "sodium" is Na⁺. Such pages come behind those
//! with the name itself.

/// Names, and their formulas in small letters.
const NAMES: [(&str, &[&str]); 45] = [
    ("water", &["h2o"]),
    ("hydrogen", &["h2"]),
    ("oxygen", &["o2"]),
    ("nitrogen", &["n2"]),
    ("chlorine", &["cl2"]),
    ("bromine", &["br2"]),
    ("iodine", &["i2"]),
    ("ozone", &["o3"]),
    ("hydrogen peroxide", &["h2o2"]),
    ("glucose", &["c6h12o6"]),
    ("fructose", &["c6h12o6"]),
    ("sucrose", &["c12h22o11"]),
    ("ethanol", &["c2h5oh", "ch3ch2oh"]),
    ("methanol", &["ch3oh"]),
    ("ethane", &["c2h6"]),
    ("propane", &["c3h8"]),
    ("butane", &["c4h10"]),
    ("ethene", &["c2h4"]),
    ("ethylene", &["c2h4"]),
    ("benzene", &["c6h6"]),
    ("acetic acid", &["ch3cooh"]),
    ("ethanoic acid", &["ch3cooh"]),
    ("nitric acid", &["hno3"]),
    ("carbonic acid", &["h2co3"]),
    ("phosphoric acid", &["h3po4"]),
    ("calcium carbonate", &["caco3"]),
    ("copper sulfate", &["cuso4"]),
    ("copper sulphate", &["cuso4"]),
    ("silver nitrate", &["agno3"]),
    ("potassium permanganate", &["kmno4"]),
    ("sodium", &["na^+"]),
    ("potassium", &["k^+"]),
    ("calcium", &["ca^2+"]),
    ("magnesium", &["mg^2+"]),
    ("chloride", &["cl^-"]),
    ("hydronium", &["h3o^+"]),
    ("proton", &["h^+"]),
    ("hydrogen ion", &["h^+"]),
    ("hydroxide", &["oh^-"]),
    ("ammonium", &["nh4^+"]),
    ("nitrate", &["no3^-"]),
    ("sulfate", &["so4^2-"]),
    ("phosphate", &["po4^3-"]),
    ("carbonate", &["co3^2-"]),
    ("bicarbonate", &["hco3^-"]),
];

/// The formulas of what a search names. "Sodium chloride" has a formula of its own, so it asks for
/// neither ion.
pub fn asked(query: &str) -> Vec<&'static str> {
    let words: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let has = |at: usize, name: &str| {
        let parts = name.split(' ').count();
        words
            .get(at..at + parts)
            .is_some_and(|w| w.join(" ") == name)
    };
    let mut out = vec![];
    let mut at = 0;
    while at < words.len() {
        // The longest first: "hydrogen peroxide" is no hydrogen.
        let found = NAMES.iter().filter(|(name, _)| has(at, name));
        let found = found.max_by_key(|(name, _)| name.len());
        let Some((name, formulas)) = found else {
            at += 1;
            continue;
        };
        let next = at + name.split(' ').count();
        let is_one = !name.contains(' ');
        let is_near = |at: Option<usize>| {
            let word = at.and_then(|at| words.get(at));
            word.is_some_and(|w| is_compound(w))
        };
        // "Lead nitrate" is no nitrate alone.
        if !(is_one && (is_near(at.checked_sub(1)) || is_near(Some(next)))) {
            out.extend(formulas.iter().copied());
        }
        at = next;
    }
    out
}

/// Can this be the other half of the name of a compound?
fn is_compound(word: &str) -> bool {
    [
        "acid", "monoxide", "dioxide", "oxide", "lead", "silver", "copper", "iron",
    ]
    .contains(&word)
        || NAMES
            .iter()
            .any(|(name, f)| *name == word && f[0].contains('^'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chemical_is_found_by_its_formula() {
        for (query, wanted) in [
            ("glucose", &["c6h12o6"][..]),
            ("the sodium pump", &["na^+"]),
            ("Hydrogen peroxide", &["h2o2"]),
            ("sodium chloride", &[]),
            ("calcium carbonate", &["caco3"]),
            ("waterfall", &[]),
            ("", &[]),
            ("é", &[]),
        ] {
            assert_eq!(asked(query), wanted, "{query}");
        }
    }
}
