//! "Ninety degrees" and "twenty-five percent" in a search, where pages have 90° and 25%.

use super::places::NUMBERS;

const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// The search with digits for its numbers up to a hundred.
pub fn with_digits(query: &str) -> String {
    let mut out: Vec<String> = vec![];
    // "Twenty five" is one number, and "one hundred" is.
    let mut tens: Option<usize> = None;
    for word in query.replace('-', " ").split_whitespace() {
        let lower = word.to_ascii_lowercase();
        let small = (1..).zip(NUMBERS).find(|(_, (many, ..))| lower == *many);
        let small: Option<usize> = small.map(|(n, _)| n);
        if let (Some(before), Some(n @ 1..=9)) = (tens, small) {
            out.pop();
            out.push((before + n).to_string());
            tens = None;
            continue;
        }
        tens = TENS.iter().position(|t| lower == *t).map(|t| 20 + 10 * t);
        if lower == "hundred" {
            // "Two hundred" stays: a hundred of something else would come out.
            match out.last().map(String::as_str) {
                Some("1" | "a") => {
                    out.pop();
                    out.push("100".into());
                }
                _ => out.push(word.into()),
            }
            continue;
        }
        out.push(match tens.or(small) {
            Some(number) => number.to_string(),
            None => word.into(),
        });
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_words_become_digits() {
        for (query, wanted) in [
            ("twenty percent", "20 percent"),
            ("Ninety degree angle", "90 degree angle"),
            ("twenty-five amps", "25 amps"),
            ("thirty one ohms", "31 ohms"),
            ("twenty twelve", "20 12"),
            ("a hundred percent", "100 percent"),
            ("two hundred volts", "2 hundred volts"),
            ("5 m/s", "5 m/s"),
            ("é", "é"),
            ("", ""),
        ] {
            assert_eq!(with_digits(query), wanted, "{query}");
        }
    }
}
