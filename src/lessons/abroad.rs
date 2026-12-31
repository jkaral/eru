//! Folders inside a course in other languages than English: "Übungen", "TD 3", "Apuntes".

/// In small letters and without accents, each once in singular and once in plural.
const PARTS: &str = "
vorlesung vorlesungen vorlesungsfolien vorlesungsnotizen vorlesungsunterlagen folie folien skript skripte
ubung ubungen ubungsblatt ubungsblatter ubungsaufgaben aufgabe aufgaben aufgabenblatt aufgabenblatter
losung losungen musterlosung musterlosungen hausaufgabe hausaufgaben hausubung hausubungen blatt blatter
arbeitsblatt arbeitsblatter klausur klausuren altklausur altklausuren probeklausur probeklausuren
klausurvorbereitung prufung prufungen prufungsvorbereitung tutorium tutorien praktikum praktika protokoll
protokolle seminare mitschrift mitschriften notiz notizen meine_notizen zusammenfassung zusammenfassungen
karteikarten formelsammlung formelsammlungen unterlagen material materialien anhang anhange lernzettel
kapitel woche wochen einheit einheiten thema themen teil abschnitt stunde stunden
cours cours_magistral cours_magistraux cm td tp travaux_diriges travaux_pratiques exercice exercices
corrige corriges correction corrections devoir devoirs examen examens examen_final partiel partiels
annale annales controle controles diapo diapos diapositive diapositives fiche fiches fiches_de_revision
revisions resume resumes mes_notes notes_de_cours polycopie polycopies semaine semaines chapitre chapitres
unite unites seance seances partie parties piece_jointe pieces_jointes ressource ressources
clase clases clase_teorica clases_teoricas clase_practica clases_practicas teoria practica practicas apunte
apuntes mis_apuntes ejercicio ejercicios solucion soluciones tarea tareas deber deberes examenes parcial
parciales examen_parcial examenes_parciales finales resumen resumenes diapositivas presentacion
presentaciones laboratorio laboratorios semana semanas capitulo capitulos tema temas unidad unidades sesion
sesiones leccion lecciones material_de_clase materiales recursos adjuntos lecturas cuestionario cuestionarios
aula aulas aula_teorica aulas_teoricas aula_pratica aulas_praticas pratica praticas apontamento apontamentos
meus_apontamentos anotacao anotacoes exercicio exercicios solucao solucoes resolucao resolucoes tarefa
tarefas trabalho_de_casa prova provas exame exames teste testes resumo resumos apresentacao apresentacoes
unidade licao licoes materiais anexo anexos lista_de_exercicios listas_de_exercicios
lezione lezioni appunti i_miei_appunti esercizio esercizi esercitazione esercitazioni soluzione soluzioni
compito compiti esame esami prova_scritta riassunto riassunti dispensa dispense presentazione presentazioni
diapositiva settimana settimane capitolo capitoli unita argomento argomenti lucidi materiale materiali allegati
hoorcollege hoorcolleges werkcollege werkcolleges aantekening aantekeningen opdracht
opdrachten oefening oefeningen oefententamen oefententamens oplossing oplossingen uitwerking uitwerkingen
huiswerk tentamen tentamens samenvatting samenvattingen dia dias hoofdstuk hoofdstukken weken bijlage
bijlagen oude_tentamens
";
/// These too, but the course often stands behind them: "Semestre 1 - Biologie".
const TIMES: &str = "
sommersemester wintersemester sose wise ws ss halbjahr trimestre trimestres semestre semestres
cuatrimestre cuatrimestres bimestre bimestres quadrimestre quadrimestri semestri otono primavera verano invierno
automne printemps hiver outono inverno autunno estate herbst fruhling fruhjahr herfst voorjaar periode periodes blok blokken
klasse klassenstufe jahrgang jahrgangsstufe schuljahr studienjahr lehrjahr annee annees annee_scolaire
ano anos ano_letivo ano_escolar curso_academico anno anni anno_accademico anno_scolastico jaar leerjaar schooljaar studiejaar klas
";

fn is_in(list: &str, name: &str) -> bool {
    let is_name = |word: &str| word.split('_').eq(name.split(' '));
    !name.is_empty() && list.split_whitespace().any(is_name)
}

pub fn is_part(name: &str) -> bool {
    is_in(PARTS, name) || is_time(name)
}

pub fn is_time(name: &str) -> bool {
    is_in(TIMES, name)
}
