//! The signs of the mathematics fonts of TeX. Their PDFs say nothing about what the signs are, or what programs
//! made up: an integral is "Z" and a sum "X" or "P" there, because those have the same number in the font.
//! The fonts are the same everywhere, so their name and the number of a sign are enough.

use std::collections::HashMap;

use lopdf::{Dictionary, Object};

/// Large signs: cmex10.
const LARGE: [&str; 8] = [
    r"()[]⌊⌋⌈⌉{}⟨⟩|∥/\",
    r"()()[]⌊⌋⌈⌉{}⟨⟩/\",
    r"()[]⌊⌋⌈⌉{}⟨⟩/\/\",
    "⎛⎞⎡⎤⎣⎦⎢⎥⎧⎫⎩⎭⎨⎬⎪|",
    "⎝⎠⎜⎟⟨⟩⊔⊔∮∮⊙⊙⊕⊕⊗⊗",
    "∑∏∫⋃⋂⊎⋀⋁∑∏∫⋃⋂⊎⋀⋁",
    "∐∐ˆˆˆ˜˜˜[]⌊⌋⌈⌉{}",
    "√√√√√  ∥↑↓    ⇑⇓",
];
/// Signs: cmsy10.
const SIGNS: [&str; 8] = [
    "−·×∗÷⋄±∓⊕⊖⊗⊘⊙◯◦•",
    "≍≡⊆⊇≤≥⪯⪰∼≈⊂⊃≪≫≺≻",
    "←→↑↓↔↗↘≃⇐⇒⇑⇓⇔↖↙∝",
    "′∞∈∋△▽\u{338}↦∀∃¬∅ℜℑ⊤⊥",
    "ℵABCDEFGHIJKLMNO",
    "PQRSTUVWXYZ∪∩⊎∧∨",
    "⊢⊣⌊⌋⌈⌉{}⟨⟩|∥↕⇕\\≀",
    "√∐∇∫⊔⊓⊑⊒§†‡¶♣♢♡♠",
];
/// Letters: cmmi10.
const LETTERS: [&str; 8] = [
    "ΓΔΘΛΞΠΣΥΦΨΩαβγδε",
    "ζηθικλμνξπρστυφχ",
    "ψωεϑϖϱςφ↼↽⇀⇁  ▹◃",
    "0123456789.,</>⋆",
    "∂ABCDEFGHIJKLMNO",
    "PQRSTUVWXYZ♭♮♯⌣⌢",
    "ℓabcdefghijklmno",
    "pqrstuvwxyzıȷ℘\u{20d7} ",
];
/// Those of msam10 that are not rare, with their numbers and names.
const MORE: [(u8, &str, char); 9] = [
    (0x03, "square", '□'),
    (0x04, "squaresolid", '■'),
    (0x26, "greaterorsimilar", '≳'),
    (0x2e, "lessorsimilar", '≲'),
    (0x36, "lessorequalslant", '⩽'),
    (0x3e, "greaterorequalslant", '⩾'),
    (0x49, "trianglerightsld", '▶'),
    (0x58, "check", '✓'),
    (0x7b, "complement", '∁'),
];
/// How the fonts call them, in the same order. Letters are called what they are.
const SIGN_NAMES: [&str; 8] = [
    "minus periodcentered multiply asteriskmath divide diamondmath plusminus minusplus circleplus circleminus circlemultiply circledivide circledot circlecopyrt openbullet bullet",
    "equivasymptotic equivalence reflexsubset reflexsuperset lessequal greaterequal precedesequal followsequal similar approxequal propersubset propersuperset lessmuch greatermuch precedes follows",
    "arrowleft arrowright arrowup arrowdown arrowboth arrownortheast arrowsoutheast similarequal arrowdblleft arrowdblright arrowdblup arrowdbldown arrowdblboth arrownorthwest arrowsouthwest proportional",
    "prime infinity element owner triangle triangleinv negationslash mapsto universal existential logicalnot emptyset Rfractur Ifractur latticetop perpendicular",
    "aleph",
    "- - - - - - - - - - - union intersection unionmulti logicaland logicalor",
    "turnstileleft turnstileright floorleft floorright ceilingleft ceilingright braceleft braceright angbracketleft angbracketright bar bardbl arrowbothv arrowdblbothv backslash wreathproduct",
    "radical coproduct nabla integral unionsq intersectionsq subsetsqequal supersetsqequal section dagger daggerdbl paragraph club diamond heart spade",
];
const LETTER_NAMES: [&str; 8] = [
    "Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega alpha beta gamma delta epsilon1",
    "zeta eta theta iota kappa lambda mu nu xi pi rho sigma tau upsilon phi chi",
    "psi omega epsilon theta1 pi1 rho1 sigma1 phi1 arrowlefttophalf arrowleftbothalf arrowrighttophalf arrowrightbothalf - - triangleright triangleleft",
    "zerooldstyle oneoldstyle twooldstyle threeoldstyle fouroldstyle fiveoldstyle sixoldstyle sevenoldstyle eightoldstyle nineoldstyle period comma less slash greater star",
    "partialdiff",
    "- - - - - - - - - - - flat natural sharp slurbelow slurabove",
    "lscript",
    "- - - - - - - - - - - dotlessi dotlessj weierstrass vector",
];
/// Without their size: "parenleftBigg" and "summationdisplay".
const LARGE_NAMES: [(&str, char); 27] = [
    ("parenleft", '('),
    ("parenright", ')'),
    ("bracketleft", '['),
    ("bracketright", ']'),
    ("braceleft", '{'),
    ("braceright", '}'),
    ("floorleft", '⌊'),
    ("floorright", '⌋'),
    ("ceilingleft", '⌈'),
    ("ceilingright", '⌉'),
    ("angbracketleft", '⟨'),
    ("angbracketright", '⟩'),
    ("vextendsingle", '|'),
    ("vextenddouble", '∥'),
    ("slash", '/'),
    ("backslash", '\\'),
    ("summation", '∑'),
    ("product", '∏'),
    ("coproduct", '∐'),
    ("integral", '∫'),
    ("contintegral", '∮'),
    ("union", '⋃'),
    ("intersection", '⋂'),
    ("circleplus", '⊕'),
    ("circlemultiply", '⊗'),
    ("radical", '√'),
    ("braceex", '⎪'),
];
/// The pieces of a high bracket.
const PIECES: [(&str, &str); 6] = [
    ("parenleft", "⎛⎜⎝"),
    ("parenright", "⎞⎟⎠"),
    ("bracketleft", "⎡⎢⎣"),
    ("bracketright", "⎤⎥⎦"),
    ("braceleft", "⎧⎨⎩"),
    ("braceright", "⎫⎬⎭"),
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Large,
    Signs,
    Letters,
    More,
    /// Words, with the large Greek letters in front.
    Words,
}

