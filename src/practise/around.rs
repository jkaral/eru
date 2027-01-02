//! Slides around what a lecture teaches: its title, what comes today, what is due, and "Any
//! questions?". Nobody has to know those by heart.

use super::letters;

/// Longer slides say more than their title does.
const LONGEST: usize = 600;
/// Titles of slides that name what others explain, in small letters.
const PLANS: [&str; 76] = [
    "agenda",
    "outline",
    "lecture outline",
    "today",
    "today's agenda",
    "today's plan",
    "today's topics",
    "plan for today",
    "topics for today",
    "lecture overview",
    "roadmap",
    "objectives",
    "learning objectives",
    "learning goals",
    "learning outcomes",
    "lecture objectives",
    "you should be able to",
    "you will be able to",
    "students will be able to",
    "success criteria",
    "gliederung",
    "lernziele",
    "plan du cours",
    "plan de la séance",
    "objectifs",
    "orden del día",
    "objetivos",
    "objetivos de aprendizaje",
    "lernziel",
    "themen heute",
    "themen der vorlesung",
    "ablauf",
    "inhalt der vorlesung",
    "heute",
    "objectifs du cours",
    "objectifs de la séance",
    "objectifs d'apprentissage",
    "au programme",
    "plan de la clase",
    "objetivos de la clase",
    "contenidos de la clase",
    "ordre du jour",
    "leerdoelen",
    "leerdoel",
    "lesdoelen",
    "doelen van de les",
    "inhoud van de les",
    "programma van vandaag",
    "vandaag",
    "obiettivi",
    "obiettivi della lezione",
    "obiettivi di apprendimento",
    "scaletta",
    "scaletta della lezione",
    "programma di oggi",
    "indice della lezione",
    "oggi",
    "objetivos da aula",
    "objetivos de aprendizagem",
    "plano da aula",
    "sumário",
    "hoje",
    "المحتويات",
    "محتويات المحاضرة",
    "محاور المحاضرة",
    "أهداف المحاضرة",
    "الأهداف التعليمية",
    "أهداف التعلم",
    "أهداف الدرس",
    "جدول الأعمال",
    "فهرست مطالب",
    "اهداف یادگیری",
    "תוכן עניינים",
    "נושאי השיעור",
    "מטרות השיעור",
    "סדר יום",
];
/// Titles of the others.
const OTHERS: [&str; 110] = [
    "at a glance",
    "at-a-glance",
    "key dates",
    "important dates",
    "course outline",
    "course overview",
    "course objectives",
    "course goals",
    "course info",
    "course information",
    "course policies",
    "course policy",
    "course logistics",
    "course requirements",
    "course materials",
    "course grading",
    "class policies",
    "class logistics",
    "grading policy",
    "late policy",
    "recitations",
    "office hours",
    "quote of the day",
    "quotes of the day",
    "quote for today",
    "quotes for today",
    "kursinformationen",
    "class website",
    "course website",
    "collaboration policy",
    "grading",
    "administrivia",
    "announcements",
    "reminders",
    "admin",
    "logistics",
    "reading",
    "readings",
    "required reading",
    "further reading",
    "reading assignment",
    "homework for next week",
    "next time",
    "next lecture",
    "next class",
    "contact",
    "contact information",
    "acknowledgements",
    "acknowledgments",
    "image credits",
    "think, pair, share",
    "think pair share",
    "think-pair-share",
    "housekeeping",
    "attendance",
    "due dates",
    "upcoming deadlines",
    "ankündigungen",
    "nächste woche",
    "organisatorisches",
    "organisation der vorlesung",
    "hausaufgaben",
    "termine",
    "sprechstunde",
    "nächstes mal",
    "nächste vorlesung",
    "nächste sitzung",
    "annonces",
    "informations pratiques",
    "prochaine séance",
    "prochain cours",
    "pour la prochaine fois",
    "avisos",
    "anuncios",
    "próxima clase",
    "poll everywhere",
    "exit ticket",
    "exit tickets",
    "warm up",
    "warm-up",
    "bell ringer",
    "bellringer",
    "do now",
    "think pair share",
    "think-pair-share",
    "icebreaker",
    "disclosures",
    "conflicts of interest",
    "turn and talk",
    "mededelingen",
    "huiswerk",
    "huiswerk voor volgende week",
    "volgende les",
    "volgende week",
    "volgende keer",
    "spreekuur",
    "avvisi",
    "comunicazioni",
    "compiti",
    "compiti per casa",
    "prossima lezione",
    "orario di ricevimento",
    "trabalho de casa",
    "próxima aula",
    "المحاضرة القادمة",
    "الدرس القادم",
    "المراجع",
    "שיעורי בית",
    "השיעור הבא",
    "جلسه بعد",
];
/// The last slide. A slide with more on it can have questions to answer.
const ENDS: [&str; 67] = [
    "questions",
    "any questions",
    "questions and answers",
    "q&a",
    "thank you",
    "thanks",
    "the end",
    "fragen",
    "vielen dank",
    "danke",
    "merci",
    "gracias",
    "preguntas",
    "vielen dank für ihre aufmerksamkeit",
    "vielen dank für eure aufmerksamkeit",
    "danke für ihre aufmerksamkeit",
    "danke für die aufmerksamkeit",
    "noch fragen",
    "gibt es fragen",
    "merci de votre attention",
    "merci pour votre attention",
    "des questions",
    "avez-vous des questions",
    "muchas gracias",
    "gracias por su atención",
    "gracias por vuestra atención",
    "alguna pregunta",
    "bedankt",
    "bedankt voor jullie aandacht",
    "bedankt voor uw aandacht",
    "dank voor jullie aandacht",
    "dank je wel",
    "dank jullie wel",
    "vragen",
    "zijn er vragen",
    "nog vragen",
    "grazie",
    "grazie per l'attenzione",
    "grazie per la vostra attenzione",
    "domande",
    "ci sono domande",
    "obrigado",
    "obrigada",
    "obrigado pela atenção",
    "obrigada pela atenção",
    "obrigado pela vossa atenção",
    "perguntas",
    "dúvidas",
    "أسئلة",
    "الأسئلة",
    "هل من أسئلة",
    "هل لديكم أسئلة",
    "شكرا",
    "شكراً",
    "شكرا لكم",
    "شكراً لكم",
    "شكرا لحسن استماعكم",
    "شكراً لحسن استماعكم",
    "سوال",
    "پرسش و پاسخ",
    "متشکرم",
    "با تشکر",
    "שאלות",
    "יש שאלות",
    "תודה",
    "תודה רבה",
    "תודה על ההקשבה",
];
const LONGEST_END: usize = 60;
/// What is due. Long ones have answers in them.
const HOMEWORK: [&str; 24] = [
    "written assignments",
    "preparation for next class",
    "prepare for next class",
    "for next class",
    "for next week",
    "for next time",
    "homework assignment",
    "homework",
    "hw",
    "assignment",
    "assignments",
    "to read",
    "before next class",
    "hausaufgaben",
    "devoirs",
    "deberes",
    "tarea",
    "compiti",
    "huiswerk",
    "الواجب",
    "الواجب المنزلي",
    "واجب منزلي",
    "שיעורי בית",
    "تکلیف",
];
const LONGEST_HOMEWORK: usize = 150;
/// What stands with a title: "Learning objectives (cont.)", "Reading for next week".
const BEHIND: [&str; 8] = [
    "more",
    "for",
    "cont",
    "continued",
    "today",
    "this",
    "next",
    "very",
];
/// Who teaches it, where and when.
const COURSE: [&str; 42] = [
    "prof",
    "professor",
    "dr",
    "instructor",
    "instructors",
    "lecturer",
    "lecturers",
    "institute",
    "university",
    "college",
    "department",
    "faculty",
    "semester",
    "fall",
    "spring",
    "winter",
    "summer",
    "universität",
    "université",
    "universidad",
    "wise",
    "universiteit",
    "hogeschool",
    "docent",
    "università",
    "docente",
    "universidade",
    "جامعة",
    "الجامعة",
    "كلية",
    "قسم",
    "د",
    "دكتور",
    "الدكتور",
    "الأستاذ",
    "دانشگاه",
    "استاد",
    "دکتر",
    "אוניברסיטת",
    "אוניברסיטה",
    "פרופ",
    "מרצה",
];

