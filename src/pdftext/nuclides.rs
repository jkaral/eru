//! ²³⁸₉₂U has two small numbers in front, and nothing in the PDF says what they belong to.

use crate::finding::protons;

/// "238_92U", or with a new line between the two, as "^238_92 U". The lower number says which
/// element it is, so nothing else looks like that.
pub fn marked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (at, sign) in text.match_indices(['_', '\n']) {
        let before = &text[done..at];
        let number = before.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (front, mass) = before.split_at(number);
        let behind = &text[at + sign.len()..];
        let Some((count, element, gap)) = nucleus(behind) else {
            continue;
        };
        let fits = mass.parse::<usize>().is_ok_and(|m| {
            // Hydrogen can do without a neutron, and no nucleus has more than two for each proton.
            (count.max(1)..=3 * count.max(1)).contains(&m)
        });
        let alone = !front.ends_with(|c: char| c.is_alphanumeric() || ".,_-".contains(c));
        // A list can have a 12 above its "6 C".
        if !fits || !alone || sign == "\n" && gap {
            continue;
        }
        let marked = front.ends_with('^');
        out += front;
        out += &format!("{}{mass}_{count} {element}", if marked { "" } else { "^" });
        let written = behind.len()
            - behind
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .len();
        done = at + sign.len() + written + usize::from(gap) + element.len();
    }
    out + &text[done..]
}

/// The 92 and "U" of "92U", and whether there is a space between them.
fn nucleus(text: &str) -> Option<(usize, &str, bool)> {
    let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let count: usize = text[..text.len() - rest.len()].parse().ok()?;
    let element = rest.strip_prefix(' ').unwrap_or(rest);
    let gap = element.len() < rest.len();
    let end = element.find(|c: char| !c.is_ascii_alphabetic());
    let element = &element[..end.unwrap_or(element.len())];
    let typed = element.starts_with(|c: char| c.is_ascii_uppercase())
        && !element[1..].contains(|c: char| c.is_ascii_uppercase());
    let same = typed && protons(&element.to_ascii_lowercase()) == Some(count);
    same.then_some((count, element, gap))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nucleus_keeps_both_of_its_numbers() {
        for (printed, text) in [
            (
                "238\n92U → 234_90Th + 4_2He",
                "^238_92 U → ^234_90 Th + ^4_2 He",
            ),
            ("so 14_6 C and ^14_6C.", "so ^14_6 C and ^14_6 C."),
            ("so 1_1H", "so ^1_1 H"),
        ] {
            assert_eq!(marked(printed), text);
        }
        for text in [
            "12\n6 C is",
            "14_7C",
            "1010_2He",
            "a_6C and 2.14_6C",
            "x_2 + 4\n2 Hello, 4\n2Hello",
            "é 4\n",
            "^14_6 C",
        ] {
            assert_eq!(marked(text), text);
        }
    }
}