/// "ABCDEF+CMEX10" has large signs.
fn kind(font: &Dictionary) -> Option<Kind> {
    let name = |key: &[u8]| font.get(key).and_then(Object::as_name).unwrap_or_default();
    if name(b"Subtype") != b"Type1" {
        return None;
    }
    let base = String::from_utf8_lossy(name(b"BaseFont")).into_owned();
    let base = base.rsplit('+').next().unwrap_or_default();
    let family = base.trim_end_matches(|c: char| !c.is_alphabetic());
    let family = family.split(|c: char| c.is_ascii_digit()).next()?;
    match family {
        "CMEX" | "LMMathExtension" => Some(Kind::Large),
        "CMSY" | "CMBSY" | "LMMathSymbols" => Some(Kind::Signs),
        "CMMI" | "CMMIB" | "LMMathItalic" => Some(Kind::Letters),
        "MSAM" => Some(Kind::More),
        "CMR" | "CMBX" | "CMTI" | "CMSL" | "CMSS" | "CMSSBX" => Some(Kind::Words),
        _ => None,
    }
}

/// The signs of this font that its list has wrong, or all that it can have without a list. `names` are
/// those that the PDF itself has for its signs: then their number says nothing.
pub fn signs(
    font: &Dictionary,
    names: &HashMap<u8, String>,
    list: Option<&[u8]>,
) -> Vec<(u8, char)> {
    let Some(kind) = kind(font) else {
        return vec![];
    };
    let said = list.map(read);
    // Nobody can tell what is missing in it.
    if said == Some(None) && kind != Kind::Large {
        return vec![];
    }
    let said = said.flatten();
    let now = |code: u8| said.as_ref().and_then(|said| said.get(&code)).copied();
    if font.has(b"Encoding") {
        let signs = names.iter().filter_map(|(code, name)| {
            let sign = by_name(kind, name)?;
            let is_right = now(*code)
                .and_then(char::from_u32)
                .is_some_and(|one| same(one) == same(sign));
            (!is_right).then_some((*code, sign))
        });
        let mut signs: Vec<_> = signs.collect();
        signs.sort_unstable();
        return signs;
    }
    let is_wrong = |code: u8, sign: char| match now(code) {
        Some(0x20) if code == 0x20 => false,
        Some(one) if one != 0xfffd && one >= 0x20 => {
            one != u32::from(sign) && (kind == Kind::Large || one < 0x80 && !sign.is_ascii())
        }
        _ => true,
    };
    let table = match kind {
        Kind::Large => &LARGE,
        Kind::Signs => &SIGNS,
        Kind::Letters => &LETTERS,
        Kind::More => {
            let signs = MORE.iter().map(|(code, _, sign)| (*code, *sign));
            return signs
                .filter(|(code, sign)| is_wrong(*code, *sign))
                .collect();
        }
        Kind::Words => {
            let signs = (0u8..).zip(LETTERS[0].chars().take(11));
            return signs
                .filter(|(code, _)| now(*code) == Some(0xfffd))
                .collect();
        }
    };
    let mut out: Vec<(u8, char)> = vec![];
    for (code, sign) in (0u8..).zip(table.iter().flat_map(|row| row.chars())) {
        // Some fonts have the first ones a second time, far from those that end a line in a file.
        let second = match code {
            0..=9 => Some(code + 161),
            10..=32 => Some(code + 163),
            _ => None,
        };
        let codes = [Some(code), second].into_iter().flatten();
        out.extend(
            codes
                .filter(|code| is_wrong(*code, sign))
                .map(|code| (code, sign)),
        );
    }
    out.sort_unstable();
    out
}