/// Words for how a course is run, each in the ways it is written.
const RUNS: [&[&str]; 18] = [
    &["homework", "homeworks", "hw"],
    &["problem set", "problem sets", "pset", "psets"],
    &["grading", "graded", "grade", "grades"],
    &["syllabus"],
    &["office hours"],
    &["ta", "tas"],
    &["recitation", "recitations"],
    &["midterm", "midterms", "mid term"],
    &["exam", "exams", "final", "finals"],
    &["quiz", "quizzes"],
    &["deadline", "deadlines"],
    &["collaboration", "collaborate", "collaborators"],
    &[
        "website", "webpage", "web page", "piazza", "canvas", "moodle",
    ],
    &["textbook", "textbooks"],
    &["assignment", "assignments"],
    &["attendance", "class participation"],
    &["late days", "extensions", "late work", "late assignment"],
    &["makeup", "make up exam", "closed book", "open book"],
];
/// The same, but what a lecture explains can have these in it as well.
const RUNS_TOO: [&[&str]; 4] = [
    &["course"],
    &["class", "classes"],
    &["due"],
    &["lecture", "lectures"],
];

/// "Grading: 20% quizzes, 40% final, 30% problem sets": how a course is run. Nobody is asked that in
/// an exam.
fn is_running(text: &str, long: usize) -> bool {
    // A program can have a class "Course" with an assignment and a grade.
    if long > LONGEST || text.contains('=') {
        return false;
    }
    let small = text.to_lowercase();
    let words = small.split(|c: char| !c.is_alphabetic());
    let words: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
    let words = format!(" {} ", words.join(" "));
    let said = |names: &[&[&str]]| {
        let is_said = |ways: &&&[&str]| ways.iter().any(|w| words.contains(&format!(" {w} ")));
        names.iter().filter(is_said).count()
    };
    let most = said(&RUNS);
    let is_called = is_titled(text, &HOMEWORK) || is_titled(text, &OTHERS);
    most >= 3 && most + said(&RUNS_TOO) + usize::from(is_called) >= 4
}

