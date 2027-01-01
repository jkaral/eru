//! "Momentum" on a page of formulas is often only p = mv, and "wavelength" λ = 500 nm. Such pages
//! come behind those with the name itself.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::{GREEK, is_lowered, is_raised, marks};

/// What people call an equation, and how it can stand on the page: in small letters, without spaces,
/// brackets and signs for "times". "#" is any number, and behind "~" it can go on.
const NAMES: &[(&str, &[&str])] = &[
    ("momentum", &["p=mv", "δp=", "p=γmv"]),
    ("impulse", &["j=fδt", "j=δp", "i=fδt", "fδt=mδv"]),
    ("newton s second law", &["f=ma", "fnet=ma", "σf=ma"]),
    ("newton s 2nd law", &["f=ma", "fnet=ma", "σf=ma"]),
    ("kinetic energy", &["=1/2mv^2", "=mv^2/2"]),
    ("potential energy", &["=mgh", "=mgy", "=1/2kx^2"]),
    ("gravitational force", &["=gmm/r^2", "=gm1m2/r^2"]),
    ("centripetal force", &["=mv^2/r", "=mrω^2", "=mω^2r"]),
    ("centripetal acceleration", &["=v^2/r"]),
    ("hooke s law", &["f=kx", "f=-kx", "fs=-kx", "fs=kx"]),
    ("spring constant", &["f=kx", "f=-kx", "fs=-kx", "k=#n/m"]),
    ("torque", &["τ=rf~", "τ=iα", "m=fd"]),
    ("friction", &["=μn", "=μfn", "=μkn", "=μsn", "=μr"]),
    ("normal force", &["n=mg~", "fn=mg~"]),
    ("density", &["ρ=m/v", "d=m/v"]),
    ("pressure", &["p=f/a", "p=ρgh", "p=#pa", "p=#kpa", "p=#atm"]),
    ("ideal gas law", &["pv=nrt", "pv=nkt"]),
    ("ohm s law", &["v=ir", "u=ir", "i=v/r", "r=v/i"]),
    ("resistance", &["r=v/i", "r=u/i", "r=ρl/a", "r=#ω", "r=#kω"]),
    ("capacitance", &["c=q/v", "c=#μf", "c=#nf", "c=#pf"]),
    ("electric power", &["p=iv", "p=vi", "p=ui", "p=i^2r"]),
    ("electric field", &["e=f/q", "e=kq/r^2"]),
    ("coulomb s law", &["=kq1q2/r^2", "=kqq/r^2"]),
    (
        "wave speed",
        &["v=fλ", "v=λf", "c=fλ", "c=λf", "c=λν", "c=νλ"],
    ),
    (
        "wavelength",
        &["λ=#nm", "λ=#m", "λ=#cm", "λ=h/p", "λ=v/f", "λ=c/f", "λ=c/ν"],
    ),
    (
        "frequency",
        &[
            "f=#hz", "f=#khz", "f=#mhz", "f=1/t", "ν=c/λ", "f=c/λ", "f=v/λ",
        ],
    ),
    ("photon energy", &["e=hf", "e=hν", "e=hc/λ"]),
    ("snell s law", &["n1sinθ1=n2sinθ2"]),
    (
        "speed of light",
        &["c=310^8", "c=3.010^8", "c=3.0010^8", "c=2.99~", "c=299~"],
    ),
    ("planck s constant", &["h=6.6~"]),
    ("planck constant", &["h=6.6~"]),
    ("gravitational constant", &["g=6.6~"]),
    ("acceleration due to gravity", &["g=9.8~", "g=10m/s^2"]),
    ("specific heat", &["q=mcδt", "q=mcsδt"]),
    ("enthalpy", &["δh=", "δhrxn=", "δhf=", "h=u+pv"]),
    ("entropy", &["δs=", "s=klnw", "s=kblnw", "s=klnω"]),
    ("gibbs free energy", &["δg=", "g=h-ts"]),
    ("moles", &["n=m/m", "n=#mol", "n=cv"]),
    ("molar mass", &["m=#g/mol", "mr=#", "mm=#g/mol"]),
    ("degrees of freedom", &["df=", "ν=n-1", "dof="]),
    (
        "significance level",
        &["α=0.0#", "α=.0#", "α=0.1", "α=5%", "α=1%"],
    ),
    (
        "correlation coefficient",
        &["r=0.#", "r=-0.#", "r=.#", "r=-.#"],
    ),
    ("z score", &["z=x-μ/σ"]),
    ("alternative hypothesis", &["h1:", "ha:"]),
    ("hypothesis test", &["h0:"]),
    ("quadratic formula", &["x=-b±~"]),
    ("constant time", &["o(1)", "θ(1)"]),
    (
        "logarithmic time",
        &["o(logn)", "o(log2n)", "o(lgn)", "θ(logn)"],
    ),
    ("linear time", &["o(n)", "θ(n)"]),
    ("quadratic time", &["o(n^2)", "θ(n^2)"]),
    ("exponential time", &["o(2^n)", "θ(2^n)"]),
    ("variance", &["σ^2=", "s^2="]),
    (
        "standard deviation",
        &["σ=#", "s=#", "sd=#", "σ=√~", "s=√~", "sd=√~"],
    ),
    (
        "sodium potassium pump",
        &["na^+/k^+~", "na+/k+~", "na^+-k^+~"],
    ),
    ("pythagoras", &["a^2+b^2=c^2", "c^2=a^2+b^2"]),
    ("pythagorean theorem", &["a^2+b^2=c^2", "c^2=a^2+b^2"]),
    ("integration by parts", &["∫udv=uv~", "∫uv'=uv~"]),
    ("power rule", &["d/dxx^n=~", "=nx^n-1"]),
    (
        "product rule",
        &[
            "=u'v+uv'",
            "=uv'+vu'",
            "=uv'+u'v",
            "=vu'+uv'",
            "=f'g+fg'",
            "=udv/dx+vdu/dx",
        ],
    ),
    (
        "quotient rule",
        &[
            "=u'v-uv'/v^2",
            "=vu'-uv'/v^2",
            "=f'g-fg'/g^2",
            "=vdu/dx-udv/dx/v^2",
        ],
    ),
    ("chain rule", &["dy/dx=dy/dudu/dx", "=f'gxg'x"]),
    ("derivative of sin", &["d/dxsinx=~", "sin'x=~", "sinx'=~"]),
    ("derivative of cos", &["d/dxcosx=~", "cos'x=~", "cosx'=~"]),
    ("derivative of ln", &["d/dxlnx=~", "ln'x=~", "lnx'=~"]),
    ("euler s formula", &["e^iθ=~", "e^ix=~", "e^iφ=~"]),
    ("euler s identity", &["e^iπ+1=0", "e^iπ=-1"]),
    ("slope intercept form", &["y=mx+b", "y=mx+c"]),
    ("point slope form", &["y-y1=mx-x1"]),
    ("distance formula", &["d=√~"]),
    ("law of cosines", &["c^2=a^2+b^2-2ab~", "a^2=b^2+c^2-2bc~"]),
    ("cosine rule", &["c^2=a^2+b^2-2ab~", "a^2=b^2+c^2-2bc~"]),
    ("law of sines", &["a/sina=b/sinb"]),
    ("sine rule", &["a/sina=b/sinb"]),
    ("area of a circle", &["=πr^2"]),
    ("circumference", &["=2πr", "=πd"]),
    ("volume of a sphere", &["=4/3πr^3"]),
    ("volume of a cylinder", &["=πr^2h"]),
    ("bayes theorem", &["pa|b=~", "ph|e=~", "ph|d=~"]),
    ("conditional probability", &["pa|b=~"]),
    (
        "confidence interval",
        &["ci=x±~", "ci=p±~", "x±z~", "x±t~", "x±1.96~"],
    ),
    ("chi square", &["χ^2=~"]),
    ("chi squared", &["χ^2=~"]),
    (
        "avogadro s number",
        &["6.02210^23", "6.0210^23", "6.022e23", "6.02e23", "na=6.0~"],
    ),
    (
        "avogadro constant",
        &["6.02210^23", "6.0210^23", "6.022e23", "6.02e23", "na=6.0~"],
    ),
    (
        "photosynthesis",
        &["6co2+6h2o→~", "6co2+6h2o+~", "6co2+12h2o~"],
    ),
    ("cellular respiration", &["c6h12o6+6o2→~", "c6h12o6+6o2+~"]),
    ("aerobic respiration", &["c6h12o6+6o2→~", "c6h12o6+6o2+~"]),
    ("hardy weinberg", &["p^2+2pq+q^2=1", "p+q=1"]),
    ("michaelis menten", &["=vmaxs/km+s"]),
    ("henderson hasselbalch", &["ph=pka+log~"]),
    ("nernst equation", &["e=e-rt/nf~", "e=e0-~", "e=e0-rt/nf~"]),
    (
        "arrhenius equation",
        &["k=ae^-ea/rt", "k=ae^-~", "k=aexp-~"],
    ),
    ("beer lambert law", &["a=εlc", "a=εcl", "a=εbc"]),
    ("beer s law", &["a=εlc", "a=εcl", "a=εbc"]),
    ("boyle s law", &["p1v1=p2v2"]),
    ("charles s law", &["v1/t1=v2/t2"]),
    ("dilution", &["m1v1=m2v2", "c1v1=c2v2"]),
    ("mass energy equivalence", &["e=mc^2"]),
    ("uncertainty principle", &["δxδp≥~", "δpδx≥~"]),
    ("stefan boltzmann", &["=σat^4", "=σt^4", "=εσat^4"]),
    (
        "equations of motion",
        &["v=u+at", "v=v0+at", "vf=vi+at", "v^2=u^2+2as"],
    ),
    (
        "kinematic equations",
        &[
            "v=u+at",
            "v=v0+at",
            "vf=vi+at",
            "v^2=u^2+2as",
            "v^2=v0^2+2~",
        ],
    ),
    ("cardiac output", &["co=hrsv", "co=svhr"]),
    ("gdp", &["=c+i+g+~"]),
    ("marginal cost", &["mc=δtc/δq", "mc=dtc/dq"]),
    ("marginal revenue", &["mr=δtr/δq", "mr=dtr/dq"]),
    ("profit maximization", &["mr=mc"]),
    ("compound interest", &["a=p1+r/n~", "=p1+r^~", "=p1+i^~"]),
    ("present value", &["pv=fv/1+~"]),
    (
        "accounting equation",
        &["assets=liabilities+~", "a=l+e", "a=l+oe"],
    ),
    ("slope", &["y=mx+b", "y=mx+c", "m=y2-y1/x2-x1", "m=δy/δx"]),
];

