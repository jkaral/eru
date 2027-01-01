//! "WW2", "World War II" and "Second World War" are one thing, and so are CO2 and carbon dioxide. A
//! search for one name looks for the others too.

use super::db::is_common;
use super::initials_at;

/// Names for the same, with "/" between them. A formula is found however it is written, so here it
/// is only for its name.
const SAME: &str = "ww1/wwi/world war 1/world war i/world war one/first world war
ww2/wwii/world war 2/world war ii/world war two/second world war
us/united states
usa/united states
ussr/soviet union
uk/united kingdom
un/united nations
eu/european union
nato/north atlantic treaty organization
who/world health organization
imf/international monetary fund
wto/world trade organization
nafta/north american free trade agreement
cia/central intelligence agency
ngo/non governmental organization
mlk/martin luther king
jfk/john f kennedy/john kennedy
fdr/franklin d roosevelt/franklin roosevelt
co2/carbon dioxide
nacl/sodium chloride
hcl/hydrochloric acid
h2so4/sulfuric acid/sulphuric acid
naoh/sodium hydroxide
nh3/ammonia
ch4/methane
dna/deoxyribonucleic acid
rna/ribonucleic acid
mrna/messenger rna
trna/transfer rna
atp/adenosine triphosphate
adp/adenosine diphosphate
pcr/polymerase chain reaction
cns/central nervous system
pns/peripheral nervous system
er/endoplasmic reticulum
nmr/nuclear magnetic resonance
hplc/high performance liquid chromatography
tlc/thin layer chromatography
h bond/hydrogen bond
redox/oxidation and reduction/oxidation reduction
oxidation state/oxidation number
limiting reagent/limiting reactant
mole ratio/molar ratio
mri/magnetic resonance imaging
ecg/ekg/electrocardiogram
eeg/electroencephalogram
bmi/body mass index
gfr/glomerular filtration rate
fsh/follicle stimulating hormone
lh/luteinizing hormone
tsh/thyroid stimulating hormone
adh/antidiuretic hormone
gaba/gamma aminobutyric acid
ssri/selective serotonin reuptake inhibitor
bp/blood pressure
gcs/glasgow coma scale
abg/arterial blood gas
stemi/st elevation myocardial infarction
dsm/diagnostic and statistical manual
gaap/generally accepted accounting principles
ebitda/earnings before interest taxes depreciation and amortization
esl/english as a second language
hr/heart rate
htn/hypertension
mi/myocardial infarction/heart attack
sob/shortness of breath
chf/congestive heart failure
lv/left ventricle
rv/right ventricle
fpr/false positive rate
tpr/true positive rate
copd/chronic obstructive pulmonary disease
dvt/deep vein thrombosis
uti/urinary tract infection
aki/acute kidney injury
ckd/chronic kidney disease
icu/intensive care unit
cbc/complete blood count
rbc/red blood cell
wbc/white blood cell
t2dm/type 2 diabetes/type ii diabetes
t1dm/type 1 diabetes/type i diabetes
gpcr/g protein coupled receptor
ros/reactive oxygen species
nadh/nicotinamide adenine dinucleotide
hiv/human immunodeficiency virus
ptsd/post traumatic stress disorder
ocd/obsessive compulsive disorder
adhd/attention deficit hyperactivity disorder
cbt/cognitive behavioral therapy/cognitive behavioural therapy
gdp/gross domestic product
cpi/consumer price index
npv/net present value
irr/internal rate of return
capm/capital asset pricing model
wacc/weighted average cost of capital
roi/return on investment
roe/return on equity
fdi/foreign direct investment
ppp/purchasing power parity
ppf/production possibility frontier/production possibilities frontier
ai/artificial intelligence
cpu/central processing unit
bfs/breadth first search
dfs/depth first search
bst/binary search tree
os/operating system
io/input output
ram/random access memory
api/application programming interface
tcp/transmission control protocol
dns/domain name system
fsm/finite state machine
dfa/deterministic finite automaton
cfg/context free grammar
lru/least recently used
fifo/first in first out
cnn/convolutional neural network
rnn/recurrent neural network
llm/large language model
oop/object oriented programming
ivt/intermediate value theorem
mvt/mean value theorem
ftc/fundamental theorem of calculus
gcd/greatest common divisor
lcm/least common multiple
rref/reduced row echelon form
mle/maximum likelihood estimation/maximum likelihood estimator
shm/simple harmonic motion
ode/ordinary differential equation
pde/partial differential equation
svd/singular value decomposition
pca/principal component analysis
pdf/probability density function
cdf/cumulative distribution function
clt/central limit theorem
anova/analysis of variance
ols/ordinary least squares
emf/electromotive force
ke/kinetic energy
pe/potential energy
gpe/gravitational potential energy
ac/alternating current
dc/direct current
ev/electron volt/electronvolt
ir/infrared
uv/ultraviolet
led/light emitting diode
rms/root mean square
cmb/cosmic microwave background
stp/standard temperature and pressure
sd/standard deviation
ci/confidence interval
iqr/interquartile range
pmf/probability mass function
iid/independent and identically distributed
mse/mean squared error/mean square error
rmse/root mean squared error/root mean square error
rct/randomized controlled trial/randomised controlled trial
ivp/initial value problem
iff/if and only if
wlog/without loss of generality
lhs/left hand side
rhs/right hand side
fft/fourier transform
tca/krebs cycle/citric acid cycle/tricarboxylic acid cycle
etc/electron transport chain
ap/action potential
snp/single nucleotide polymorphism
mhc/major histocompatibility complex
ecm/extracellular matrix
bmr/basal metabolic rate
gmo/genetically modified organism
hyperglycemia/hyperglycaemia/high blood sugar
hypoglycemia/hypoglycaemia/low blood sugar
hypertension/high blood pressure
hypotension/low blood pressure
tb/tuberculosis
ms/multiple sclerosis
ra/rheumatoid arthritis
pe/pulmonary embolism
tia/transient ischemic attack
gerd/gastroesophageal reflux disease/acid reflux
sti/std/sexually transmitted infection/sexually transmitted disease
nsaid/nonsteroidal anti inflammatory drug/non steroidal anti inflammatory drug
rr/respiratory rate
cpr/cardiopulmonary resuscitation
npo/nothing by mouth
prn/as needed
ivf/in vitro fertilization
ltm/long term memory
stm/short term memory
fmri/functional magnetic resonance imaging
asd/autism spectrum disorder
gad/generalized anxiety disorder
mdd/major depressive disorder
mpc/marginal propensity to consume
mps/marginal propensity to save
mrs/marginal rate of substitution
mc/marginal cost
mr/marginal revenue
ped/price elasticity of demand
atc/average total cost
avc/average variable cost
cogs/cost of goods sold
eps/earnings per share
dcf/discounted cash flow
ebit/earnings before interest and taxes
kpi/key performance indicator
hdi/human development index
ghg/greenhouse gas
scotus/supreme court
hre/holy roman empire
mad/mutually assured destruction
opec/organization of petroleum exporting countries
udhr/universal declaration of human rights
pov/point of view
sql/structured query language
gpu/graphics processing unit
lan/local area network
gui/graphical user interface
udp/user datagram protocol
nlp/natural language processing
gan/generative adversarial network
svm/support vector machine
knn/k nearest neighbors/k nearest neighbours
sgd/stochastic gradient descent/gradient descent
mst/minimum spanning tree
dag/directed acyclic graph
nfa/nondeterministic finite automaton
alu/arithmetic logic unit
lifo/last in first out
tdd/test driven development
pk/primary key
fk/foreign key
1nf/first normal form
2nf/second normal form
3nf/third normal form
bcnf/boyce codd normal form
erd/entity relationship diagram
1 to many/one to many
1 to 1/one to one
circle of fifths/circle of 5ths
css/cascading style sheets
html/hypertext markup language
http/hypertext transfer protocol
url/uniform resource locator
dbms/database management system
crud/create read update delete
json/javascript object notation
xml/extensible markup language
vpn/virtual private network
ide/integrated development environment
mvc/model view controller
ip address/internet protocol address
se/standard error
sem/standard error of the mean
glm/generalized linear model/generalised linear model
roc/receiver operating characteristic
auc/area under the curve
5 ht/serotonin
paracetamol/acetaminophen
adrenaline/epinephrine
noradrenaline/norepinephrine
salbutamol/albuterol
ach/acetylcholine
gi/gastrointestinal
iv/intravenous
crispr/clustered regularly interspaced short palindromic repeats
sds page/polyacrylamide gel electrophoresis
elisa/enzyme linked immunosorbent assay
lod/limit of detection
ibs/irritable bowel syndrome
ibd/inflammatory bowel disease
als/amyotrophic lateral sclerosis
csf/cerebrospinal fluid
bbb/blood brain barrier
ans/autonomic nervous system
pfc/prefrontal cortex
swot/strengths weaknesses opportunities threats
b2b/business to business
b2c/business to consumer
ipo/initial public offering
gnp/gross national product
aggregate demand/ad curve
qe/quantitative easing
naacp/national association for the advancement of colored people
kkk/ku klux klan
ira/irish republican army";

