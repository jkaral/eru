//! Maths that has a name when it is said, but is only a mark on the page: |x| is the absolute value,
//! f″ the second derivative, A⁻¹ the inverse matrix and Aᵀ the transpose.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    AbsoluteValue,
    SecondDerivative,
    InverseMatrix,
    Transpose,
    CrossProduct,
    DotProduct,
    OneToMany,
    ManyToMany,
}
use Mark::*;

const NAMES: [(&str, Mark); 15] = [
    ("absolute value", AbsoluteValue),
    ("modulus of", AbsoluteValue),
    ("second derivative", SecondDerivative),
    ("2nd derivative", SecondDerivative),
    ("matrix inverse", InverseMatrix),
    ("inverse matrix", InverseMatrix),
    ("inverse of a matrix", InverseMatrix),
    ("transpose", Transpose),
    ("transposed", Transpose),
    ("cross product", CrossProduct),
    ("vector product", CrossProduct),
    ("dot product", DotProduct),
    ("scalar product", DotProduct),
    ("one to many", OneToMany),
    ("many to many", ManyToMany),
];

/// Quantities that a page often has only as a sign, and how a student would type that.
const QUANTITIES: [(&str, &str); 9] = [
    ("activation energy", "E_a"),
    ("equilibrium constant", "K_eq"),
    ("gibbs free energy", "delta G"),
    ("gibbs energy", "delta G"),
    ("change in enthalpy", "delta H"),
    ("enthalpy change", "delta H"),
    ("change in entropy", "delta S"),
    ("entropy change", "delta S"),
    ("change in temperature", "delta T"),
];

/// Those of a search in small letters, with a space around each word.
pub fn asked(words: &str) -> Vec<Mark> {
    let mut out = vec![];
    for (name, mark) in NAMES {
        if has(words, name) && !out.contains(&mark) {
            out.push(mark);
        }
    }
    out
}

/// The signs of the quantities in such a search.
pub fn quantities(words: &str) -> impl Iterator<Item = &'static str> {
    let named = QUANTITIES.iter().filter(move |(name, _)| has(words, name));
    named.map(|(_, sign)| *sign)
}

/// Is a search nothing but one of these names?
pub fn is_name(words: &str) -> bool {
    let mut names = NAMES.iter().map(|(name, _)| name);
    let is_it = |name: &str| words.len() <= name.len() + 3 && has(words, name);
    names.any(|name| is_it(name)) || QUANTITIES.iter().any(|(name, _)| is_it(name))
}

/// Is this name in it, or more than one of them?
pub fn has(words: &str, name: &str) -> bool {
    words.contains(&format!(" {name} ")) || words.contains(&format!(" {name}s "))
}

/// Where one stands in a text.
pub fn find(text: &str, mark: Mark) -> Option<(usize, usize)> {
    match mark {
        AbsoluteValue => between_bars(text),
        SecondDerivative => derived_twice(text),
        InverseMatrix => behind_a_matrix(text, &["⁻¹", "^-1", "^{-1}", "^−1", "^{−1}"]),
        Transpose => behind_a_matrix(text, &["ᵀ", "^T", "^{T}", "^\\top", "^{\\top}", "ᵗ"]),
        CrossProduct => between_vectors(text, &["×", "\\times", "⨯"]),
        DotProduct => between_vectors(text, &["·", "•", "⋅", "\\cdot", "∙"]),
        OneToMany => ratio(text, &["1:N", "1:n", "1:M", "1:m", "1..*", "1-N", "1 : N"]),
        ManyToMany => ratio(
            text,
            &["M:N", "N:M", "m:n", "n:m", "M:M", "N:N", "M-N", "M : N"],
        ),
    }
}