/// Does it only name what other slides explain?
pub fn is_plan(text: &str) -> bool {
    is_titled(text, &PLANS) && letters(text, char::is_alphanumeric) <= LONGEST
}

/// The same for a part of a typed note: what a lecture is going to teach, homework, what comes next
/// time. An outline can be the student's own work, and homework that is long has answers in it.
pub fn is_beside(name: &str, text: &str) -> bool {
    let long = letters(text, char::is_alphanumeric);
    let is_own = is_titled(name, &["outline", "gliederung"]);
    long <= LONGEST && !is_own && (is_titled(name, &PLANS) || is_titled(name, &OTHERS))
        || is_homework(name, text, long)
}

fn is_homework(name: &str, text: &str, long: usize) -> bool {
    long <= LONGEST_HOMEWORK && !text.contains('=') && is_titled(name, &HOMEWORK)
}

/// The same for one of several slides on a page of a PDF.
pub fn is_slide_beside(name: &str, text: &str, is_first: bool) -> bool {
    let long = letters(text, char::is_alphanumeric);
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    is_beside(name, text)
        || long <= LONGEST_END && is_titled(name, &ENDS)
        || is_staff(text, long)
        || is_running(&format!("{name}\n{text}"), long)
        || is_drawing(&format!("{name}\n{text}"))
        || is_first && is_title(lines, long)
}

/// "Discussion", and below it only questions for the class. Nothing on the slide answers them.
fn is_talk(text: &str) -> bool {
    const TALKS: [&str; 7] = [
        "discussion",
        "discuss",
        "class discussion",
        "group discussion",
        "discussion question",
        "discussion questions",
        "let's discuss",
    ];
    let (title, below) = text.trim().split_once('\n').unwrap_or_default();
    let title = title.trim_start_matches('#').trim().replace('’', "'");
    let title = title.trim_end_matches([':', '!']).to_lowercase();
    TALKS.contains(&title.as_str()) && super::general::is_only_questions(below)
}

/// Who teaches the course, as on the first page of a handout.
fn is_staff(text: &str, long: usize) -> bool {
    let mut lines = text.lines().map(str::to_lowercase);
    let names = [
        "instructor:",
        "instructors:",
        "lecturer:",
        "lecturers:",
        "dozent:",
    ];
    long <= 200 && lines.any(|l| names.iter().any(|n| l.trim_start().starts_with(n)))
}

const LONGEST_GONE: usize = 120;

/// "Image removed due to copyright restrictions."
fn is_removed(text: &str) -> bool {
    let small = text.to_lowercase();
    ["removed due to copyright", "removed for copyright"]
        .iter()
        .any(|w| small.contains(w))
}

/// The last page of an open course: who may use it, and how to cite it.
fn is_licence(text: &str, long: usize) -> bool {
    let small = text.to_lowercase();
    let words = [
        "for information about citing these materials",
        "licensed under a creative commons",
        "under a creative commons attribution",
    ];
    long <= LONGEST && words.iter().any(|w| small.contains(w))
        || long <= LONGEST_GONE && is_removed(text)
}

/// A slide whose picture is gone, with only the book it was in: "Smith, Ann. The Cell. Boston: Hill
/// Press, 2004. ISBN: 0123456789."
fn is_reference(text: &str) -> bool {
    let mut words = text.split_whitespace();
    let is_first = |w: &str| w.ends_with(',') && w.starts_with(char::is_uppercase);
    let small = text.to_lowercase();
    let is_year = |w: &str| {
        w.len() == 4 && (w.starts_with("19") || w.starts_with("20")) && w.parse::<u32>().is_ok()
    };
    words.next().is_some_and(is_first)
        && words
            .next()
            .is_some_and(|w| w.starts_with(char::is_uppercase))
        && text.split(|c: char| !c.is_alphanumeric()).any(is_year)
        && ["isbn", "et al", " press", " ed.", " no. ", "journal"]
            .iter()
            .any(|w| small.contains(w))
        && text.split("\n\n").filter(|p| !p.trim().is_empty()).count() == 1
}

/// The letters of a drawing of molecules. Without its lines, nobody knows what "CH2OH / H / OH / O" is.
fn is_drawing(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let drawn = lines
        .iter()
        .filter(|l| l.split_whitespace().all(is_group))
        .count();
    drawn >= 4 && drawn * 5 >= lines.len() * 3
}

/// "CH2OH", "NH3", "O", and "(CH)2": a few atoms and how many of them.
fn is_group(word: &str) -> bool {
    const ATOMS: [&str; 14] = [
        "Cl", "Br", "Na", "Mg", "Ca", "H", "C", "N", "O", "P", "S", "F", "I", "R",
    ];
    let mut rest = word;
    let mut atoms = 0;
    while let Some(first) = rest.chars().next() {
        if let Some(behind) = ATOMS.iter().find_map(|a| rest.strip_prefix(a)) {
            atoms += 1;
            rest = behind;
        } else if first.is_ascii_digit() || "()[]_^+-−–".contains(first) {
            rest = &rest[first.len_utf8()..];
        } else {
            return false;
        }
    }
    atoms > 0 || word.chars().all(|c| !c.is_alphanumeric())
}

