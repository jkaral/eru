//! A lab report without headings: "**Aim:** …", "**Results:** …", each on a line of its own. They are
//! parts of the note like those below headings.

use crate::lessons::only_letters;
use crate::practise::general;

/// Of these, a report has one. "Definition:" and "Example:" belong together, whatever they are about.
const KINDS: &str = "
aim aims purpose objective objectives hypothesis equipment apparatus materials method methods procedure
observations result results findings data analysis data_analysis calculations discussion evaluation
sources_of_error conclusion conclusions
ziel hypothese material materialien durchfuhrung beobachtung beobachtungen ergebnis ergebnisse auswertung fazit
fehlerquellen fehlerbetrachtung fehleranalyse deutung schlussfolgerung versuchsaufbau vermutung
but objectif materiel methode protocole resultat resultats interpretation
hypothese_de_depart sources_d_erreur protocole_experimental mode_operatoire
objetivo hipotesis materiales metodo procedimiento observaciones resultados discusion conclusiones
fuentes_de_error
obiettivo obiettivi ipotesi materiali metodi osservazioni risultati calcoli analisi_dei_dati discussione conclusione conclusioni
fonti_di_errore
doel onderzoeksvraag werkwijze materiaal benodigdheden waarneming waarnemingen resultaat resultaten verwerking discussie conclusie foutenbronnen
objetivos hipotese materiais metodos observacoes discussao conclusao conclusoes fontes_de_erro
";
const FEWEST: usize = 3;
/// No label is longer.
const LONGEST: usize = 30;

/// The labels of a report, and where the text behind each of them begins. Empty when a label comes twice:
/// those are a few studies, each with its own.
pub fn labels<'a>(lines: &[(&'a str, bool)]) -> Vec<Option<(&'a str, usize)>> {
    let found = |(line, code): &(&'a str, bool)| label(line).filter(|_| !code);
    let all: Vec<_> = lines.iter().map(found).collect();
    let mut names: Vec<String> = all.iter().flatten().map(|l| only_letters(l.0)).collect();
    let count = names.len();
    names.sort();
    names.dedup();
    if count < FEWEST || names.len() < count {
        return vec![None; lines.len()];
    }
    all
}

/// Is this the top of a report: its title, and "Name: Anna" and "Date: 3 March" below it?
pub fn is_head(text: &str) -> bool {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(first) = lines.next() else {
        return false;
    };
    let is_field = |line: &str| {
        let field = line.split_once(':');
        field.is_some_and(|(name, _)| name.split_whitespace().count() <= 3)
            && line.chars().count() <= LONGEST * 2
    };
    first.chars().count() <= LONGEST * 3 && !first.ends_with('.') && lines.all(is_field)
}

/// "**Aim:** find out", "**Aim**: find out", "- Aim: find out" and "Aim: find out"
fn label(line: &str) -> Option<(&str, usize)> {
    let (front, text) = line.split_once(':')?;
    let name = front.trim_start_matches(['-', '*', '_', ' ', '\t']);
    let name = name.trim_end_matches(['*', '_']);
    let is_kind = || {
        let name = only_letters(name);
        let is_it = |kind: &str| kind.split('_').eq(name.split(' '));
        KINDS.split_whitespace().any(is_it) && general::is_general(&name)
    };
    let is_name = name.chars().count() <= LONGEST && name.starts_with(char::is_uppercase);
    if !is_name || !is_kind() {
        return None;
    }
    // The stars behind the colon belong to the label, but those of the next word don't.
    let marks = text.len() - text.trim_start_matches(['*', '_']).len();
    let is_open =
        front.trim_start_matches(['-', ' ', '\t']).starts_with("**") && !front.ends_with('*');
    let marks = if is_open { marks } else { 0 };
    let text = text[marks..].trim_start_matches([' ', '\t']);
    Some((name, line.len() - text.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_found() {
        for (line, wanted) in [
            ("**Aim:** find the speed", Some(("Aim", "find the speed"))),
            ("**Results**: *all* of it", Some(("Results", "*all* of it"))),
            ("- Method: weigh it", Some(("Method", "weigh it"))),
            ("Durchführung:", Some(("Durchführung", ""))),
            (
                "Sources of error: my eyes",
                Some(("Sources of error", "my eyes")),
            ),
            ("Fehlerquellen: nass", Some(("Fehlerquellen", "nass"))),
            ("The result: nothing", None),
            ("results: nothing", None),
            ("Definition: a salt", None),
            ("Aim", None),
            (":", None),
        ] {
            let found = label(line).map(|(name, at)| (name, &line[at..]));
            assert_eq!(found, wanted, "{line}");
        }
    }

    #[test]
    fn a_report_has_each_label_once() {
        let count = |note: &str| {
            let lines: Vec<(&str, bool)> = note.lines().map(|l| (l, false)).collect();
            labels(&lines).iter().flatten().count()
        };
        assert_eq!(count("Aim: a\nMethod: b\nmore\nResults: c"), 3);
        assert_eq!(count("Aim: a\nResults: c"), 0);
        let study = "Aim: a\nMethod: b\nResults: c\n";
        assert_eq!(count(&format!("# Milgram\n{study}# Asch\n{study}")), 0);
    }
}