/// Short names that are also words of a language or parts of a name, like "Mrs".
const WORDS: [&str; 16] = [
    "ide", "ach", "als", "ans", "ira", "sem", "led", "mad", "etc", "mrs", "gad", "dag", "ped",
    "gan", "eps", "std",
];

/// Each name that a search has, and another name for it.
pub fn others(query: &str) -> Vec<(&'static str, &'static str)> {
    let query = without_points(query);
    let words: Vec<&str> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |name: &str| {
        let name: Vec<&str> = name.split(' ').collect();
        words.windows(name.len()).any(|at| {
            at.iter().zip(&name).all(|(word, part)| {
                // "Un" is a word in French, and "EU" isn't. "Who" is one in English.
                // Alone, it is what someone looks for.
                let is_word =
                    words.len() > 1 && (part.len() < 3 || is_common(part) || WORDS.contains(part));
                let is_name = name.len() > 1 || !is_word || !word.contains(char::is_lowercase);
                // "Electron volts", but "DNS" is no DN.
                let one = word.strip_suffix('s').filter(|_| name.len() > 1);
                is_name
                    && (word.eq_ignore_ascii_case(part)
                        || one.is_some_and(|w| w.eq_ignore_ascii_case(part)))
            })
        })
    };
    let mut out = vec![];
    for same in SAME.lines() {
        if let Some(one) = same.split('/').find(|name| has(name)) {
            out.extend(
                same.split('/')
                    .filter(|n| !has(n))
                    .map(|other| (one, other)),
            );
        }
    }
    out
}