/// "Any questions?" and "Thank you".
pub fn is_end(title: &str) -> bool {
    is_titled(title, &ENDS)
}

/// How a line begins that says who made a picture.
const GIVES: [&str; 14] = [
    "courtesy of",
    "image courtesy",
    "images courtesy",
    "photo courtesy",
    "photograph courtesy",
    "figure courtesy",
    "image by",
    "images by",
    "figure by",
    "photograph by",
    "reproduced with permission",
    "reproduced (or adapted) with permission",
    "reprinted with permission",
    "adapted with permission",
];
/// What a line has in it that says who may use one.
const ALLOWS: [&str; 11] = [
    "on wikimedia commons",
    "used with permission",
    "is excluded from our creative",
    "commons license. for more information",
    "image is in the public domain",
    "image is in public domain",
    "image is public domain",
    "images are in the public domain",
    "images are public domain",
    "photograph in the public domain",
    "image in the public domain",
];

/// A slide without the lines that say where its pictures come from: "© 2020 Pearson Education, Inc.",
/// "Source: https://…". A source without an address can be what the slide is about.
pub fn without_sources(slide: &str) -> String {
    const LONGEST: usize = 200;
    const NAMES: [&str; 14] = [
        "source",
        "sources",
        "image source",
        "image",
        "image credit",
        "image from",
        "picture",
        "photo",
        "photo credit",
        "photo by",
        "figure from",
        "adapted from",
        "quelle",
        "fuente",
    ];
    let is_address = |word: &str| {
        let word = word.trim_start_matches(['(', '<', '[']);
        word.starts_with("http") && word.contains("://") || word.starts_with("www.")
    };
    let is_source = |line: &str| {
        let line = line.trim_start_matches(|c: char| " •-*".contains(c)).trim();
        let small = line.to_lowercase();
        let owns = |sign: &str| {
            let year = small.strip_prefix(sign).map(str::trim_start);
            year.is_some_and(|y| y.starts_with("19") || y.starts_with("20"))
        };
        let is_named = NAMES.iter().any(|name| {
            let after = small.strip_prefix(name);
            after.is_some_and(|a| a.starts_with([':', ' ']))
        });
        let mut words = line.split_whitespace();
        line.chars().count() <= LONGEST
            && (GIVES.iter().any(|g| small.starts_with(g))
                || ALLOWS.iter().any(|a| small.contains(a))
                || line.starts_with('©')
                || owns("copyright")
                || owns("(c)")
                || is_named && words.clone().any(is_address)
                || small.starts_with("and http")
                || words.next().is_some_and(is_address) && words.next().is_none())
    };
    // Alone on a slide it says why there is nothing else.
    let is_long = letters(slide, char::is_alphanumeric) > LONGEST_GONE;
    let is_gone = |line: &str| is_long && line.len() <= LONGEST_GONE && is_removed(line);
    let lines: Vec<&str> = slide.split_inclusive('\n').collect();
    // "This image is" above "public domain", and "Image removed due to" above "copyright restrictions".
    let in_two = |at: usize| {
        let (one, next) = (lines[at].trim(), lines.get(at + 1).map_or("", |l| l.trim()));
        let small = format!("{one} {next}").to_lowercase();
        let is_begun = small.starts_with("image") || small.starts_with("this image");
        let is_it = is_gone(&small) || ALLOWS.iter().any(|a| small.ends_with(a));
        is_begun && !next.is_empty() && small.len() <= LONGEST_GONE && is_it
    };
    let mut kept = String::new();
    let mut at = 0;
    while at < lines.len() {
        if is_source(lines[at]) || is_gone(lines[at]) {
            at += 1;
        } else if in_two(at) {
            at += 2;
        } else {
            kept += lines[at];
            at += 1;
        }
    }
    kept
}

/// Is this one of them?
pub fn is_around(text: &str, is_first: bool) -> bool {
    let long = letters(text, char::is_alphanumeric);
    let is_end = || long <= LONGEST_END && is_titled(text, &ENDS);
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    is_plan(text)
        || long <= LONGEST && is_titled(text, &OTHERS)
        || is_homework(text, text, long)
        || is_talk(text)
        || is_end()
        || is_licence(text, long)
        || long <= LONGEST && is_reference(text)
        || is_running(text, long)
        || is_drawing(text)
        || is_first && (is_title(lines.clone().skip(1), long) || is_opening(lines, long))
}