/// "|x − 2|". The bars of a table have spaces or stand at the start of a line, and P(A|B) has one.
fn between_bars(text: &str) -> Option<(usize, usize)> {
    for (left, right) in [("\\left|", "\\right|"), ("\\lvert", "\\rvert"), ("∣", "∣")] {
        if let Some(from) = text.find(left)
            && let Some(long) = text[from + left.len()..].find(right)
            && long < 40
        {
            return Some((from, from + left.len() + long + right.len()));
        }
    }
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let at = start;
        start += line.len();
        if line.trim_start().starts_with('|') && line.trim_end().ends_with('|') {
            // One row of a table, or nothing but |x|.
            if line.matches('|').count() != 2 {
                continue;
            }
        }
        let bars: Vec<usize> = line.match_indices('|').map(|(at, _)| at).collect();
        for pair in bars.windows(2) {
            let inside = &line[pair[0] + 1..pair[1]];
            let is_maths = |c: char| c.is_alphanumeric() || " +-−*/^_(){}.²³".contains(c);
            let long = inside.chars().count();
            let opened = inside.matches('(').count() == inside.matches(')').count();
            let letters = inside.chars().filter(|c| c.is_alphabetic()).count();
            if (1..=12).contains(&long)
                && inside.trim() == inside
                && inside.chars().all(is_maths)
                && opened
                && letters <= 3
                && !line[..pair[0]].ends_with(char::is_alphanumeric)
            {
                return Some((at + pair[0], at + pair[1] + 1));
            }
        }
    }
    None
}

/// "a × b" and `\vec{a} \cdot \vec{b}`. "3 × 4" are numbers, "m × n" is the size of a matrix, and
/// "5 N·m" a unit.
fn between_vectors(text: &str, signs: &[&str]) -> Option<(usize, usize)> {
    signs.iter().find_map(|sign| {
        text.match_indices(sign).find_map(|(at, _)| {
            let end = at + sign.len();
            let from = vector_before(&text[..at])?;
            let to = end + vector(&text[end..])?;
            Some((from, to))
        })
    })
}

/// Where the vector that ends here starts.
fn vector_before(text: &str) -> Option<usize> {
    let short = text.trim_end_matches([' ', '}']);
    let start = short.trim_end_matches(|c: char| !(c.is_whitespace() || "$(=,+".contains(c)));
    let from = start.len();
    // `\vec a`
    let from = match start.trim_end().strip_suffix("\\vec") {
        Some(before) => before.len(),
        None => from,
    };
    // With no space, "N·m" is a unit.
    let is_apart = text.ends_with([' ', '}']) || text.ends_with(is_arrow);
    let before = text[..from].trim_end();
    let counted = before.ends_with(|c: char| c.is_ascii_digit());
    let long = vector(&text[from..])?;
    (is_apart && !counted && text[from + long..].trim().is_empty()).then_some(from)
}

/// The arrow or line that stands on a letter.
fn is_arrow(c: char) -> bool {
    matches!(
        c,
        '\u{20d0}'..='\u{20d7}' | '\u{302}' | '\u{304}' | '\u{305}'
    )
}

/// How long the vector at the start of this text is, with the spaces in front of it.
fn vector(text: &str) -> Option<usize> {
    let mut rest = text.trim_start_matches(' ');
    let mut open = 0;
    for command in [
        "\\vec",
        "\\mathbf",
        "\\overrightarrow",
        "\\hat",
        "\\boldsymbol",
        "\\bm",
    ] {
        if let Some(inside) = rest.strip_prefix(command) {
            rest = inside.trim_start_matches(' ');
            if let Some(inside) = rest.strip_prefix('{') {
                (rest, open) = (inside, 1);
            }
        }
    }
    let letter = rest.chars().next()?;
    ("abcdruvwxyABEFLPQprs".contains(letter)).then_some(())?;
    rest = rest[letter.len_utf8()..].trim_start_matches(is_arrow);
    if open > 0 {
        rest = rest.strip_prefix('}')?;
    }
    (!rest.starts_with(char::is_alphanumeric)).then_some(text.len() - rest.len())
}

/// "1:N" on its own.
fn ratio(text: &str, signs: &[&str]) -> Option<(usize, usize)> {
    let goes_on = |c: char| c.is_alphanumeric() || c == ':';
    signs.iter().find_map(|sign| {
        let places = text.match_indices(sign);
        let mut places = places.map(|(at, _)| (at, at + sign.len()));
        places.find(|(from, to)| {
            !text[..*from].ends_with(goes_on) && !text[*to..].starts_with(goes_on)
        })
    })
}

