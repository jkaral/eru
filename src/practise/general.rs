//! Headings that say nothing without what they are about. "Definition" and "Results" can be in
//! every note of a course, so as a question they need the title of the note behind them.

use super::ASKS;
use crate::lessons::only_letters;

/// In small letters and without accents, in English, German, French, Spanish, Portuguese, Italian
/// and Dutch.
const GENERAL: &str = "
abstract aim aims advantages analysis answer answers apparatus application applications background basics
calculation calculations causes characteristics comparison conclusion conclusions consequences
data data_analysis definition definitions derivation description diagram disadvantages discussion
effects equation equations equipment evaluation example examples exceptions explanation facts features findings
figure formula formulas formulae function functions goal goals history hypothesis important
interpretation intro introduction key_concepts key_facts key_ideas key_points key_takeaways key_terms
lab_report limitations main_idea main_ideas main_points materials meaning method methods
methodology notation note notes objective objectives observations outcome outcomes overview practice
problem problems procedure process proof properties purpose question questions recap remark remarks
result results review rules significance sources_of_error solution solutions stages steps strategy structure summary
discussion_question discussion_questions clicker_question review_question review_questions practice_question
practice_questions practice_problem practice_problems learning_check check_your_understanding concept_check case_study
symptoms table takeaways terms theorem theory treatment types uses variables vocabulary worked_example
worked_examples

author setting plot characters main_characters theme themes main_themes symbols symbolism quotes key_quotes important_quotes
quotations context historical_context thesis thesis_statement topic_sentence evidence argument arguments main_argument
main_arguments counterargument counterarguments claim tone genre narrator narration style rhyme_scheme message
research_question sample participants my_thoughts thoughts criticism criticisms strengths weaknesses
strengths_and_weaknesses pros cons pros_and_cons pros_cons advantages_and_disadvantages key_vocabulary key_vocab vocab
key_people key_figures key_dates key_events key_questions timeline dates people
signs signs_and_symptoms signs_symptoms diagnosis risk_factors complications prevention pathophysiology epidemiology
etiology aetiology prognosis management indications contraindications side_effects adverse_effects dosage mechanism
mechanism_of_action clinical_features differential_diagnosis vitals patient take_home_points take_home_messages take_home_message
origins clinical_presentation presentation investigations
issue issues holding rule reasoning ruling dissent procedural_history case_facts legal_issue

figuren charaktere hauptfiguren themen thema zitate inhalt personen handlung ort_und_zeit erzahler sprache symptome
diagnose therapie ursache szene
personnages themes_principaux citations contexte intrigue symptomes traitement diagnostic
personajes temas citas contexto trama sintomas tratamiento diagnostico

anwendung anwendungen aufbau aufgabe beispiel beispiele beweis definitionen durchfuhrung
eigenschaften einfuhrung einleitung ergebnis ergebnisse erklarung fazit folgen formel formeln
geschichte losung merkmale nachteile satz theorie uberblick ursachen vorteile wichtig ziel ziele
zusammenfassung fehlerquellen fehlerbetrachtung fehleranalyse deutung schlussfolgerung versuchsaufbau vermutung auswertung beobachtung beobachtungen hypothese material materialien

avantages hypothese_de_depart sources_d_erreur protocole_experimental mode_operatoire but causes conclusion consequences demonstration exemple exemples explication formule formules
histoire inconvenients materiel protocole methode objectif objectifs preuve proprietes regles remarque remarques resultat
resultats resume theoreme

caracteristicas fuentes_de_error causas conclusion conclusiones consecuencias definicion definiciones demostracion
ejemplo ejemplos formula hipotesis historia introduccion materiales metodo objetivo objetivos procedimiento propiedades
resultado resultados resumen teorema teoria tipos ventajas desventajas

metodos materiais procedimento hipotese observacoes discussao fontes_de_erro conclusao conclusoes consequencias definicao definicoes demonstracao exemplo exemplos introducao propriedades
resumo vantagens desvantagens

caratteristiche conclusione conclusioni conseguenze definizione definizioni dimostrazione esempio
esempi introduzione metodo metodi metodologia procedimento materiali ipotesi osservazioni discussione calcoli analisi_dei_dati fonti_di_errore obiettivo obiettivi proprieta riassunto risultati storia vantaggi svantaggi

betekenis bewijs conclusie definitie definities doel eigenschappen gevolgen inleiding kenmerken
nadelen oorzaken werkwijze materiaal benodigdheden waarneming waarnemingen discussie onderzoeksvraag foutenbronnen verwerking resultaat resultaten samenvatting stelling voorbeeld voorbeelden voordelen

تعريف التعريف مقدمة المقدمة خاتمة الخاتمة ملخص الملخص الخلاصة أمثلة مثال الأهمية الأهداف النتائج المزايا العيوب الأسباب
الخصائص الوظائف الأنواع ملاحظات تعریف مقدمه خلاصه مثال نتیجه مزایا معایب
הגדרה הגדרות מבוא סיכום דוגמה דוגמאות יתרונות חסרונות תכונות סיבות מטרה תוצאות מסקנות הערות
";

/// Parts of a book or a course. "Chapter 1" alone says nothing, but "Chapter 1: Water" is a title.
const PARTS: [&str; 17] = [
    "chapter",
    "chapters",
    "act",
    "scene",
    "section",
    "part",
    "paragraph",
    "body paragraph",
    "stanza",
    "verse",
    "unit",
    "week",
    "lesson",
    "lecture",
    "session",
    "kapitel",
    "chapitre",
];

pub fn is_part(heading: &str) -> bool {
    PARTS.contains(&only_letters(heading).as_str())
}

/// Is this heading the same in many notes? "Example 2" and "3. Results (continued)" are too.
pub fn is_general(heading: &str) -> bool {
    let name = only_letters(heading);
    let name = [" continued", " cont", " contd"]
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(&name);
    let is_it = |word: &str| word.split('_').eq(name.split(' '));
    !name.is_empty() && (PARTS.contains(&name) || GENERAL.split_whitespace().any(is_it))
}

/// Are there only questions in this text? With no answers under them there is nothing to look at.
pub fn is_only_questions(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let is_question = |line: &str| line.trim_end_matches(['*', '_', ' ']).ends_with(ASKS);
    lines.clone().next().is_some() && lines.all(is_question)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heading_that_says_nothing_gets_its_subject() {
        for name in [
            "Definition",
            "3. Results:",
            "Example 2",
            "Example (continued)",
            "Key Points",
            "Résumé",
            "Einführung",
            "Définition",
            "Key quotes",
            "Chapter 3",
            "Body paragraph 1",
            "Signs & Symptoms",
            "Side effects",
        ] {
            assert!(is_general(name), "{name}");
        }
        for name in [
            "Osmosis",
            "Example of osmosis",
            "Chapter 3: The party",
            "Act of Supremacy",
            "Enzymes: Definition",
            "",
            "42",
        ] {
            assert!(!is_general(name), "{name}");
        }
    }

    #[test]
    fn a_list_of_questions_has_no_answers() {
        assert!(is_only_questions("- What splits water?\n\n2. **Why?**\n"));
        assert!(!is_only_questions("What splits water?\nLight does."));
        assert!(!is_only_questions(""));
    }
}