/// One of several signs that look alike: "φ" and "ϕ" are two ways to print a letter.
fn same(sign: char) -> char {
    match sign {
        'ϕ' => 'φ',
        'ϵ' => 'ε',
        'µ' => 'μ',
        '∘' => '◦',
        '‖' => '∥',
        '∣' => '|',
        '⋅' | '·' => '·',
        '*' => '∗',
        '-' => '−',
        '∆' => 'Δ',
        'Ω' => 'Ω',
        '♢' | '◇' => '⋄',
        _ => sign,
    }
}

fn by_name(kind: Kind, name: &str) -> Option<char> {
    let (names, table) = match kind {
        Kind::Large => return large(name),
        Kind::Signs => (&SIGN_NAMES, &SIGNS),
        Kind::Letters => (&LETTER_NAMES, &LETTERS),
        Kind::More => {
            let known = MORE.iter().find(|(_, known, _)| *known == name);
            return known.map(|(.., sign)| *sign);
        }
        Kind::Words => {
            let greek = by_name(Kind::Letters, name)?;
            return ('Γ'..='Ω').contains(&greek).then_some(greek);
        }
    };
    let mut rows = names.iter().zip(table);
    rows.find_map(|(names, signs)| {
        let mut both = names.split(' ').zip(signs.chars());
        both.find_map(|(known, sign)| (known == name).then_some(sign))
    })
}

/// "parenleftBigg" and "summationdisplay" are the same signs in other sizes.
fn large(name: &str) -> Option<char> {
    let piece = PIECES.iter().find_map(|(piece, signs)| {
        let at = match name.strip_prefix(piece)? {
            "tp" => 0,
            "ex" | "mid" => 1,
            "bt" => 2,
            _ => return None,
        };
        signs.chars().nth(at)
    });
    if piece.is_some() {
        return piece;
    }
    let blank = ["bracehtip", "radicalvertex", "radicaltp"];
    if blank.iter().any(|start| name.starts_with(start)) {
        // The ends of a brace that lies above or below a sum, and the line of a root.
        return Some(' ');
    }
    let sizes = ["", "big", "Big", "bigg", "Bigg", "text", "display", "bt"];
    if name.starts_with("hatwide") {
        return Some('ˆ');
    }
    if name.starts_with("tildewide") {
        return Some('˜');
    }
    LARGE_NAMES.iter().find_map(|(known, sign)| {
        let size = name.strip_prefix(known)?;
        sizes.contains(&size).then_some(*sign)
    })
}

