//! "WW2", "World War II" and "Second World War" are one thing, and so are CO2 and carbon dioxide. A
//! search for one name looks for the others too.

/// Names for the same, with "/" between them. A formula is found however it is written, so here it
/// is only for its name.
const SAME: &str = "ww1/wwi/world war 1/world war i/world war one/first world war
ww2/wwii/world war 2/world war ii/world war two/second world war
usa/united states
ussr/soviet union
uk/united kingdom
un/united nations
eu/european union
nato/north atlantic treaty organization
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
hiv/human immunodeficiency virus
ptsd/post traumatic stress disorder
ocd/obsessive compulsive disorder
adhd/attention deficit hyperactivity disorder
cbt/cognitive behavioral therapy/cognitive behavioural therapy
gdp/gross domestic product
cpi/consumer price index
npv/net present value
irr/internal rate of return
ai/artificial intelligence
cpu/central processing unit
bfs/breadth first search
dfs/depth first search
bst/binary search tree
oop/object oriented programming
ode/ordinary differential equation
pde/partial differential equation
svd/singular value decomposition
pca/principal component analysis
pdf/probability density function
cdf/cumulative distribution function
clt/central limit theorem
anova/analysis of variance
ols/ordinary least squares
emf/electromotive force";

/// Each name that a search has, and another name for it.
pub fn others(query: &str) -> Vec<(&'static str, &'static str)> {
    let words: Vec<&str> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |name: &str| {
        let name: Vec<&str> = name.split(' ').collect();
        words.windows(name.len()).any(|at| {
            at.iter().zip(&name).all(|(word, part)| {
                // "Un" is a word in French, and "EU" isn't.
                let is_name =
                    name.len() > 1 || part.len() > 2 || !word.contains(char::is_lowercase);
                is_name && word.eq_ignore_ascii_case(part)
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
