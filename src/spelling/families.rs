//! Words that belong together, but that the word index keeps apart: "evolve" and "evolution",
//! "genetic" and "genes". The endings that it does know, as in "capitalism", aren't here.

const FAMILIES: &str = "absorb absorption absorbance
adsorb adsorption
abstain abstinence
acquire acquisition
add addition additive
anxious anxiety
apply application
assume assumption
bacterium bacterial
chemical chemistry chemist
circle circular
clinic clinical
collide collision
colony colonial colonize colonise
compete competition
compose composition
comprehend comprehension
conceive conception
conclude conclusion
condense condensation
confuse confusion
conquer conquest
consume consumption consumer
contract contraction
converge convergence
convert conversion
corrode corrosion
decide decision
deduce deduction
define definition
democratic democracy democrat
depress depression
derive derivation
describe description
destroy destruction
deviate deviation
diagnose diagnosis diagnostic
differentiate differentiation
diffuse diffusion
digest digestion digestive
dilute dilution
dissolve dissolution
distribute distribution
diverge divergence
divide division
economy economic economist
emit emission
empire imperial
enzyme enzymatic
erode erosion
erupt eruption
evade evasion
evolve evolution evolutionary
exclude exclusion
expand expansion
explain explanation
explode explosion explosive
extinct extinction
family familial
function functional
gene genetic genetics
govern government governor
grow growth
gravity gravitational
heredity hereditary
history historical historian
hypothesis hypothesize hypothesise
imitate imitation
include inclusion
induce induction
infect infection
infer inference
inhibit inhibition inhibitor
integrate integration integral
intervene intervention
invade invasion
invert inversion
invest investment
justify justification
king kingdom
magnet magnetic magnetism
marry marriage
metal metallic
modify modification
molecule molecular
monarch monarchy
move movement
multiply multiplication
muscle muscular
nerve nervous
nucleus nuclear
number numerical
nutrient nutrition nutritional
omit omission
optimum optimal optimize optimise
oxidize oxidise oxidation
oxygen oxygenated
perceive perception
permit permission
persuade persuasion persuasive
planet planetary
poem poetry poetic poet
politics political politician
precede precedent
predict prediction
produce production
prescribe prescription
prove proof
receive reception
reduce reduction
repel repulsion
resolve resolution
respire respiration respiratory
revolt revolution revolutionary
science scientific scientist
seize seizure
simplify simplification
solve solution
species speciation
sphere spherical
strong strength
suspend suspension
symmetry symmetrical symmetric
synthesis synthesize synthesise synthetic
theory theoretical
tragedy tragic
transcribe transcription
transform transformation
transmit transmission
triangle triangular
vary variation variance variable
vein venous
artery arterial
virus viral
war wartime
weigh weight
alga algae algal
aristotle aristotelian
axis axes
boole boolean
buddha buddhism buddhist
byzantium byzantine
calvin calvinism calvinist
cell cellular
confucius confucian confucianism
crisis crises
criterion criteria
darwin darwinian darwinism
descartes cartesian
ellipse elliptical elliptic
euclid euclidean
exponent exponential
freud freudian
fungus fungi fungal
gauss gaussian
glacier glacial glaciation
heart cardiac
hegel hegelian
hobbes hobbesian
hyperbola hyperbolic
kant kantian
keynes keynesian keynesianism
kidney renal
larva larvae larval
lenin leninism leninist
liver hepatic
lung pulmonary
luther lutheran lutheranism
machiavelli machiavellian
malthus malthusian
mao maoism maoist
marx marxism marxist marxian
mendel mendelian
newton newtonian
parabola parabolic
pavlov pavlovian
phenomenon phenomena
plato platonic platonism
shakespeare shakespearean
slave slavery enslaved enslavement
spectrum spectra spectral
stalin stalinism stalinist
stomach gastric
victoria victorian";

/// Endings of the names of fields and what belongs to them. A word made like this that isn't in the
/// notes is never looked for.
const ENDINGS: &[(&str, &str)] = &[
    ("ology", "ological"),
    ("ology", "ologist"),
    ("ography", "ographic"),
    ("ography", "ographical"),
    ("ography", "ographer"),
    ("osophy", "osophical"),
    ("osophy", "osopher"),
    ("onomy", "onomic"),
    ("onomy", "onomical"),
    ("ometry", "ometric"),
    ("ometry", "ometrical"),
    ("osis", "otic"),
    ("lysis", "lytic"),
    ("lysis", "lyse"),
    ("lysis", "lyze"),
    ("genesis", "genetic"),
    ("ectomy", "ectomies"),
    ("archy", "archical"),
    ("pathy", "pathic"),
    ("trophy", "trophic"),
    ("synthesis", "synthetic"),
    ("synthesis", "synthesize"),
    ("synthesis", "synthesise"),
];

/// The others in the family of a word in small letters. Only what is in the notes counts.
pub fn relatives(word: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut add = |other: String| {
        if other != word && !out.contains(&other) {
            out.push(other);
        }
    };
    let plain = word.strip_suffix('s').unwrap_or(word);
    for family in FAMILIES.lines() {
        if family.split(' ').any(|w| w == word || w == plain) {
            let others = family.split(' ').filter(|w| *w != plain);
            others.for_each(|w| add(w.to_string()));
        }
    }
    for (one, other) in ENDINGS {
        for (from, to) in [(one, other), (other, one)] {
            // "Logical" is no field.
            if let Some(start) = word.strip_suffix(from).filter(|s| s.len() >= 2) {
                add(format!("{start}{to}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_family_of_a_word() {
        for (word, other, yes) in [
            ("evolve", "evolution", true),
            ("evolution", "evolve", true),
            ("genes", "genetic", true),
            ("biological", "biology", true),
            ("philosophy", "philosopher", true),
            ("osmotic", "osmosis", true),
            ("photosynthesis", "photosynthetic", true),
            ("marxism", "marx", true),
            ("renal", "kidney", true),
            ("spectra", "spectrum", true),
            ("evolve", "evolves", false),
            ("logical", "logy", false),
        ] {
            let found = relatives(word).iter().any(|w| w == other);
            assert_eq!(found, yes, "{word} and {other}");
        }
        assert!(relatives("").is_empty() && relatives("é").is_empty());
        for family in FAMILIES.lines() {
            assert!(family.split(' ').count() > 1, "{family}");
        }
    }
}