/// What a list says: the letter of each number. `None` when it is written in another way.
fn read(list: &[u8]) -> Option<HashMap<u8, u32>> {
    let text = String::from_utf8_lossy(list);
    let mut said = HashMap::new();
    let mut rest = &*text;
    while let Some(at) = rest.find("beginbf") {
        let parts = if rest[at..].starts_with("beginbfchar") {
            2
        } else {
            3
        };
        let part = &rest[at + "beginbfchar".len()..];
        let part = &part[..part.find("endbf")?];
        if part.contains('[') {
            return None;
        }
        let codes: Vec<u32> = part
            .split('<')
            .skip(1)
            .map(|code| {
                let code = code.split('>').next()?.trim();
                // More than one letter: only the first counts.
                u32::from_str_radix(code.get(..code.len().min(4))?, 16).ok()
            })
            .collect::<Option<_>>()?;
        for codes in codes.chunks_exact(parts) {
            let (first, last, letter) = (codes[0], codes[parts - 2], codes[parts - 1]);
            for code in first..=last.min(255) {
                let letter = if letter == 0xfffd {
                    letter
                } else {
                    letter + code - first
                };
                said.insert(u8::try_from(code).ok()?, letter);
            }
        }
        rest = &rest[at + "beginbfchar".len() + part.len()..];
    }
    Some(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font(name: &str) -> Dictionary {
        Dictionary::from_iter([
            ("Subtype", Object::Name("Type1".into())),
            ("BaseFont", Object::Name(name.into())),
        ])
    }

    #[test]
    fn every_sign_has_its_number() {
        for table in [LARGE, SIGNS, LETTERS] {
            assert!(table.iter().all(|row| row.chars().count() == 16));
        }
        for (names, signs) in [(SIGN_NAMES, SIGNS), (LETTER_NAMES, LETTERS)] {
            for (names, signs) in names.iter().zip(signs) {
                assert!([1, 15, 16].contains(&names.split(' ').count()), "{signs}");
            }
        }
        assert_eq!(by_name(Kind::Signs, "nabla"), Some('∇'));
        assert_eq!(by_name(Kind::Letters, "omega"), Some('ω'));
        assert_eq!(LARGE[5].chars().nth(0xa), Some('∫'));
        assert_eq!(SIGNS[6].chars().nth(0xb), Some('∥'));
        assert_eq!(LETTERS[2].chars().nth(1), Some('ω'));
    }

    #[test]
    fn an_integral_is_no_letter() {
        let list = b"1 beginbfrange <41> <5a> <0041> endbfrange";
        let found = signs(&font("ABCDEF+CMEX10"), &HashMap::new(), Some(list));
        assert!(found.contains(&(0x5a, '∫')) && found.contains(&(0x58, '∑')));
        let list = b"3 beginbfchar <0b> <fffd> <0c> <03b2> <61> <0061> endbfchar";
        let found = signs(&font("CMMI12"), &HashMap::new(), Some(list));
        assert!(found.contains(&(0x0b, 'α')));
        assert!(!found.iter().any(|(code, _)| [0x0c, 0x61].contains(code)));
        let list = b"1 beginbfchar <03> <fffd> endbfchar";
        let found = signs(&font("MSAM10"), &HashMap::new(), Some(list));
        assert!(found.contains(&(0x03, '□')) && found.contains(&(0x49, '▶')));
        let list = b"1 beginbfrange <00> <0a> <fffd> endbfrange";
        let found = signs(&font("CMR10"), &HashMap::new(), Some(list));
        assert_eq!((found.len(), found[0]), (11, (0, 'Γ')));
        assert!(signs(&font("CMR10"), &HashMap::new(), None).is_empty());
        assert!(signs(&font("Times-Roman"), &HashMap::new(), None).is_empty());
    }

    #[test]
    fn names_say_more_than_numbers() {
        let with = |name: &str| {
            let mut font = font(name);
            font.set("Encoding", Object::Null);
            font
        };
        let names = |names: &[(u8, &str)]| -> HashMap<u8, String> {
            names
                .iter()
                .map(|(n, name)| (*n, name.to_string()))
                .collect()
        };
        let large = names(&[
            (1, "summationdisplay"),
            (2, "parenleftBigg"),
            (3, "bracketrightbt"),
            (4, "braceex"),
            (5, "unknown"),
        ]);
        let found = signs(&with("CMEX10"), &large, None);
        assert_eq!(found, [(1, '∑'), (2, '('), (3, '⎦'), (4, '⎪')]);
        // A Mac gives the signs new numbers, and a list that knows nothing.
        let letters = names(&[(33, "lambda"), (34, "nu"), (35, "x")]);
        let list = b"1 beginbfchar <21> <0000> <22> <21e5> <23> <0078> endbfchar";
        let found = signs(&with("CMMI12"), &letters, Some(list));
        assert_eq!(found, [(33, 'λ'), (34, 'ν')]);
        assert!(signs(&with("CMMI12"), &names(&[]), Some(list)).is_empty());
    }
}