/// The place in `NAMES` of those in a search in small letters, with a space around each word.
pub fn asked(words: &str) -> impl Iterator<Item = usize> {
    (0..NAMES.len()).filter(move |i| has(words, NAMES[*i].0))
}

/// Is a search nothing but one of these names?
pub fn is_name(words: &str) -> bool {
    let is_it = |(name, _): &(&str, _)| words.len() <= name.len() + 3 && has(words, name);
    NAMES.iter().any(is_it)
}

/// "Ohm's law" is also typed "ohms law".
fn has(words: &str, name: &str) -> bool {
    marks::has(words, name) || name.contains(" s ") && words.contains(&name.replace(" s ", "s "))
}

/// Where one of its equations stands in a text.
pub fn find(text: &str, asked: usize) -> Option<(usize, usize)> {
    let (_, equations) = NAMES.get(asked)?;
    let mut start = 0;
    text.split_inclusive('\n').find_map(|line| {
        let from = start;
        start += line.len();
        if !line.contains([
            '=', ':', '(', '/', '⁺', '±', '→', '^', '×', '>', '≥', '∫', '\\',
        ]) {
            return None;
        }
        let signs = signs(line);
        let at = equations.iter().find_map(|one| stands_in(&signs, one))?;
        Some((from + at.0, from + at.1))
    })
}