/// "U.S." as "US", and "I/O" as "IO".
fn without_points(query: &str) -> String {
    let words = query.split(' ').map(|word| {
        let mut parts = word
            .trim_end_matches(['.', ',', '?', '!'])
            .split(['.', '/']);
        let is_short =
            |part: &str| part.len() == 1 && part.bytes().all(|b| b.is_ascii_alphabetic());
        match parts.clone().count() > 1 && parts.all(is_short) {
            true => word.replace(['.', '/'], ""),
            false => word.to_string(),
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// Where another name stands in a text: "U.S." for "us", or "Non-Governmental Organization".
pub fn find(text: &str, name: &str) -> Option<(usize, usize)> {
    if !name.contains(' ') && name.len() < 6 {
        return match name {
            "io" => ["I/O", "i/o"].iter().find_map(|io| {
                let at = text.find(io)?;
                Some((at, at + io.len()))
            }),
            // "GO TO US" in capitals is no country.
            "us" | "who" => ["U.S", "US ", "W.H.O", "WHO "]
                .iter()
                .filter(|n| n.replace('.', "").trim().eq_ignore_ascii_case(name))
                .find_map(|n| {
                    let at = text.match_indices(n).map(|(at, _)| at);
                    let mut at = at.filter(|at| !text[..*at].ends_with(char::is_alphanumeric));
                    at.next().map(|at| (at, at + n.trim().len()))
                }),
            // One capital, like "Ev" in a name would have.
            "ev" => text
                .match_indices("eV")
                .map(|(at, ev)| (at, at + ev.len()))
                .find(|(from, to)| {
                    !text[..*from].ends_with(char::is_alphabetic)
                        && !text[*to..].starts_with(char::is_alphanumeric)
                }),
            _ => initials_at(text, name),
        };
    }
    let parts: Vec<&str> = name.split(' ').collect();
    let lower = text.to_ascii_lowercase();
    lower.match_indices(parts[0]).find_map(|(from, _)| {
        let mut end = from;
        for (i, part) in parts.iter().enumerate() {
            let rest = &lower[end..];
            let gap = rest.len() - rest.trim_start_matches([' ', '-', '.', '\n']).len();
            if gap > 2 || i > 0 && gap == 0 || !rest[gap..].starts_with(part) {
                return None;
            }
            end += gap + part.len();
        }
        end += usize::from(lower[end..].starts_with('s'));
        let is_apart = !lower[..from].ends_with(char::is_alphanumeric)
            && !lower[end..].starts_with(char::is_alphanumeric);
        is_apart.then_some((from, end))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_found_by_its_other_names() {
        for (query, text, yes) in [
            ("united states", "The U.S. entered the war", true),
            ("U.S.", "the United States entered", true),
            ("IMF", "the International\nMonetary Fund", true),
            ("ngo", "Non-Governmental Organizations", true),
            ("WHO", "the World Health Organization", true),
            ("world health organization", "the W.H.O. said", true),
            ("jfk", "John F. Kennedy was shot", true),
            ("i/o", "input and output", false),
            ("input output", "I/O devices", true),
            ("who won", "the World Health Organization", false),
            ("tell us", "the United States", false),
            ("united states", "it helps us now", false),
            ("imf", "the international fund", false),
            ("electron volts", "a gap of 1.1eV", true),
            ("LED", "a light-emitting diode", true),
            ("who led the army", "a light-emitting diode", false),
            ("light emitting diode", "she led us", false),
            ("primary key", "Each table has a PK", true),
            ("fk", "a foreign key points there", true),
            ("circle of 5ths", "The circle of fifths", true),
            ("ww1", "World War 1 began", true),
            ("serotonin", "5-HT is made here", true),
            ("1 to many", "a one-to-many relation", true),
            (
                "an ide for java",
                "an integrated development environment",
                false,
            ),
            ("paracetamol", "Acetaminophen is safe", true),
        ] {
            let found = others(query).iter().any(|(_, o)| find(text, o).is_some());
            assert_eq!(found, yes, "{query} in {text}");
        }
        let text = "é the U.S. é";
        let (from, to) = find(text, "us").unwrap();
        assert_eq!(&text[from..to], "U.S");
    }
}