/// f″(x), f''(x), y″ and d²y/dx².
fn derived_twice(text: &str) -> Option<(usize, usize)> {
    let primes = ["″", "''", "′′", "’’"].iter().find_map(|prime| {
        text.match_indices(prime).find_map(|(at, _)| {
            let end = at + prime.len();
            let before = text[..at].chars().next_back()?;
            let alone = !text[..at - before.len_utf8()].ends_with(char::is_alphanumeric);
            let more = text[end..].starts_with(['\'', '′', '’']) || before == '\'';
            // 5″ are inches.
            (before.is_ascii_alphabetic() && alone && !more).then_some((at - 1, end))
        })
    });
    primes.or_else(|| {
        ["d²", "d^2", "d^{2}", "∂²", "\\partial^2", "\\partial^{2}"]
            .iter()
            .find_map(|sign| {
                text.match_indices(sign).find_map(|(at, _)| {
                    let rest = &text[at + sign.len()..];
                    let near: String = rest.chars().take(12).collect();
                    let is_one = near.contains("/d")
                        || near.contains("/∂")
                        || near.contains("}{d")
                        || near.contains("}{\\partial");
                    let alone = !text[..at].ends_with(char::is_alphanumeric);
                    (is_one && alone).then_some((at, at + sign.len()))
                })
            })
    })
}

/// A⁻¹ and Bᵀ, but not s⁻¹ and e^T. "K⁻¹" is a unit.
fn behind_a_matrix(text: &str, marks: &[&str]) -> Option<(usize, usize)> {
    marks.iter().find_map(|mark| {
        text.match_indices(mark).find_map(|(at, _)| {
            let is_matrix = |c: &char| matches!(c, 'A' | 'B' | 'P' | 'Q' | 'X');
            let end = at + mark.len();
            let is_in_brackets = text[..at].ends_with("AB)");
            text[..at].chars().next_back().filter(is_matrix)?;
            let alone = !text[..at - 1].ends_with(char::is_alphanumeric);
            let goes_on = text[end..].starts_with(|c: char| c.is_numeric());
            ((alone || is_in_brackets) && !goes_on).then_some((at - 1, end))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_found_by_their_names() {
        for (mark, yes, no) in [
            (
                AbsoluteValue,
                &[
                    "|x| is",
                    "é |x − 2| < 3",
                    "converges if |r|<1",
                    r"$\left|x\right|$",
                    r"\lvert x \rvert",
                    "∣x∣",
                ][..],
                &[
                    "| a | b |",
                    "|a|b|",
                    "P(A|B) = P(B|A)P(A)/P(B)",
                    "a || b",
                    "|---|---|",
                    "yes|no|maybe",
                ][..],
            ),
            (
                SecondDerivative,
                &["f″(x) > 0", "y'' = 2", "é d²y/dx²", r"\frac{d^2y}{dx^2}"],
                &[
                    "f'(x)",
                    "a 5″ pipe",
                    "'' quoted ''",
                    "d² is an area",
                    "f'''(x)",
                ],
            ),
            (
                InverseMatrix,
                &["A⁻¹ exists", "$A^{-1}$", "= X^-1 b"],
                &["8.3 J K⁻¹", "s⁻¹", "x⁻¹", "A⁻¹⁰", "DNA⁻¹"],
            ),
            (
                Transpose,
                &["Aᵀ swaps", "$A^T$", r"$B^{\top}$"],
                &["e^T", "AT"],
            ),
            (
                CrossProduct,
                &[
                    "a × b",
                    "é τ = r × F",
                    r"$\vec{a} \times \vec{b}$",
                    r"\vec a \times \vec b",
                    "a⃗ × b⃗",
                    "(u × v)",
                ],
                &[
                    "3 × 4",
                    "an m × n matrix",
                    "6.6 × 10",
                    "× b",
                    "a ×",
                    "×",
                    "cat × dog",
                    "2 a × b",
                ],
            ),
            (
                DotProduct,
                &["a · b = 0", r"$\mathbf{a} \cdot \mathbf{b}$", "W = F · d"],
                &[
                    "5 N·m",
                    "J·s",
                    "5 A · s",
                    "Monday · Tuesday",
                    "a · 3",
                    "é · é",
                ],
            ),
            (
                OneToMany,
                &["a 1:N relation", "(1:n)", "é 1..*"],
                &["11:N", "1:Nitrogen", "1:2"],
            ),
            (ManyToMany, &["an M:N relation"], &["DM:N", "3:4"]),
        ] {
            for text in yes {
                let (from, to) = find(text, mark).unwrap_or_else(|| panic!("{mark:?} in {text}"));
                assert!(from < to && text.get(from..to).is_some(), "{text}");
            }
            for text in no {
                assert_eq!(find(text, mark), None, "{mark:?} in {text}");
            }
        }
        assert_eq!(asked(" the second derivatives of f "), [SecondDerivative]);
        assert_eq!(asked(" a second look "), []);
        assert_eq!(quantities(" gibbs free energy ").next(), Some("delta G"));
    }
}