/// A sign of a line, and where it starts and ends there.
type Sign = (char, usize, usize);

fn stands_in(line: &[Sign], equation: &str) -> Option<(usize, usize)> {
    let first = equation.chars().next()?;
    let starts = (0..line.len()).filter(|i| line[*i].0 == first);
    let mut starts = starts.filter(|i| {
        // "Temp = mv" is no p = mv.
        !first.is_alphanumeric() || *i == 0 || !line[i - 1].0.is_alphanumeric()
    });
    starts.find_map(|from| {
        let to = goes_like(line, from, equation)?;
        Some((line[from].1, line[to - 1].2))
    })
}

/// Where the equation that starts here ends.
fn goes_like(line: &[Sign], from: usize, equation: &str) -> Option<usize> {
    let mut at = from;
    let digit = |at: usize| line.get(at).is_some_and(|s| s.0.is_ascii_digit());
    for wanted in equation.chars() {
        if wanted == '~' {
            return Some(at);
        }
        while line
            .get(at)
            .is_some_and(|s| " ()".contains(s.0) && s.0 != wanted)
        {
            at += 1;
        }
        if wanted == '#' {
            digit(at).then_some(())?;
            while digit(at) || line.get(at).is_some_and(|s| ".,".contains(s.0)) && digit(at + 1) {
                at += 1;
            }
        } else {
            (line.get(at)?.0 == wanted).then_some(())?;
            at += 1;
        }
    }
    let more = |s: &Sign| s.0.is_alphanumeric() || "^/".contains(s.0);
    let is_open = equation.ends_with(['=', ':']);
    (is_open || !line.get(at).is_some_and(more)).then_some(at)
}