/// The first slide, when it begins with the course and not with its title: "9.85 Cognition", and below
/// it "Word learning". Or when what comes today is on it too.
fn is_opening<'a>(lines: impl Iterator<Item = &'a str> + Clone, long: usize) -> bool {
    let mut others = lines.clone().filter(|l| l.parse::<u32>().is_err());
    let Some(course) = others.next().filter(|l| begins_with_course(l)) else {
        return false;
    };
    let has_plan = || others.clone().take(4).any(|l| is_titled(l, &PLANS));
    let is_list = |l: &str| l.starts_with(['•', '-', '|']);
    let is_short = long <= 200 && others.clone().count() <= 8;
    // "February 12, 2013" and "Views of linear programs" below it.
    let is_dated = is_lecture(course) && others.clone().count() == 1;
    let is_name = |l: &str| !is_list(l) && (is_dated || !says_something(l));
    long <= LONGEST && has_plan()
        || is_short && !says_something(course) && others.clone().all(is_name)
}

/// A page without the lines above its title that name the course, the school, the teacher and the day.
pub fn below_course(page: &str) -> &str {
    let mut rest = page;
    loop {
        let (line, below) = rest.split_once('\n').unwrap_or((rest, ""));
        let next = below.lines().map(str::trim).find(|l| !l.is_empty());
        let is_part = || is_part_of_school(line) && next.is_some_and(names_course);
        let goes = line.trim().is_empty() || names_course(line.trim()) || is_part();
        if below.is_empty() || !goes {
            return rest;
        }
        rest = below;
    }
}

/// "HST.151", and "BIO 151" in front of a colon.
fn is_code(word: &str) -> bool {
    let (name, number) = word.split_once(['.', ' ', '-']).unwrap_or_default();
    (2..=5).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_uppercase())
        && number.len() == 3
        && number.bytes().all(|b| b.is_ascii_digit())
}

/// "Hill School of Health" above a course. "Division of labour" can be a title too.
pub fn is_part_of_school(line: &str) -> bool {
    let small = line.to_lowercase();
    let mut words = small.split(|c: char| !c.is_alphanumeric());
    line.split_whitespace().count() <= 10
        && words.any(|w| ["division", "department", "school", "faculty", "college"].contains(&w))
}

/// "10.37 Reaction Engineering, Spring 2007", "Massachusetts Institute of Technology", "Fall 2017",
/// "Prof. Ann Lee".
pub fn names_course(line: &str) -> bool {
    const SEASONS: [&str; 6] = ["fall", "spring", "summer", "winter", "wise", "sose"];
    let small = line.to_lowercase();
    let words: Vec<&str> = small
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let is_year = |w: &str| w.len() == 4 && (w.starts_with("19") || w.starts_with("20"));
    let has_semester = words
        .windows(2)
        .any(|two| SEASONS.contains(&two[0]) && is_year(two[1]));
    // The day can stand behind it: "Massachusetts Institute of Technology 2013 February 5".
    let is_school = ["institute of technology", "university"]
        .iter()
        .filter_map(|s| small.rfind(s).map(|at| &small[at + s.len()..]))
        .any(|day| super::only_words_of(day, &[super::LABELS]));
    let teachers = ["prof", "professor"];
    let is_teacher = teachers.contains(words.first().unwrap_or(&""));
    // "8.04: Quantum Mechanics, Professor Allan Adams"
    let has_teacher = words.iter().any(|w| teachers.contains(w));
    words.len() <= 12
        && (has_semester && (words.len() == 2 || begins_with_course(line))
            || has_teacher && begins_with_course(line)
            || is_school && words.len() <= 8
            || is_teacher && words.len() <= 6)
        || small.starts_with("instructor:")
        || small.starts_with("instructors:")
        || line.split_once(':').is_some_and(|(code, _)| is_code(code))
}

/// "9.85 Cognition", "24.900", "BIO 110: Cells" and "CHEM101".
fn begins_with_course(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let (Some(one), two) = (words.next(), words.next().unwrap_or("")) else {
        return false;
    };
    let is_name = |w: &str| (2..=5).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_uppercase());
    let is_number = |w: &str| {
        let w = w.trim_end_matches([':', ',', '.']);
        let w = w
            .strip_suffix(|c: char| c.is_ascii_uppercase())
            .unwrap_or(w);
        (3..=4).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_digit())
    };
    let digits = one.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
    is_course_number(one)
        || is_school_number(one)
        || is_name(one) && is_number(two)
        || is_name(&one[..digits]) && is_number(&one[digits..])
}

fn is_titled(text: &str, names: &[&str]) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(title) = lines.next() else {
        return false;
    };
    let title = title
        .trim_start_matches(['#', ' ', '¡', '¿'])
        .replace('’', "'");
    let title = title.to_lowercase();
    // "6.003: Homework"
    let of_course = title.split_once(' ');
    let of_course = of_course.filter(|(number, _)| is_course_number(number));
    let title = of_course.map_or(title.as_str(), |(_, title)| title.trim_start());
    // "Agenda / Ordre du jour" is one title in two languages.
    let (title, other) = title.split_once(['/', '|']).unwrap_or((title, ""));
    let other = other.trim();
    is_one_of(title, names) && (other.is_empty() || !other.contains(char::is_numeric))
}

