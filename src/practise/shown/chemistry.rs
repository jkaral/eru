//! "\ce{2H2 + O2 -> 2H2O}" is how people write chemistry in LaTeX. It is short for something the
//! part that draws formulas knows.

/// The same formula without "\ce". None when there is something in it that eru doesn't know.
pub fn written_out(latex: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = latex;
    while let Some((before, after)) = rest.split_once("\\ce{") {
        let mut open = 1;
        let end = after.find(|c| {
            open += i32::from(c == '{') - i32::from(c == '}');
            open == 0
        })?;
        out += before;
        out += &equation(&after[..end])?;
        rest = &after[end + 1..];
    }
    Some(out + rest)
}

fn equation(text: &str) -> Option<String> {
    let mut out = String::from("{");
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        if let Some((arrow, after)) = arrow_with_words(rest) {
            out += &arrow;
            rest = after.trim_start();
            continue;
        }
        let (word, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        rest = after.trim_start();
        let part = match word {
            "->" => "\\longrightarrow ",
            "<-" => "\\longleftarrow ",
            "<->" => "\\longleftrightarrow ",
            "<=>" | "<=>>" | "<<=>" => "\\rightleftharpoons ",
            "+" => "+",
            "*" | "." => "\\cdot ",
            "v" => "\\downarrow ",
            "^" => "\\uparrow ",
            _ => {
                out += &substance(word)?;
                "\\, "
            }
        };
        out += part;
    }
    Some(out + "}")
}

/// "->[heat]" or "<=>[above][below]", and what comes behind it.
fn arrow_with_words(text: &str) -> Option<(String, &str)> {
    let (arrow, rest) = [
        ("<=>", "\\xrightleftharpoons"),
        ("<->", "\\xleftrightarrow"),
        ("->", "\\xrightarrow"),
        ("<-", "\\xleftarrow"),
    ]
    .into_iter()
    .find_map(|(sign, arrow)| Some((arrow, text.strip_prefix(sign)?)))?;
    let (above, rest) = rest.strip_prefix('[')?.split_once(']')?;
    let (below, rest) = match rest.strip_prefix('[') {
        Some(below) => below.split_once(']')?,
        None => ("", rest),
    };
    let below = match below.trim() {
        "" => String::new(),
        below => format!("[{}]", on_arrow(below)),
    };
    Some((
        format!("{arrow}{below}{{{}}}", on_arrow(above.trim())),
        rest,
    ))
}

/// "H2SO4", "\Delta" or "100 °C".
fn on_arrow(words: &str) -> String {
    if words.contains('\\') {
        return words.replace('$', "");
    }
    equation(words).unwrap_or_else(|| format!("\\text{{{words}}}"))
}

/// "2SO4^2-", "Ca(OH)2", "Na+" or "(aq)".
fn substance(word: &str) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let before = i.checked_sub(1).map(|b| chars[b]);
        let many = |from: usize, fits: fn(char) -> bool| -> String {
            chars[from..].iter().take_while(|c| fits(**c)).collect()
        };
        let part = if c == '^' || c == '_' {
            // "^2-", "^{2-}", "_{n}"
            let braces = chars.get(i + 1) == Some(&'{');
            let inside = many(i + 1 + usize::from(braces), |c| {
                c.is_ascii_alphanumeric() || "+-".contains(c)
            });
            i += 1 + inside.len() + 2 * usize::from(braces);
            if inside.is_empty() || braces && chars.get(i - 1) != Some(&'}') {
                return None;
            }
            format!("{c}{{{inside}}}")
        } else if c.is_ascii_digit() {
            let digits = many(i, |c| c.is_ascii_digit());
            i += digits.len();
            match before {
                Some(b) if b.is_ascii_alphabetic() || ")]".contains(b) => format!("_{{{digits}}}"),
                _ => digits,
            }
        } else {
            i += 1;
            match c {
                // The charge at the end, or a bond.
                '+' | '-' if i == chars.len() && before.is_some() => format!("^{{{c}}}"),
                'a'..='z' | 'A'..='Z' => format!("\\mathrm{{{c}}}"),
                '(' | ')' | '[' | ']' | '-' | '=' | '/' | ',' => c.to_string(),
                '.' | '*' => "\\cdot ".into(),
                '#' => "\\equiv ".into(),
                _ => return None,
            }
        };
        out += &part;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chemistry_is_written_out() {
        for (from, to) in [
            ("H2O", r"\mathrm{H}_{2}\mathrm{O}\, "),
            ("2H2", r"2\mathrm{H}_{2}\, "),
            (
                "H2 -> H+",
                r"\mathrm{H}_{2}\, \longrightarrow \mathrm{H}^{+}\, ",
            ),
            ("O4^2-", r"\mathrm{O}_{4}^{2-}\, "),
            ("O4^{2-}", r"\mathrm{O}_{4}^{2-}\, "),
            (
                r"A ->[\Delta] B",
                r"\mathrm{A}\, \xrightarrow{\Delta}\mathrm{B}\, ",
            ),
            (
                "A <=>[H+][100 °C] B",
                r"\mathrm{A}\, \xrightleftharpoons[\text{100 °C}]{{\mathrm{H}^{+}\, }}\mathrm{B}\, ",
            ),
            ("(OH)2", r"(\mathrm{O}\mathrm{H})_{2}\, "),
        ] {
            let whole = written_out(&format!("a \\ce{{{from}}} b")).unwrap();
            assert_eq!(whole, format!("a {{{to}}} b"), "{from}");
        }
        assert_eq!(written_out("x^2").unwrap(), "x^2");
        for odd in ["\\ce{H2", "\\ce{A ->[B}", "\\ce{^{2}", "\\ce{é}"] {
            assert_eq!(written_out(odd), None, "{odd}");
        }
    }
}