/// A line without what only sets it: `\frac{m}{V}` is m/v, and "E_k" is ek.
fn signs(line: &str) -> Vec<Sign> {
    let mut out = vec![];
    let mut at = 0;
    let mut was_raised = false;
    while let Some(c) = line[at..].chars().next() {
        let from = at;
        at += c.len_utf8();
        let rest = &line[at..];
        let raised = is_raised(c);
        if raised && !was_raised {
            out.push(('^', from, at));
        }
        was_raised = raised;
        match c {
            '\\' => {
                let letters = rest.trim_start_matches(|c: char| c.is_ascii_alphabetic());
                let name = &rest[..rest.len() - letters.len()];
                at += name.len();
                let greek = GREEK.iter().find(|(n, _)| {
                    let plain = name.strip_prefix("var").unwrap_or(name);
                    plain.eq_ignore_ascii_case(n)
                });
                match (name, greek) {
                    (_, Some((_, letters))) => out.push((letters[0], from, at)),
                    ("pm", _) => out.push(('±', from, at)),
                    ("sqrt", _) => out.push(('√', from, at)),
                    ("int", _) => out.push(('∫', from, at)),
                    ("geq" | "ge", _) => out.push(('≥', from, at)),
                    ("to" | "rightarrow" | "longrightarrow", _) => out.push(('→', from, at)),
                    // "\," is a space.
                    ("", _) => at += rest.chars().next().map_or(0, char::len_utf8),
                    ("sin" | "cos" | "tan" | "ln" | "log", _) => {
                        out.extend(name.chars().map(|c| (c, from, at)));
                    }
                    _ => {}
                }
            }
            '}' if rest.starts_with('{') => out.push(('/', from, at)),
            '−' | '–' => out.push(('-', from, at)),
            '’' | '′' => out.push(('\'', from, at)),
            '⟶' | '⇌' => out.push(('→', from, at)),
            '-' if rest.starts_with('>') => {
                at += 1;
                out.push(('→', from, at));
            }
            // "ΔH°" and "a · b"
            '{' | '}' | '$' | '_' | '[' | ']' | '·' | '×' | '*' | '⋅' | '°' => {}
            c if c.is_whitespace() => out.push((' ', from, at)),
            c => match GREEK.iter().find(|(_, signs)| signs.contains(&c)) {
                Some((_, signs)) => out.push((signs[0], from, at)),
                None if c.is_ascii() => out.push((c.to_ascii_lowercase(), from, at)),
                // "½" is 1/2, and "v₁" v1. An arrow above a letter is left out.
                None if raised || is_lowered(c) || c.nfkd().any(|c| c.is_ascii()) => {
                    let plain = c.nfkd().filter(|c| !is_combining_mark(*c));
                    out.extend(plain.map(|c| match c {
                        '\u{2044}' => ('/', from, at),
                        '−' => ('-', from, at),
                        c => (c.to_ascii_lowercase(), from, at),
                    }));
                }
                None if is_combining_mark(c) => {}
                None => out.push((c, from, at)),
            },
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place<'a>(query: &str, text: &'a str) -> Option<&'a str> {
        let words = format!(" {query} ");
        let (from, to) = asked(&words).find_map(|one| find(text, one))?;
        Some(&text[from..to])
    }

    #[test]
    fn an_equation_is_found_by_its_name() {
        for (query, text, wanted) in [
            ("momentum", "é: p = mv", "p = mv"),
            ("momentum", "p⃗ = m·v⃗ for each", "p⃗ = m·v"),
            ("ohms law", "V = IR", "V = IR"),
            ("density", "so ρ = m/V", "ρ = m/V"),
            ("density", r"$\rho = \frac{m}{V}$", r"\rho = \frac{m}{V"),
            ("kinetic energy", "E_k = ½mv²", "= ½mv²"),
            (
                "kinetic energy",
                r"$KE = \frac{1}{2}mv^2$",
                r"= \frac{1}{2}mv^2",
            ),
            ("wavelength", "green: λ = 532.5 nm", "λ = 532.5 nm"),
            ("speed of light", "c = 3.00 × 10⁸ m/s", "c = 3.00 × 10⁸"),
            ("acceleration due to gravity", "g = 9.81 m/s²", "g = 9.8"),
            ("enthalpy", "ΔH° = −286 kJ/mol", "ΔH° ="),
            ("degrees of freedom", "df = n − 1", "df ="),
            ("correlation coefficient", "r = −0.87", "r = −0.87"),
            ("alternative hypothesis", "Hₐ: μ ≠ 5", "Hₐ:"),
            ("linear time", "one pass, O(n) steps", "O(n)"),
            ("quadratic time", r"$O(n^2)$", "O(n^2)"),
            ("logarithmic time", r"$O(\log n)$", r"O(\log n)"),
            ("sodium potassium pump", "the Na⁺/K⁺-ATPase", "Na⁺/K⁺"),
            ("z score", "z = (x − μ)/σ", "z = (x − μ)/σ"),
            (
                "quadratic formula",
                r"x = \frac{-b \pm \sqrt{b^2-4ac}}{2a}",
                r"x = \frac{-b \pm",
            ),
            (
                "snell s law",
                "n₁ sin θ₁ = n₂ sin θ₂",
                "n₁ sin θ₁ = n₂ sin θ₂",
            ),
            ("pythagorean theorem", "a² + b² = c²", "a² + b² = c²"),
            ("standard deviation", "σ = √(Σ(x − μ)²/N)", "σ = √"),
            (
                "standard deviation",
                r"$s = \sqrt{\frac{1}{n-1}}$",
                r"s = \sqrt",
            ),
            ("integration by parts", "∫u dv = uv − ∫v du", "∫u dv = uv"),
            (
                "integration by parts",
                r"$\int u\,dv = uv$",
                r"\int u\,dv = uv",
            ),
            ("product rule", "(uv)′ = u′v + uv′", "= u′v + uv′"),
            ("avogadros number", "6.022 × 10²³ per mole", "6.022 × 10²³"),
            (
                "photosynthesis equation",
                "6CO₂ + 6H₂O → C₆H₁₂O₆ + 6O₂",
                "6CO₂ + 6H₂O →",
            ),
            ("photosynthesis", "6CO2 + 6H2O -> sugar", "6CO2 + 6H2O ->"),
            ("bayes theorem", "P(A|B) = P(B|A)P(A)/P(B)", "P(A|B) ="),
            ("gdp", "Y = C + I + G + (X − M)", "= C + I + G +"),
            ("compound interest", "A = P(1 + r/n)^(nt)", "A = P(1 + r/n"),
            ("area of a circle", "A = πr²", "= πr²"),
            ("boyles law", "P₁V₁ = P₂V₂", "P₁V₁ = P₂V₂"),
            (
                "nernst equation",
                "E = E° − (RT/nF) ln Q",
                "E = E° − (RT/nF",
            ),
        ] {
            assert_eq!(place(query, text), Some(wanted), "{query} in {text}");
        }
    }

    #[test]
    fn other_equations_are_left_alone() {
        for (query, text) in [
            ("momentum", "temp = mv"),
            ("momentum", "p = mv²"),
            ("momentum", "p = m\nv is fast"),
            ("newton s second law", "F = map of the world"),
            ("wavelength", "λ = 5, the eigenvalue"),
            ("speed of light", "c = 3, d = 4"),
            ("ohm s law", "V = irrational numbers"),
            ("correlation coefficient", "r = 5 cm"),
            ("linear time", "(on) time: go on"),
            ("linear time", "O(n²) and O(n log n)"),
            ("a moment", "p = mv"),
            ("area of a circle", "V = πr²h"),
            ("avogadros number", "6.02 m"),
            ("profit maximization", "MR = MCQ"),
            ("momentum", "é = "),
            ("momentum", "\\"),
        ] {
            assert_eq!(place(query, text), None, "{query} in {text}");
        }
    }
}