fn is_one_of(title: &str, names: &[&str]) -> bool {
    names.iter().any(|name| {
        let after = title.strip_prefix(name);
        let after = after.filter(|a| !a.starts_with(char::is_alphanumeric));
        // "Next time: Language"
        if name.starts_with("next ") && after.is_some_and(|a| a.starts_with(':')) {
            return true;
        }
        after.is_some_and(|after| {
            let mut words = after.split(|c: char| !c.is_alphabetic());
            let next = words.find(|w| !w.is_empty());
            next.is_none_or(|word| BEHIND.contains(&word))
        })
    })
}

/// The first slide, with nothing below its title but the course, the teacher and the date.
fn is_title<'a>(lines: impl Iterator<Item = &'a str>, long: usize) -> bool {
    let below: Vec<&str> = lines.filter(|l| l.parse::<u32>().is_err()).collect();
    let is_list = below.iter().any(|l| l.starts_with(['•', '-', '|']));
    let names_course = below.iter().any(|line| {
        let line = line.to_lowercase();
        let mut words = line.split(|c: char| !c.is_alphanumeric());
        line.contains('@') || words.any(|w| COURSE.contains(&w))
    });
    let is_short = || (1..=6).contains(&below.len()) && long <= 200;
    !is_list
        && (names_course && is_short()
            || below.len() <= if names_course { 12 } else { 8 }
                && long <= 200
                && !below.iter().any(|l| says_something(l))
                && below.iter().any(|l| names_course || is_lecture(l)))
}

fn is_class(word: &str) -> bool {
    let word = word.to_lowercase();
    ["lecture", "lec", "class", "vorlesung"].contains(&word.as_str())
}

/// "6.003: Signals and Systems", "Class 9" and "15.053/8 February 5, 2013".
fn is_lecture(line: &str) -> bool {
    let (number, rest) = line.split_once(' ').unwrap_or((line, ""));
    let has_class = rest.split_whitespace().next().is_some_and(is_class);
    let is_course = is_course_number(number) || has_class && is_school_number(number);
    let day = if is_course { rest } else { line };
    let mut words = rest.split_whitespace();
    super::is_print_date(day)
        || (is_course && words.clone().next().is_some_and(is_class)
            || is_class(number) && words.clone().count() == 1)
            && words.any(|w| w.trim_start_matches('#').parse::<u32>().is_ok())
}

/// "14.73" and "9.85", where nothing else can be meant.
fn is_school_number(word: &str) -> bool {
    let (school, number) = word
        .trim_end_matches(':')
        .split_once('.')
        .unwrap_or_default();
    let is_number = |w: &str| w.bytes().all(|b| b.is_ascii_digit());
    (1..=2).contains(&school.len()) && number.len() == 2 && is_number(school) && is_number(number)
}

/// "6.003", "6.0001:" and "15.501/516".
fn is_course_number(word: &str) -> bool {
    let (school, number) = word.split_once('.').unwrap_or_default();
    (1..=2).contains(&school.len())
        && school.bytes().all(|b| b.is_ascii_digit())
        && number.len() >= 3
        && number.as_bytes()[..3].iter().all(u8::is_ascii_digit)
}

