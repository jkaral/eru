//! LaTeX commands students use that the part that draws formulas doesn't know. Notes apps know them,
//! or people have a package for them.

/// The names of commands, and what they are short for.
const COMMANDS: &[(&str, &str)] = &[
    // Numbers with units.
    ("SI", r"#1\,\mathrm{#2}"),
    ("qty", r"#1\,\mathrm{#2}"),
    ("si", r"\mathrm{#1}"),
    ("unit", r"\mathrm{#1}"),
    ("num", r"#1"),
    ("pu", r"\mathrm{#1}"),
    ("celsius", r"{}^\circ\mathrm{C}"),
    ("ohm", r"\Omega"),
    ("micro", r"\mu"),
    ("AA", r"\mathring{A}"),
    ("euro", r"\text{€}"),
    // Derivatives.
    ("dd", r"\mathrm{d}"),
    ("dv", r"\frac{\mathrm{d}#1}{\mathrm{d}#2}"),
    ("pdv", r"\frac{\partial #1}{\partial #2}"),
    ("grad", r"\nabla "),
    ("curl", r"\nabla\times "),
    ("laplacian", r"\nabla^2 "),
    ("eval", r"\left.#1\right|"),
    // Brackets.
    ("abs", r"\left|#1\right|"),
    ("norm", r"\left\|#1\right\|"),
    ("expval", r"\left\langle #1\right\rangle "),
    // Functions.
    ("arccot", r"\operatorname{arccot}"),
    ("arcsec", r"\operatorname{arcsec}"),
    ("arccsc", r"\operatorname{arccsc}"),
    ("sech", r"\operatorname{sech}"),
    ("csch", r"\operatorname{csch}"),
    // Letters and how they look.
    ("Q", r"\mathbb{Q}"),
    ("C", r"\mathbb{C}"),
    ("mathbbm", r"\mathbb{#1}"),
    ("pmb", r"\boldsymbol{#1}"),
    ("widetilde", r"\tilde{#1}"),
    ("hdots", r"\ldots "),
    ("mbox", r"\text{#1}"),
    ("textsuperscript", r"{}^{\text{#1}}"),
    ("textsubscript", r"{}_{\text{#1}}"),
    ("substack", r"\begin{matrix}#1\end{matrix}"),
    ("cancelto", r"\cancel{#2}^{#1}"),
    // Without the colour, the size or the package, the formula says the same.
    ("colorbox", r"#2"),
    ("smash", r"#1"),
    ("ensuremath", r"#1"),
    ("require", ""),
    ("vspace", ""),
];

pub fn all() -> Vec<(String, String)> {
    let pairs = COMMANDS.iter();
    pairs.map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// Can the commands that need two things in brackets be drawn? `\dv{x} f` means something else than
/// `\dv{x}{f}`, and a wrong formula is worse than one that isn't drawn.
pub fn is_clear(latex: &str) -> bool {
    ["SI", "qty", "dv", "pdv", "colorbox", "cancelto"]
        .iter()
        .flat_map(|name| {
            latex
                .match_indices(name)
                .map(|(at, name)| (at, at + name.len()))
        })
        .filter(|(at, end)| {
            latex[..*at].ends_with('\\')
                && !latex[*end..].starts_with(|c: char| c.is_ascii_alphabetic())
        })
        .all(|(_, end)| {
            let after = &latex[end..];
            let mut open = 0;
            let end = after.find(|c: char| {
                open += i32::from(c == '{') - i32::from(c == '}');
                open == 0
            });
            end.is_some_and(|end| end > 0 && after[end + 1..].trim_start().starts_with('{'))
        })
}

/// Ways to line up equations that only differ in things a window doesn't have, such as the width
/// of the paper.
pub fn lined_up(latex: String) -> String {
    if !latex.contains("\\begin{") {
        return latex;
    }
    let mut out = latex;
    for kind in ["split", "eqnarray*", "eqnarray", "alignat*", "alignat"] {
        let (begin, end) = (format!("\\begin{{{kind}}}"), format!("\\end{{{kind}}}"));
        while let Some((before, after)) = out.split_once(&begin) {
            // "{alignat}{2}" says how many columns there are.
            let columns = after.strip_prefix('{').and_then(|a| a.split_once('}'));
            let after = match columns {
                Some((_, after)) if kind.starts_with("alignat") => after,
                _ => after,
            };
            let after = after.replacen(&end, "\\end{aligned}", 1);
            out = format!("{before}\\begin{{aligned}}{after}");
        }
    }
    out
}
