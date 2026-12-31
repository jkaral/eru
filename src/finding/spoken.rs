//! "10 to the power of 6" is 10⁶ on the page, "x greater than 5" is x > 5 and "dy over dx" dy/dx: a
//! search that says maths in words, with the signs for it.

/// Words between two sides, the longest first, and their sign.
const SIGNS: [(&str, &str); 22] = [
    (" to the power of ", "^"),
    (" to the power ", "^"),
    (" raised to the ", "^"),
    (" raised to ", "^"),
    (" to the ", "^"),
    (" is greater than or equal to ", " >= "),
    (" greater than or equal to ", " >= "),
    (" is less than or equal to ", " <= "),
    (" less than or equal to ", " <= "),
    (" is greater than ", " > "),
    (" greater than ", " > "),
    (" is bigger than ", " > "),
    (" bigger than ", " > "),
    (" is less than ", " < "),
    (" less than ", " < "),
    (" is smaller than ", " < "),
    (" smaller than ", " < "),
    (" is not equal to ", " != "),
    (" not equal to ", " != "),
    (" is equal to ", " = "),
    (" equals ", " = "),
    (" over ", "/"),
];

/// What a search says, in signs.
pub fn in_signs(query: &str) -> Vec<String> {
    let words: Vec<&str> = query.split_whitespace().collect();
    let words = words.join(" ").to_lowercase();
    let mut out: Vec<String> = vec![];
    let mut taken = vec![];
    for (said, sign) in SIGNS {
        for (at, _) in words.match_indices(said) {
            let end = at + said.len();
            // "Is less than" has "less than" in it.
            if taken.iter().any(|(from, to)| at < *to && end > *from) {
                continue;
            }
            let before = words[..at].rsplit(' ').next().unwrap_or_default();
            let after = words[end..].split(' ').next().unwrap_or_default();
            let after = after.trim_matches(|c: char| "?!.,)".contains(c));
            if let Some(formula) = formula(before, sign, after) {
                taken.push((at, end));
                out.push(formula);
            }
        }
    }
    out
}

fn formula(before: &str, sign: &str, after: &str) -> Option<String> {
    let is_number = |side: &str| {
        let digits = side.trim_start_matches(['-', '−']);
        let is_part = |c: char| c.is_ascii_digit() || c == '.';
        digits.starts_with(|c: char| c.is_ascii_digit()) && digits.chars().all(is_part)
    };
    // "A" is a word, and "e" and "x" are what people raise.
    let is_name = |side: &str| side.chars().count() == 1 && side != "a" && side != "i";
    let is_name = |side: &str| is_name(side) && side.chars().all(char::is_alphabetic);
    let fits = match sign {
        "^" => {
            let after = ["th", "nd", "rd", "st"]
                .iter()
                .find_map(|end| after.strip_suffix(end).filter(|n| is_number(n)))
                .unwrap_or(after);
            let fits = (is_number(before) || is_name(before))
                && (is_number(after) || is_name(after) || after == "-x");
            return fits.then(|| format!("{before}^{after}"));
        }
        "/" => {
            let is_side = |side: &str| {
                let letters = side.strip_prefix('d').unwrap_or(side);
                is_name(side) || letters.len() < side.len() && is_name(letters)
            };
            is_side(before) && is_side(after)
        }
        _ => is_name(before) && is_number(after),
    };
    fits.then(|| format!("{before}{sign}{after}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maths_in_words_becomes_signs() {
        for (query, wanted) in [
            ("10 to the power of 6", &["10^6"][..]),
            ("e to the x", &["e^x"]),
            ("what is 2 to the 10th?", &["2^10"]),
            ("10 to the -5", &["10^-5"]),
            ("x is greater than or equal to 5", &["x >= 5"]),
            ("p less than 0.05", &["p < 0.05"]),
            ("x is not equal to 0", &["x != 0"]),
            ("x equals -3 and y equals 2", &["x = -3", "y = 2"]),
            ("dy over dx", &["dy/dx"]),
            ("from 5 to the end", &[]),
            ("a to the 5", &[]),
            ("control over it", &[]),
            ("less than", &[]),
            ("greater than five", &[]),
            ("é to the ", &[]),
            ("", &[]),
        ] {
            assert_eq!(in_signs(query), wanted, "{query}");
        }
    }
}