/// "Water moves to the salt" says something, "Conservation of Energy" is a name.
fn says_something(line: &str) -> bool {
    let words = || line.split_whitespace().filter(|w| w.len() > 1);
    let small = words()
        .filter(|w| w.starts_with(char::is_lowercase))
        .count();
    !line.starts_with('(')
        && (line.contains('=') || words().count() >= 4 && small * 2 > words().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_licence_and_a_drawing_are_nothing_to_learn() {
        let licence = "MIT OpenCourseWare\n5.111 Principles of Chemical Science\nFor information about citing these materials or our Terms of Use, visit: https://ocw.mit.edu/terms.";
        assert!(is_around(licence, false));
        assert!(is_around("CH2OH\nO\nH OH\nOH\nH\nGlucose", false));
        let reactions = "Na + Cl2 → NaCl\nH2 + O2 → H2O\nCO2\nC + O2 → CO2\nH2O";
        assert!(!is_around(reactions, false));
        assert!(!is_around("CO2\nIt is in the air\nPlants need it", false));
        let staff = "Instructors: Ann Smith and Bo Jones\nLecture 1: Introduction";
        assert!(is_slide_beside("The Institute", staff, false));
        assert!(!is_slide_beside(
            "Instructors",
            "They wrote the first books",
            false
        ));
    }

    #[test]
    fn the_title_stands_below_the_course() {
        let page = "Hill Institute of Technology\n\n5.61 Cells, Fall 2017\nProfessor Ann B. Lee\n\nLecture 2: Walls\nFall 2017 was warm";
        assert_eq!(below_course(page), "Lecture 2: Walls\nFall 2017 was warm");
        let page = "Hill Division of Health Sciences\nHST.151: Cells\nInstructor: Dr. Ann Lee\nWalls\nThey are hard";
        assert_eq!(below_course(page), "Walls\nThey are hard");
        let page = "Division of labour\nSmith saw it in a factory";
        assert_eq!(below_course(page), page);
        let page = "9.85: The Cell  Professor Ann Lee  \nHill Institute of Technology  2026 March 5\n\nLecture 3\n\nWalls\nThey are hard";
        assert_eq!(below_course(page), "Lecture 3\n\nWalls\nThey are hard");
        for page in [
            "The fall of Rome\nIt fell",
            "Spring 1848 in Europe\nIt began",
            "Fall 2017",
            "University\nof life and more than that",
        ] {
            assert!(below_course(page).len() + 11 >= page.len(), "{page}");
        }
    }

    #[test]
    fn how_a_course_is_run_is_nothing_to_learn() {
        for slide in [
            "5\nCourse Grading\nWritten Problem Sets 10%\nClass participation 10\nMidterm 1 20\nFinal 40",
            "Assessment\nThis course has a lot of writing. Grades are based on\nDaily reading quizzes (15%)\nRecitation (20%)",
            "6.003: Homework\nWeekly assignments, due on Wednesday\nHelp: office hours",
            "Mid-term Examination #1\nWednesday, 7:30pm\nNo recitations on the day of the exam.\nHomework 4 will not be graded.\nClosed book",
            "Homework for Fri 23\n• Study: 14.1, 14.2\n• Read: 14.4",
            "Preparation for Next Class\n• Talk to your grandparents about their work",
            "Class website + more\nLog on soon\nNo laptops in class",
            "RECITATIONS\nnot mandatory\ntwo flavors",
            "Quotes of the day\n\"One finds limits by pushing them.\"",
            "6.003 At-A-Glance\nSep 6\nRegistration Day",
        ] {
            assert!(is_around(slide, false), "{slide}");
        }
        for slide in [
            "Testing effect\nStudents who take quizzes remember more of their textbook than those who read it again before the exam",
            "class Student(Course):\n  grade = 5\n  homework = []\n  exams = []\n  quiz = None\n  final = 3",
            "Assignment\nx = 5 gives x a value",
            "Quotes in a novel\nWho speaks?",
            "Recitation of poems\nHomer's were sung",
            "Deadlines and planning fallacy\nPeople think their work takes less time than it does",
        ] {
            assert!(!is_around(slide, false), "{slide}");
        }
    }

    #[test]
    fn the_first_slide_names_the_course() {
        for slide in [
            "Inventories\n15.501/516 Accounting\nSpring 2004\nProfessor S. Lee\nSloan School of Management\nMassachusetts Institute of Technology\nFeb 25 / Mar 1, 2004",
            "6.003: Signals and Systems\nCT Feedback and Control\nOctober 25, 2011\n1",
            "18.440: Lecture 13\nPoisson processes\nAnn Lee\nMIT\n18.440 Lecture 13",
            "How do cells decide?\n14.73 lecture 13\nAnn Lee and Bo Smith\n1",
            "15.053/8    March 5, 2013\n\nGame Theory 2\n\n1",
            "15.053/8    March 5, 2013\nviews of many linear programs",
            "9.85 Cognition in Infancy and Early\nChildhood\nWord learning\n1",
            "24.900\nIntroduction to Linguistics\n1",
            "BIO 110: Cells\nWalls and Pores",
            "9.13 The Human Brain\nProf: Ann Lee\nOutline for Today\nI. A Story\nwhat the course says about it, in one story",
            "WELCOME!\n(download slides and .py files and follow along!)\n6.0001 LECTURE 1",
            "1\n15.053/8 April 4, 2013\nCutting planes:\nBetter bounds\nIP formulations",
        ] {
            assert!(is_around(slide, true), "{slide}");
            assert!(!is_around(slide, false), "{slide}");
        }
        for slide in [
            "Osmosis\nOctober 25, 2026\nWater moves to the salt",
            "Energy\nLecture 5\nE = mc^2",
            "The French Revolution\nJuly 14, 1789\nThe Bastille",
            "9.81 m/s is how fast\neverything falls to the ground each second",
            "BIO 110: Cells\nWater moves to the salt in them",
            "Circles\n3.142 is pi\nClass of curves",
        ] {
            assert!(!is_around(slide, true), "{slide}");
        }
        let slide = format!(
            "{}\nImages removed due to copyright restrictions.\nend",
            "Cells ".repeat(30)
        );
        assert!(!without_sources(&slide).contains("copyright"));
        let credits = "How to stop Malaria?\n91% in Africa\nImage courtesy of the CDC.\nImage by A. Lee on Wikimedia Commons.\nCourtesy of Hill Press. Used with permission.\nCommons license. For more information, see http://example.com.";
        assert_eq!(
            without_sources(credits),
            "How to stop Malaria?\n91% in Africa\n"
        );
        let book =
            "Smith, Ann, and B. Lee. The Cell.\nBoston: Hill Company, 1998. ISBN: 0123456789.";
        assert!(is_around(book, false));
        assert!(!is_around(
            "Paris, France. In 1998 the journal was sold\n\nIt moved",
            false
        ));
        assert!(is_around(
            "Phonograph\nImage removed due to copyright restrictions.",
            false
        ));
    }

    #[test]
    fn parts_of_a_note_around_the_subject_are_known_by_their_name() {
        for (name, text) in [
            ("Learning objectives", "- Explain containment"),
            ("Next time", "Berlin blockade"),
            ("Homework", "Read chapter 6"),
            ("HW for Monday", "p. 12"),
            ("Homework:", "Problems 3 to 7"),
        ] {
            assert!(is_beside(name, text), "{name}");
        }
        let long = "The area under a curve is a limit of sums. ".repeat(5);
        for (name, text) in [
            ("Homework", "x = 2"),
            ("Homework", long.as_str()),
            ("Outline", "Causes, then effects"),
            ("Homework 3: Integrals", "By parts"),
            ("Objective functions", "Something to minimize"),
            ("", ""),
        ] {
            assert!(!is_beside(name, text), "{name}");
        }
    }

    #[test]
    fn where_a_picture_comes_from_is_nothing_to_know() {
        let slide = "# Chloroplast\n\nMakes sugar\n\n";
        for line in [
            "© 2020 Pearson Education, Inc.",
            "Copyright 2019 by Norton",
            "(c) 2018 McGraw-Hill",
            "Source: https://commons.wikimedia.org/wiki/File:Cell.png",
            "Image from www.cells.org (2021)",
            "https://www.cells.org/a.png",
            "This image is public domain.",
            "These images are public domain",
            "This image is\npublic domain",
        ] {
            assert_eq!(
                without_sources(&format!("{slide}{line}\n")),
                slide,
                "{line}"
            );
        }
        for line in [
            "Source: letter from Bismarck, 1870",
            "Sources of energy: sun and wind",
            "Copyright protects what someone made",
            "Read https://www.cells.org/a.png and write about it",
            "(c) 3 cells",
            "Picture a cell",
            "Images help\nto remember it",
            "Books in the public domain are free",
        ] {
            let slide = format!("{slide}{line}");
            assert_eq!(without_sources(&slide), slide, "{line}");
        }
    }

    #[test]
    fn slides_around_a_lecture_are_known_by_their_title() {
        let talk = "Discussion\nWho won the war?\nWas it ever hot?";
        assert!(is_around(talk, false));
        assert!(!is_around(&format!("{talk}\nNobody won"), false));
        assert!(is_around(
            "Warm Up\nWhat happens to a raisin in water?",
            false
        ));
        assert!(!is_around("Warm air rises\nIt is light", false));
        for text in [
            "# Agenda\n\nRecap\nThe cell cycle",
            "Learning Objectives (cont.)\n\n• Explain mitosis",
            "Today’s plan\n\nMitosis",
            "Outline\n\n• Mitosis",
            "Reading for next week\n\n• Campbell, chapter 13",
            "Announcements:\n\nMidterm on February 12",
            "Thank you for your attention!\n\nAny questions?\nanna@university.edu",
            "Questions?",
            "# Think-Pair-Share\n\nTalk to your neighbour for two minutes",
            "Lernziele\n\nMitose",
            "# المحتويات\n\nالخلية",
            "أسئلة؟\n\nشكرا لكم",
            "תודה רבה\n\nשאלות?",
            "Next time: Language\n\nRead chapter 8",
            "Agenda / Ordre du jour\n\nMembrane",
            "Questions? / Des questions ?",
            "Leerdoelen\n\nJe kunt het membraan beschrijven",
            "Bedankt voor jullie aandacht!\n\nVragen?",
            "Obiettivi\n\nDescrivere la membrana",
            "Grazie per l’attenzione!\n\nDomande?",
            "Obrigado!\n\nPerguntas?",
        ] {
            assert!(is_around(text, false), "{text}");
        }
        for text in [
            "# Organisatorisches\n\nKlausur am 12. Februar",
            "# Vielen Dank für Ihre Aufmerksamkeit!\n\nFragen?",
            "# Merci de votre attention\n\nDes questions ?",
            "# ¡Gracias!\n\n¿Preguntas?",
            "# Objectifs du cours\n\nDécrire la membrane",
        ] {
            assert!(is_around(text, false), "{text}");
        }
        assert!(!is_around(
            "# Termine im Vertrag\n\nFrist und Termin",
            false
        ));
        let first = "Lecture 4: Cell Division\n\nBIO 101\nProf. Anna Smith\nJanuary 5, 2027";
        assert!(is_around(first, true));
        assert!(!is_around(first, false));
        assert!(is_plan("# Agenda\n\nRecap\nThe cell cycle"));
        assert!(!is_plan("Announcements\n\nMidterm on February 12"));
        for text in [
            "",
            "é",
            "Mitosis\n\n• Prophase",
            "Objective functions\n\n• A function to minimize",
            "Today's enzymes\n\n• Amylase",
            "Reading frames\n\n• Three in each strand",
            "Questions\n\n1. What is ATP and where does a cell make it?\n2. Why does the cell need so much of it all the time?",
            "Objectives of monetary policy\n\n• Stable prices",
            "The end of the Cold War\n\n• 1991",
            "End products\n\n• ATP",
            "Lecture 4\n\n• The college of cardinals chooses the pope",
            "Dopamine\n\nIt makes us want things.",
        ] {
            assert!(!is_around(text, true), "{text}");
        }
    }
}
