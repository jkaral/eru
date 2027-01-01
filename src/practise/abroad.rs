//! The names that parts of a note have in German, French, Spanish, Italian, Portuguese and Dutch,
//! where they say nothing about a subject. A name that is also a subject in one of these languages
//! stays out: "Aufgaben" of the liver is what it does, and "tiempo" is time in physics.

/// Parts of any note that are about the course or the day.
pub const ANY_NOTE: &[&str] = &[
    "to-dos",
    "hausaufgaben",
    "einkaufsliste",
    "sprechstunde",
    "sprechzeiten",
    "nächste schritte",
    "siehe auch",
    "verwandte notizen",
    "à faire",
    "liste de courses",
    "prochaines étapes",
    "heures de bureau",
    "voir aussi",
    "pendientes",
    "por hacer",
    "lista de la compra",
    "próximos pasos",
    "horario de atención",
    "ver también",
    "véase también",
    "da fare",
    "cose da fare",
    "lista della spesa",
    "prossimi passi",
    "orario di ricevimento",
    "vedi anche",
    "a fazer",
    "lista de compras",
    "próximos passos",
    "horário de atendimento",
    "ver também",
    "veja também",
    "te doen",
    "boodschappen",
    "boodschappenlijst",
    "volgende stappen",
    "spreekuur",
    "zie ook",
];
/// Parts that a note of a day has. Two of them tell what it is.
pub const SIGNS: &[&str] = &[
    "to-dos",
    "aufgaben",
    "dankbarkeit",
    "dankbar für",
    "gewohnheiten",
    "einkaufen",
    "einkaufsliste",
    "essen",
    "mahlzeiten",
    "training",
    "stimmung",
    "schlaf",
    "wetter",
    "prioritäten",
    "morgen",
    "zitat des tages",
    "tâches",
    "à faire",
    "habitudes",
    "courses",
    "repas",
    "sport",
    "humeur",
    "sommeil",
    "météo",
    "priorités",
    "demain",
    "citation du jour",
    "tareas",
    "pendientes",
    "por hacer",
    "gratitud",
    "hábitos",
    "compras",
    "comidas",
    "ejercicio",
    "estado de ánimo",
    "sueño",
    "clima",
    "prioridades",
    "mañana",
    "frase del día",
    "da fare",
    "compiti",
    "gratitudine",
    "abitudini",
    "spesa",
    "pasti",
    "allenamento",
    "umore",
    "sonno",
    "meteo",
    "priorità",
    "domani",
    "tarefas",
    "a fazer",
    "gratidão",
    "refeições",
    "treino",
    "humor",
    "sono",
    "amanhã",
    "frase do dia",
    "taken",
    "te doen",
    "dankbaarheid",
    "gewoontes",
    "boodschappen",
    "maaltijden",
    "eten",
    "sporten",
    "stemming",
    "slaap",
    "weer",
    "prioriteiten",
];
/// More of them, which a lecture can have too.
pub const DAY: &[&str] = &[
    "tagesplan",
    "termine",
    "hausaufgaben",
    "tagebuch",
    "reflexion",
    "ziele",
    "ziele für heute",
    "plan für morgen",
    "devoirs",
    "réflexion",
    "réflexions",
    "objectifs",
    "objectifs du jour",
    "rendez-vous",
    "horario",
    "deberes",
    "diario",
    "reflexión",
    "objetivos",
    "metas",
    "citas",
    "impegni",
    "appuntamenti",
    "riflessioni",
    "obiettivi",
    "horário",
    "diário",
    "reflexão",
    "planning",
    "afspraken",
    "huiswerk",
    "dagboek",
    "reflectie",
    "doelen",
];
/// Folders and titles of notes about days.
pub const DIARIES: &[&str] = &[
    "tagebuch",
    "tagesnotizen",
    "tägliche notizen",
    "notes quotidiennes",
    "notes journalières",
    "journal intime",
    "diario",
    "notas diarias",
    "note giornaliere",
    "diário",
    "notas diárias",
    "dagboek",
    "dagelijkse notities",
];
#[rustfmt::skip]
const WEEKDAYS: &[&str] = &[
    "montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag",
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    "lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo",
    "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica",
    "segunda", "terça", "quarta", "quinta", "sexta", "feira",
    "maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag", "zondag",
];
#[rustfmt::skip]
const MONTHS: &[&str] = &[
    "januar", "februar", "märz", "mai", "juni", "juli", "oktober", "dezember",
    "janvier", "février", "mars", "avril", "juin", "juillet", "août", "septembre", "octobre",
    "novembre", "décembre",
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre",
    "octubre", "noviembre", "diciembre",
    "gennaio", "febbraio", "aprile", "maggio", "giugno", "luglio", "settembre", "ottobre",
    "dicembre",
    "janeiro", "fevereiro", "março", "maio", "junho", "julho", "setembro", "outubro", "novembro",
    "dezembro",
    "januari", "februari", "maart", "mei", "augustus",
    "april", "august", "september", "november", "december",
    // Between them: "7 de diciembre", "den 7."
    "de", "del", "di", "le", "den", "der",
];
#[rustfmt::skip]
const PLACES: &[&str] = &[
    "vorlesung", "woche", "kapitel", "stunde", "seminar", "übung", "teil",
    "cours", "semaine", "chapitre", "séance", "leçon", "partie",
    "clase", "semana", "capítulo", "lección", "tema",
    "lezione", "settimana", "capitolo",
    "aula",
    "les", "college", "week", "hoofdstuk", "deel",
    "المحاضرة", "محاضرة", "الفصل", "الأسبوع", "الدرس", "الوحدة", "جلسه", "درس", "هفته",
    "הרצאה", "שיעור", "פרק", "שבוע", "יחידה",
];

/// "Montag, 7. Dezember" and "7 de diciembre de 2026". "Mars" is a planet too, so a month
/// alone is no date.
pub fn is_date(line: &str) -> bool {
    let words = words(line);
    let is_day = |word: &String| is_number(word) || WEEKDAYS.contains(&word.as_str());
    words.first().is_some_and(is_day)
        && words
            .iter()
            .all(|word| is_day(word) || MONTHS.contains(&word.as_str()))
}

/// "Vorlesung 5" and "Woche 3, Teil 2" say where in a course something is.
pub fn is_place(line: &str) -> bool {
    let words = words(line);
    let is_name = |word: &String| PLACES.contains(&word.as_str());
    words.iter().any(|word| is_number(word))
        && words.iter().all(|word| is_number(word) || is_name(word))
}

fn is_number(word: &str) -> bool {
    word.chars().all(|c| c.is_ascii_digit())
}

fn words(line: &str) -> Vec<String> {
    let words = line.split(|c: char| !c.is_alphanumeric());
    let words = words.filter(|word| !word.is_empty());
    words.map(str::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_lectures_are_known_in_other_languages() {
        for date in [
            "Montag, 7. Dezember",
            "lundi 7 décembre 2026",
            "7 de diciembre de 2026",
            "Segunda-feira",
        ] {
            assert!(is_date(date), "{date}");
        }
        for name in ["Mars", "Mars 2020", "Le 7 familles", "Osmose", ""] {
            assert!(!is_date(name), "{name}");
        }
        for place in ["Vorlesung 5", "Woche 3, Teil 2", "Clase 12"] {
            assert!(is_place(place), "{place}");
        }
        for name in ["Tema", "Vorlesung 5 Osmose"] {
            assert!(!is_place(name), "{name}");
        }
    }
}
