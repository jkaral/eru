//! Courses and the lessons in them. Areas to study are courses, and AI apps can plan lessons.
//!
//! A course is a folder of notebooks, or a PDF notebook that isn't in a folder. Every notebook is
//! a lesson until the user's AI app splits it up or plans more.

mod abroad;
mod apart;
pub mod names;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Bound;

use anyhow::{Result, bail};
use chrono::{DateTime, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::db::{Db, PageInfo, SavedLesson};
use crate::finding::{has_words, plain};
use crate::practise;
pub use apart::{apart, name_with};

/// How far a lesson can be.
pub const STATUSES: [&str; 3] = ["planned", "learning", "learned"];
/// Pages revised at least this many times count as weak spots.
pub const WEAK_REVISIONS: i64 = 3;
/// Where loose notes that aren't in a folder go.
const LOOSE: &str = "Other notes";

#[derive(Debug, Clone, Serialize)]
pub struct Lesson {
    /// Empty for a notebook the user hasn't touched in the tracker yet.
    pub id: Option<i64>,
    pub course: String,
    pub title: String,
    pub notebook: Option<String>,
    pub first_page: Option<i64>,
    pub last_page: Option<i64>,
    /// "planned", "learning" or "learned".
    pub status: String,
    pub due: Option<String>,
    /// The date passed and it isn't learned yet.
    pub late: bool,
    pub pages: usize,
    /// Pages marked for review or rewritten often.
    pub weak_pages: usize,
    pub last_studied: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct Course {
    pub course: String,
    pub planned: usize,
    pub learning: usize,
    pub learned: usize,
    /// Learned lessons out of all lessons.
    pub percent: usize,
    pub weak_pages: usize,
    pub last_studied: Option<DateTime<Utc>>,
    pub lessons: Vec<Lesson>,
    /// Pages of notebooks that were split into lessons, but not to their end.
    pub in_no_lesson: Vec<Pages>,
}

/// Some pages of a notebook that stand next to each other.
#[derive(Debug, PartialEq, Serialize)]
pub struct Pages {
    pub notebook: String,
    pub first_page: i64,
    pub last_page: i64,
}

/// What to change about a lesson. Anything left out stays as it is.
#[derive(Debug, Default, Clone, Deserialize, rmcp::schemars::JsonSchema)]
pub struct LessonInput {
    /// The course it belongs to. Use the course names from get_lessons where they fit.
    pub course: String,
    /// The lesson's name. Saving the same course and title again updates that lesson.
    pub title: String,
    /// The notebook its notes are in, if there are any.
    #[serde(default)]
    pub notebook: Option<String>,
    /// First page of the lesson in that notebook. Leave out if it is the whole notebook.
    #[serde(default)]
    pub first_page: Option<i64>,
    /// Last page of the lesson in that notebook.
    #[serde(default)]
    pub last_page: Option<i64>,
    /// "planned" (not started), "learning" or "learned".
    #[serde(default)]
    pub status: Option<String>,
    /// The day to learn it by, as YYYY-MM-DD. An empty text removes the date.
    #[serde(default)]
    pub due: Option<String>,
}

/// Folders inside a course, with or without a number: "Week 3", "Lectures", "02 Labs".
const PARTS: [&str; 205] = [
    "",
    "academic year",
    "academic years",
    "answer key",
    "answer keys",
    "answers",
    "assignment",
    "assignments",
    "attachment",
    "attachments",
    "autumn",
    "block",
    "blocks",
    "ch",
    "chapter",
    "chapters",
    "cheat sheet",
    "cheat sheets",
    "cheatsheet",
    "cheatsheets",
    "class",
    "class notes",
    "classes",
    "course material",
    "course materials",
    "course notes",
    "coursework",
    "courseworks",
    "day",
    "days",
    "discussion note",
    "discussion notes",
    "exam",
    "exam paper",
    "exam papers",
    "exam prep",
    "exam preps",
    "exam review",
    "exam reviews",
    "exam revision",
    "exams",
    "exercise",
    "exercise sheet",
    "exercise sheets",
    "exercise solutions",
    "exercises",
    "fall",
    "final",
    "final exam",
    "final exams",
    "finals",
    "flashcards",
    "form",
    "formula sheet",
    "formula sheets",
    "freshman year",
    "grade",
    "grades",
    "handout",
    "handouts",
    "handwritten notes",
    "homework",
    "homework solutions",
    "homeworks",
    "hw",
    "junior year",
    "lab",
    "lab manual",
    "lab note",
    "lab notes",
    "lab report",
    "lab reports",
    "lab work",
    "lab works",
    "labs",
    "lec",
    "lecture",
    "lecture notes",
    "lecture slide",
    "lecture slides",
    "lectures",
    "lesson",
    "lessons",
    "mark scheme",
    "mark schemes",
    "mid term",
    "mid terms",
    "midterm",
    "midterm exam",
    "midterm exams",
    "midterms",
    "mock exam",
    "mock exams",
    "mocks",
    "module",
    "modules",
    "my note",
    "my notes",
    "note",
    "notes",
    "part",
    "past exam",
    "past exam papers",
    "past exams",
    "past paper",
    "past papers",
    "pdf",
    "pdfs",
    "practical",
    "practicals",
    "practice",
    "practice exam",
    "practice exams",
    "practice paper",
    "practice papers",
    "practice problem",
    "practice problems",
    "practice question",
    "practice questions",
    "practice test",
    "practice tests",
    "prelab",
    "prelabs",
    "presentation",
    "presentations",
    "problem",
    "problem set",
    "problem sets",
    "problem sheet",
    "problem sheets",
    "problems",
    "pset",
    "psets",
    "quarter",
    "quarters",
    "question",
    "questions",
    "quiz",
    "quizzes",
    "reading",
    "reading notes",
    "readings",
    "recitation",
    "recitations",
    "resource",
    "resources",
    "review sheet",
    "review sheets",
    "revision",
    "revision notes",
    "school year",
    "school years",
    "section",
    "sections",
    "semester",
    "semesters",
    "seminar",
    "seminars",
    "senior year",
    "session",
    "sessions",
    "slide",
    "slides",
    "solution",
    "solutions",
    "sophomore year",
    "spring",
    "study guide",
    "study guides",
    "study notes",
    "summaries",
    "summary",
    "summer",
    "syllabus",
    "term",
    "terms",
    "test",
    "test paper",
    "test papers",
    "tests",
    "textbook",
    "textbooks",
    "topic",
    "topics",
    "trimester",
    "trimesters",
    "tutorial",
    "tutorial sheet",
    "tutorial sheets",
    "tutorials",
    "typed notes",
    "unit",
    "units",
    "week",
    "weeks",
    "winter",
    "wk",
    "wks",
    "worksheet",
    "worksheets",
    "workshop",
    "workshops",
    "year",
    "year group",
    "years",
];

/// Is this folder only a part of the course it is in?
pub fn is_part(folder: &str) -> bool {
    is_name_of_part(&only_letters(folder)) || has_topic(folder)
}

fn is_name_of_part(name: &str) -> bool {
    PARTS.contains(&name) || abroad::is_part(name)
}

/// "Week 3 - Cells" and "Chapter 2. Enzymes": a part with a number, and what it is about.
fn has_topic(folder: &str) -> bool {
    // Many students have a folder for each of these, with the course behind it.
    const TIMES: [&str; 11] = [
        "autumn", "block", "fall", "form", "grade", "semester", "spring", "summer", "term",
        "winter", "year",
    ];
    let Some(number) = folder.find(|c: char| c.is_ascii_digit()) else {
        return false;
    };
    let (part, rest) = folder.split_at(number);
    let part = only_letters(part);
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    !part.is_empty()
        && is_name_of_part(&part)
        && !(TIMES.contains(&part.as_str()) || abroad::is_time(&part))
        && rest.trim_start().starts_with(['-', '–', '—', ':', '.'])
}

/// The words of a name in small letters, without accents, numbers and signs. "2nd semester" and
/// "2º semestre" have a number too.
pub fn only_letters(name: &str) -> String {
    const BEHIND_A_NUMBER: [&str; 12] = [
        "st", "nd", "rd", "th", "er", "re", "ere", "e", "eme", "o", "a", "de",
    ];
    let name = plain(name);
    let mut words = vec![];
    for word in name.split(|c: char| !c.is_alphanumeric()) {
        let letters = word.trim_start_matches(|c: char| c.is_ascii_digit());
        let is_number = letters.len() < word.len() && BEHIND_A_NUMBER.contains(&letters);
        let parts = letters.split(|c: char| !c.is_alphabetic());
        words.extend(parts.filter(|w| !w.is_empty() && !is_number));
    }
    words.join(" ")
}

/// Notion puts 32 letters and numbers behind the name of every page and folder it exports.
pub fn without_id(name: &str) -> &str {
    match name.rsplit_once(' ') {
        Some((name, id))
            if id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) =>
        {
            name.trim_end()
        }
        _ => name,
    }
}

/// The title of a lesson without that number. When two notebooks have the same name, their
/// lessons are called after the whole path, and then the number tells them apart.
fn title_without_id(title: &str) -> &str {
    if title.contains('/') {
        title
    } else {
        without_id(title)
    }
}

/// Which course a notebook belongs to: the folder it is in, or the one around it if that is only a
/// part of a course.
pub fn course_of(notebook: &str, source_path: &str) -> String {
    let (folders, name) = notebook.rsplit_once('/').unwrap_or(("", notebook));
    let folders = folders.split('/').filter(|f| !f.is_empty());
    let folders: Vec<&str> = folders.map(without_id).collect();
    let course = folders.iter().rfind(|f| !is_part(f)).or(folders.last());
    match course {
        Some(folder) => folder.to_string(),
        None if source_path.to_lowercase().ends_with(".pdf") => without_id(name).to_string(),
        None => LOOSE.to_string(),
    }
}

/// The course a lesson was saved in. An older eru took "Year 12" for a course: such a lesson goes
/// where its notes are now.
fn course_now(saved: &SavedLesson, course_by_notebook: &BTreeMap<&str, String>) -> String {
    // Versions before 0.9 saved them with the number behind the name.
    let course = without_id(&saved.course);
    let notebook = saved.notebook.as_deref().unwrap_or("");
    let is_folder = |folder: &str| same(without_id(folder), course);
    match course_by_notebook.get(notebook) {
        Some(now) if is_part(course) && notebook.split('/').rev().skip(1).any(is_folder) => {
            now.clone()
        }
        _ => course.to_string(),
    }
}

fn short(notebook: &str) -> &str {
    without_id(notebook.rsplit('/').next().unwrap_or(notebook))
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn name_key(course: &str, title: &str) -> (String, String) {
    (course.to_lowercase(), title.to_lowercase())
}

/// Every course with its lessons, most recently studied first.
pub fn courses(db: &Db, today: NaiveDate) -> Result<Vec<Course>> {
    let mut courses = all_courses(db, today)?;
    // A notebook that was a lesson itself before it was split up isn't one more.
    let all = courses.iter().flat_map(|c| &c.lessons);
    let split: HashSet<String> = all
        .filter(|l| is_some_pages(l) && l.pages > 0)
        .filter_map(|l| l.notebook.clone())
        .collect();
    for course in &mut courses {
        course.lessons.retain(|l| {
            let notebook = l.notebook.as_deref().unwrap_or("");
            let is_notebook = same(&l.title, short(notebook)) || same(&l.title, notebook);
            is_some_pages(l) || !is_notebook || !split.contains(notebook)
        });
        course.count();
    }
    courses.retain(|c| !c.lessons.is_empty());
    Ok(courses)
}

fn is_some_pages(lesson: &Lesson) -> bool {
    lesson.first_page.is_some() || lesson.last_page.is_some()
}

impl Course {
    fn count(&mut self) {
        let count = |s: &str| self.lessons.iter().filter(|l| l.status == s).count();
        (self.planned, self.learning) = (count("planned"), count("learning"));
        self.learned = count("learned");
        self.percent = self.learned * 100 / self.lessons.len().max(1);
        self.weak_pages = self.lessons.iter().map(|l| l.weak_pages).sum();
    }
}

/// The pages that none of these lessons in their notebook have.
fn left_over(notebook: &str, pages: &[&PageInfo], lessons: &[&Lesson]) -> Vec<Pages> {
    let mut out: Vec<Pages> = vec![];
    let mut numbers: Vec<i64> = pages.iter().map(|p| p.page).collect();
    numbers.sort_unstable();
    let mut goes_on = false;
    for page in numbers {
        let has = |l: &&Lesson| {
            (l.first_page.unwrap_or(1)..=l.last_page.unwrap_or(i64::MAX)).contains(&page)
        };
        let is_left = !lessons.iter().any(has);
        match out.last_mut() {
            Some(last) if is_left && goes_on => last.last_page = page,
            _ if is_left => out.push(Pages {
                notebook: notebook.to_string(),
                first_page: page,
                last_page: page,
            }),
            _ => {}
        }
        goes_on = is_left;
    }
    out
}

fn all_courses(db: &Db, today: NaiveDate) -> Result<Vec<Course>> {
    let infos = db.page_infos()?;
    let mut notebooks: BTreeMap<&str, Vec<&PageInfo>> = BTreeMap::new();
    for p in &infos {
        notebooks.entry(&p.notebook).or_default().push(p);
    }
    let course_by_notebook: BTreeMap<&str, String> = notebooks
        .iter()
        .map(|(&n, pages)| {
            // A page in Notion that has pages under it is a file next to their folder.
            let first = format!("{n}/");
            let after = (Bound::Excluded(first.as_str()), Bound::Unbounded);
            let below = notebooks.range::<str, _>(after).next();
            let has_folder = below.is_some_and(|(below, _)| below.starts_with(&first));
            let place = if has_folder {
                first + "page"
            } else {
                n.to_string()
            };
            (n, course_of(&place, &pages[0].source_path))
        })
        .collect();

    let mut same_name: HashMap<(String, String), usize> = HashMap::new();
    for (n, c) in &course_by_notebook {
        *same_name.entry(name_key(c, short(n))).or_default() += 1;
    }

    let mut lessons: Vec<Lesson> = vec![];
    let mut covered: HashSet<&str> = HashSet::new();
    for saved in db.saved_lessons()? {
        let mut lesson = Lesson {
            id: Some(saved.id),
            course: course_now(&saved, &course_by_notebook),
            title: title_without_id(&saved.title).to_string(),
            notebook: saved.notebook,
            first_page: saved.first_page,
            last_page: saved.last_page,
            status: saved.status,
            due: saved.due,
            late: false,
            pages: 0,
            weak_pages: 0,
            last_studied: None,
        };
        // Notes for a planned lesson turned up under its name: it has been started.
        if lesson.notebook.is_none()
            && let Some((&n, _)) = course_by_notebook
                .iter()
                .find(|(n, c)| same(short(n), &lesson.title) && same(c, &lesson.course))
        {
            lesson.notebook = Some(n.to_string());
            if lesson.status == "planned" {
                lesson.status = "learning".into();
            }
        }
        if let Some((&n, pages)) = lesson
            .notebook
            .as_deref()
            .and_then(|n| notebooks.get_key_value(n))
        {
            covered.insert(n);
            measure(&mut lesson, pages);
        }
        lessons.push(lesson);
    }
    let taken: HashSet<_> = lessons
        .iter()
        .map(|l| name_key(&l.course, &l.title))
        .collect();
    for (&n, pages) in notebooks.iter().filter(|(n, _)| !covered.contains(*n)) {
        // Lessons are saved by course and title, so two can't share both.
        let key = name_key(&course_by_notebook[n], short(n));
        let unique = same_name[&key] == 1 && !taken.contains(&key);
        let mut lesson = Lesson {
            id: None,
            course: course_by_notebook[n].clone(),
            title: if unique { short(n) } else { n }.to_string(),
            notebook: Some(n.to_string()),
            first_page: None,
            last_page: None,
            status: "learning".into(),
            due: None,
            late: false,
            pages: 0,
            weak_pages: 0,
            last_studied: None,
        };
        measure(&mut lesson, pages);
        lessons.push(lesson);
    }

    let mut in_no_lesson: HashMap<String, Vec<Pages>> = HashMap::new();
    for (&n, pages) in &notebooks {
        let parts = lessons.iter().filter(|l| l.notebook.as_deref() == Some(n));
        let parts: Vec<&Lesson> = parts.filter(|l| is_some_pages(l)).collect();
        if !parts.is_empty() {
            let course = course_by_notebook[n].to_lowercase();
            let left = left_over(n, pages, &parts);
            in_no_lesson.entry(course).or_default().extend(left);
        }
    }

    let mut grouped: BTreeMap<String, Vec<Lesson>> = BTreeMap::new();
    for mut l in lessons {
        l.late = l.status != "learned"
            && l.due
                .as_deref()
                .and_then(|d| d.parse::<NaiveDate>().ok())
                .is_some_and(|d| d < today);
        grouped.entry(l.course.to_lowercase()).or_default().push(l);
    }
    let mut out: Vec<Course> = grouped
        .into_iter()
        .map(|(key, mut lessons)| {
            // Dated lessons in order, then by where they are in the notes.
            lessons.sort_by(|a, b| {
                let order = |l: &Lesson| {
                    (
                        l.due.is_none(),
                        l.due.clone(),
                        l.notebook.is_none(),
                        l.notebook.as_deref().map(in_order),
                        l.first_page,
                        in_order(&l.title),
                    )
                };
                order(a).cmp(&order(b))
            });
            let mut course = Course {
                course: lessons[0].course.clone(),
                planned: 0,
                learning: 0,
                learned: 0,
                percent: 0,
                weak_pages: 0,
                last_studied: lessons.iter().filter_map(|l| l.last_studied).max(),
                lessons,
                in_no_lesson: in_no_lesson.remove(&key).unwrap_or_default(),
            };
            course.count();
            course
        })
        .collect();
    out.sort_by(|a, b| {
        b.last_studied
            .cmp(&a.last_studied)
            .then_with(|| a.course.cmp(&b.course))
    });
    Ok(out)
}

/// To sort names the way people count: "Lecture 2" comes before "Lecture 10".
pub fn in_order(name: &str) -> String {
    const DIGITS: usize = 12;
    let name = name.to_lowercase();
    let mut out = String::with_capacity(name.len() + DIGITS);
    let mut rest = name.as_str();
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        let number = rest[at..].trim_start_matches(|c: char| c.is_ascii_digit());
        let (digits, after) = rest[at..].split_at(rest.len() - at - number.len());
        out.push_str(&rest[..at]);
        out.push_str(&format!("{:0>DIGITS$}", digits.trim_start_matches('0')));
        rest = after;
    }
    out + rest
}

/// Count a lesson's pages, weak spots and when it was last worked on.
fn measure(lesson: &mut Lesson, pages: &[&PageInfo]) {
    let first = lesson.first_page.unwrap_or(1);
    let last = lesson.last_page.unwrap_or(i64::MAX);
    for p in pages.iter().filter(|p| (first..=last).contains(&p.page)) {
        lesson.pages += 1;
        lesson.weak_pages += usize::from(p.flagged || p.revisions >= WEAK_REVISIONS);
        lesson.last_studied = lesson.last_studied.max(Some(p.last_changed));
    }
}

fn names(input: &LessonInput) -> Result<(String, String)> {
    let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (course, title) = (clean(&input.course), clean(&input.title));
    if course.is_empty() || title.is_empty() {
        bail!("A lesson needs a course and a title.");
    }
    if course.chars().count() > 120 || title.chars().count() > 200 {
        bail!("That name is too long.");
    }
    Ok((course, title))
}

/// The courses someone means by a name, or a part of it.
pub fn find_courses(courses: &mut Vec<Course>, wanted: &str) {
    let lower = wanted.trim().to_lowercase();
    let contains = |c: &Course| c.course.to_lowercase().contains(&lower);
    // "Biology" is that course, also when there is a "Microbiology" or a "Cell Biology".
    if courses.iter().any(|c| same(&c.course, wanted)) {
        courses.retain(|c| same(&c.course, wanted));
    } else if courses.iter().any(|c| names::fits(&c.course, wanted)) {
        courses.retain(|c| names::fits(&c.course, wanted));
    } else if courses.iter().any(contains) {
        courses.retain(|c| contains(c));
    } else {
        courses.retain(|c| names::fits_short(&c.course, wanted));
    }
}

/// The only one, or the one that has exactly this name.
fn the_one<'a, T>(
    all: impl Iterator<Item = &'a T> + Clone,
    name: impl Fn(&'a T) -> &'a str,
    wanted: &str,
    is_it: impl Fn(&str, &str) -> bool,
) -> Option<&'a T> {
    if let Some(found) = all.clone().find(|t| same(name(t), wanted)) {
        return Some(found);
    }
    let mut found = all.filter(|t| is_it(name(t), wanted));
    found.next().filter(|_| found.next().is_none())
}

/// The course and the lesson someone means, as they are called now. AI apps don't always write them
/// the way eru does.
fn meant<'a>(
    courses: &'a [Course],
    course: &str,
    title: &str,
) -> (Option<&'a Course>, Option<&'a Lesson>) {
    let without_ending = match title.rsplit_once('.') {
        Some((name, e)) if ENDINGS.contains(&e.to_lowercase().as_str()) => name,
        _ => title,
    };
    let lesson_in = |c: &'a Course| {
        let find = |title| {
            the_one(
                c.lessons.iter(),
                |l: &Lesson| &l.title,
                title,
                names::is_same,
            )
        };
        find(title).or_else(|| find(without_ending))
    };
    let name = |c: &'a Course| c.course.as_str();
    let found = the_one(courses.iter(), name, course, names::is_same)
        .or_else(|| the_one(courses.iter(), name, course, names::is_code_of));
    if let Some(course) = found {
        return (Some(course), lesson_in(course));
    }
    // "Biology" for the course "BIO 110 Cell Biology", when only that one has such a lesson.
    let near = courses.iter().filter(|c| names::fits(&c.course, course));
    let mut near = near.filter_map(|c| lesson_in(c).map(|l| (Some(c), Some(l))));
    let first = near.next().filter(|_| near.next().is_none());
    first.unwrap_or((None, None))
}

/// Save a lesson, filling in what the input leaves out from the lesson as it is now. Says which it
/// is, and whether it is new.
pub fn save(db: &Db, input: &LessonInput) -> Result<(i64, bool)> {
    let (course, title) = names(input)?;
    let (course, title) = (without_id(&course), title_without_id(&title));
    let courses = all_courses(db, Utc::now().date_naive())?;
    let (in_course, now) = meant(&courses, course, title);
    let mut l = SavedLesson {
        course: in_course.map_or(course, |c| &c.course).to_string(),
        title: now.map_or(title, |l| &l.title).to_string(),
        status: "planned".into(),
        ..Default::default()
    };
    // Under the name it was saved with, so that it doesn't get a second time.
    let id = now.and_then(|l| l.id);
    if let Some(saved) = db.saved_lessons()?.into_iter().find(|l| Some(l.id) == id) {
        (l.course, l.title) = (saved.course, saved.title);
    }
    if let Some(now) = now {
        l.notebook = now.notebook.clone();
        l.first_page = now.first_page;
        l.last_page = now.last_page;
        l.status = now.status.clone();
        l.due = now.due.clone();
    } else if input.notebook.as_deref().is_some_and(|n| !n.is_empty()) {
        l.status = "learning".into();
    }
    fill(db, &mut l, input)?;
    db.save_lesson(&l)?;
    let mut saved = db.saved_lessons()?.into_iter();
    match saved.find(|s| s.course == l.course && s.title == l.title) {
        Some(saved) => Ok((saved.id, now.is_none())),
        None => bail!("It could not be saved."),
    }
}

/// Lessons that were just saved, as they are now, and the pages of their notebooks that are in none.
pub fn after_saving(db: &Db, ids: &[i64]) -> Result<(Vec<Lesson>, Vec<Pages>)> {
    let (mut lessons, mut left) = (vec![], vec![]);
    for course in all_courses(db, Local::now().date_naive())? {
        let is_one = |l: &Lesson| l.id.is_some_and(|id| ids.contains(&id));
        lessons.extend(course.lessons.into_iter().filter(is_one));
        left.extend(course.in_no_lesson);
    }
    left.retain(|p: &Pages| {
        let is_in = |l: &Lesson| l.notebook.as_ref() == Some(&p.notebook) && is_some_pages(l);
        lessons.iter().any(is_in)
    });
    lessons.sort_by_key(|l: &Lesson| ids.iter().position(|id| Some(*id) == l.id));
    Ok((lessons, left))
}

/// Copy what the input says into a lesson, checking that it makes sense.
fn fill(db: &Db, l: &mut SavedLesson, input: &LessonInput) -> Result<()> {
    let says_where = input.notebook.is_some() || input.first_page.is_some();
    if let Some(n) = input.notebook.as_deref().filter(|n| !n.trim().is_empty()) {
        let n = find_notebook(db, n)?;
        if l.notebook.as_ref() != Some(&n) {
            (l.first_page, l.last_page) = (None, None);
        }
        l.notebook = Some(n);
    }
    l.first_page = input.first_page.or(l.first_page);
    l.last_page = input.last_page.or(l.last_page);
    if l.first_page.is_some_and(|p| p < 1)
        || l.last_page
            .is_some_and(|last| last < l.first_page.unwrap_or(1))
    {
        bail!("The last page can't come before the first page.");
    }
    if (l.first_page.is_some() || l.last_page.is_some()) && l.notebook.is_none() {
        bail!("Pages need a notebook to go with them.");
    }
    if let (Some(first), Some(n), true) = (l.first_page, &l.notebook, says_where) {
        let pages = db.page_infos()?.into_iter().filter(|p| p.notebook == *n);
        if let Some(last) = pages.map(|p| p.page).max().filter(|last| *last < first) {
            bail!("The last page of \"{n}\" is page {last}.");
        }
    }
    if let Some(s) = &input.status {
        let s = s.trim().to_lowercase();
        if !STATUSES.contains(&s.as_str()) {
            bail!("The status has to be planned, learning or learned.");
        }
        l.status = s;
    }
    if let Some(d) = input.due.as_deref().map(str::trim) {
        l.due = if d.is_empty() {
            None
        } else if let Ok(day) = NaiveDate::parse_from_str(d, "%Y-%m-%d") {
            Some(day.format("%Y-%m-%d").to_string())
        } else {
            bail!("Write the date as YYYY-MM-DD, for example 2027-01-31.");
        };
    }
    Ok(())
}

/// AI apps sometimes ask for the file.
const ENDINGS: [&str; 9] = [
    "md", "markdown", "txt", "pdf", "docx", "pptx", "odt", "odp", "canvas",
];

/// Is it in there as whole words? "week 1" is in "week 1 cells", but not in "week 12".
fn stands_in(name: &str, wanted: &str) -> bool {
    let ends = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
    name.match_indices(wanted).any(|(at, _)| {
        !wanted.is_empty()
            && ends(name[..at].chars().next_back())
            && ends(name[at + wanted.len()..].chars().next())
    })
}

/// How many notebooks to name when a name fits several.
const MOST_NAMED: usize = 10;

/// Find a notebook from what someone calls it: its name, or the title on its first page.
pub fn find_notebook(db: &Db, name: &str) -> Result<String> {
    if let Some(notebook) = notebook_named(db, name)? {
        return Ok(notebook);
    }
    if let Some(notebook) = notebook_titled(db, name)? {
        return Ok(notebook);
    }
    // "Biology/Cells" for "Bio/Cells"
    let all: Vec<String> = db.notebooks()?.into_iter().map(|n| n.notebook).collect();
    if let Some(notebook) = names::in_path(all.iter().map(String::as_str), name) {
        return Ok(notebook.to_string());
    }
    let fits = all.iter().filter(|n| names::fits_short(n, name));
    if let Some(notebook) = only_one(name.trim(), fits.map(String::as_str).collect())? {
        return Ok(notebook);
    }
    // "my osmosis notes"
    let said = names::without_talk(name);
    if said != name.trim()
        && !said.is_empty()
        && let Some(notebook) = notebook_named(db, &said)?.or(notebook_titled(db, &said)?)
    {
        return Ok(notebook);
    }
    let close = names::close(all.iter().map(String::as_str), name);
    let close = match close.is_empty() {
        true => String::new(),
        false => format!(" The names closest to it: {}.", close.join("; ")),
    };
    let name = name.trim();
    bail!("There is no notebook called \"{name}\".{close} list_notebooks shows them all.")
}

/// The one of these that fits, or a list of them if there are several.
fn only_one(name: &str, mut fits: Vec<&str>) -> Result<Option<String>> {
    if fits.len() < 2 {
        return Ok(fits.pop().map(str::to_string));
    }
    // The ones that changed last come first.
    let more = match fits.len().saturating_sub(MOST_NAMED) {
        0 => String::new(),
        more => format!(" and {more} more, which list_notebooks shows"),
    };
    fits.truncate(MOST_NAMED);
    bail!(
        "More than one notebook matches \"{name}\": {}{more}. Use the full name.",
        fits.join("; ")
    )
}

/// The notebook whose first page has this title. "Contract cases" can be in a file called
/// "Notes 4".
pub fn notebook_titled(db: &Db, name: &str) -> Result<Option<String>> {
    // "Bio/Heart" is the notebook in "Bio" that begins with "# Heart".
    let (folder, name) = match name.trim().rsplit_once('/') {
        Some((folder, title)) => (Some(folder), title.trim()),
        None => (None, name.trim()),
    };
    let mut titled = vec![];
    for n in db.notebooks()? {
        let around = n.notebook.rsplit_once('/').map_or("", |(around, _)| around);
        if folder.is_some_and(|f| !names::fits(around, f) && !names::fits_short(around, f)) {
            continue;
        }
        if let Some(first) = db.read_pages(&n.notebook, 0, 1)?.first() {
            titled.push((n.notebook, practise::title_of(&first.text)));
        }
    }
    // One word of a whole sentence is no title.
    let is_most = |title: &str| {
        let words = |text: &str| text.split_whitespace().count();
        words(title) <= 5 * words(name)
    };
    let is_part = |title: &str| is_most(title) && names::fits(title, name);
    let tests: [&dyn Fn(&str) -> bool; 2] = [&|title| names::is_same(title, name), &is_part];
    for test in tests {
        let found = titled.iter().filter(|(_, title)| test(title));
        let found: Vec<&str> = found.map(|(notebook, _)| notebook.as_str()).collect();
        if !found.is_empty() {
            return only_one(name, found);
        }
    }
    Ok(None)
}

/// The notebook with this full name, short name, part of it, or its words. Accents, capitals and the
/// ending of the file don't matter.
pub fn notebook_named(db: &Db, name: &str) -> Result<Option<String>> {
    let all: Vec<String> = db.notebooks()?.into_iter().map(|n| n.notebook).collect();
    let name = name.trim();
    let whole = plain(name);
    let ending = whole.rsplit_once('.').filter(|(_, e)| ENDINGS.contains(e));
    let wanted = ending.map_or(whole.as_str(), |(name, _)| name);
    if let Some(n) = all.iter().find(|n| *n == name) {
        return Ok(Some(n.clone()));
    }
    let tests: [&dyn Fn(&str) -> bool; 8] = [
        // Slides and documents have it in their name: they can be there as a PDF too.
        &|n| plain(n) == whole,
        &|n| plain(short(n)) == whole,
        &|n| plain(n) == wanted,
        &|n| plain(short(n)) == wanted,
        &|n| stands_in(&plain(n), wanted),
        &|n| !wanted.is_empty() && plain(n).contains(wanted),
        &|n| has_words(n, wanted),
        // "Lec 5" and "calc 2"
        &|n| names::fits(n, wanted),
    ];
    for test in tests {
        let found: Vec<&str> = all.iter().map(String::as_str).filter(|n| test(n)).collect();
        if !found.is_empty() {
            return only_one(name, found);
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::PageInput;

    #[test]
    fn says_which_notebooks_a_name_fits() -> Result<()> {
        let db = Db::open_in_memory()?;
        for week in 1..=14 {
            add(&db, &format!("Physics/Week {week}"), 1, "words")?;
        }
        let said = find_notebook(&db, "week").unwrap_err().to_string();
        assert!(
            said.contains(" and 4 more, which list_notebooks shows."),
            "{said}"
        );
        let few = find_notebook(&db, "week 1").unwrap();
        assert_eq!(few, "Physics/Week 1");
        Ok(())
    }

    #[test]
    fn a_notebook_is_found_by_where_its_file_is() -> Result<()> {
        let db = Db::open_in_memory()?;
        for name in [
            "Bio/Plants",
            "Plants",
            "Économie/Les marchés",
            "Bio/Cells.pptx",
        ] {
            add(&db, name, 1, "words")?;
        }
        for (path, notebook) in [
            ("/home/ada/notes/Bio/Plants.md", "Bio/Plants"),
            (r"C:\Users\ada\notes\Bio\Plants.pdf", "Bio/Plants"),
            (r"G:\My Drive\notes\Plants.pdf", "Plants"),
            ("~/notes/Bio/Cells.pptx", "Bio/Cells.pptx"),
            (
                "file:///home/ada/%C3%89conomie/Les%20march%C3%A9s.md",
                "Économie/Les marchés",
            ),
            (
                "obsidian://open?vault=notes&file=Bio%2FPlants",
                "Bio/Plants",
            ),
        ] {
            assert_eq!(find_notebook(&db, path)?, notebook, "{path}");
        }
        // Another file, or only a part of a name.
        for path in ["/home/ada/notes/Bio/Roots.md", "/home/ada/Houseplants.md"] {
            assert!(find_notebook(&db, path).is_err(), "{path}");
        }
        Ok(())
    }

    #[test]
    fn a_course_with_exactly_that_name_is_the_one() -> Result<()> {
        let db = Db::open_in_memory()?;
        for name in ["Cell Biology/A", "Biology/B", "Biology 2/C"] {
            add(&db, name, 1, "words")?;
        }
        let found = |wanted: &str| -> Result<Vec<String>> {
            let mut all = courses(&db, day())?;
            find_courses(&mut all, wanted);
            Ok(all.into_iter().map(|c| c.course).collect())
        };
        assert_eq!(found("biology")?, ["Biology"]);
        assert_eq!(found("bio")?.len(), 3);
        Ok(())
    }

    #[test]
    fn a_notebook_is_found_by_the_title_on_its_first_page() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, "Law/Notes 4", 1, "# Contract cases\n\nCarlill")?;
        add(&db, "Law/Notes 4", 2, "# Tort\n\nDonoghue")?;
        add(
            &db,
            "Law/Lecture 5",
            1,
            "# Lecture 5: Trusts\n\nBeneficiaries",
        )?;
        add(
            &db,
            "Law/Lecture 6",
            1,
            "# Lecture 6: Trusts again\n\nTrustees",
        )?;
        assert_eq!(find_notebook(&db, "contract cases")?, "Law/Notes 4");
        assert_eq!(find_notebook(&db, "Contract")?, "Law/Notes 4");
        assert_eq!(find_notebook(&db, "lec 5")?, "Law/Lecture 5");
        let several = find_notebook(&db, "trusts").unwrap_err().to_string();
        assert!(several.contains("Law/Lecture 5"), "{several}");
        add(
            &db,
            "Law/Diary",
            1,
            "Today we read all about evidence\n\nLong",
        )?;
        for none in ["Tort", "", "!", "Evidence"] {
            let said = find_notebook(&db, none).unwrap_err().to_string();
            assert!(said.contains("There is no notebook"), "{none}: {said}");
        }
        Ok(())
    }

    #[test]
    fn a_name_that_is_nearly_right_is_found_or_gets_close_ones() -> Result<()> {
        let db = Db::open_in_memory()?;
        for name in [
            "Bio/Osmosis",
            "Bio/Mitosis",
            "Chem/Organic reactions",
            "The notes",
        ] {
            add(&db, name, 1, "Words")?;
        }
        assert_eq!(find_notebook(&db, "my osmosis notes")?, "Bio/Osmosis");
        assert_eq!(find_notebook(&db, "the notes")?, "The notes");
        let said = |name: &str| find_notebook(&db, name).unwrap_err().to_string();
        assert!(said("Osmossis").contains("closest to it: Bio/Osmosis. list"));
        let organic = said("organic synthesis");
        assert!(organic.contains("closest to it: Chem/Organic"), "{organic}");
        assert!(!said("History").contains("closest"));
        Ok(())
    }

    #[test]
    fn a_course_with_a_short_name_is_found_by_the_whole_word() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, "Bio/Notes 4", 1, "# Heart\n\nValves")?;
        add(&db, "Bio/Cells", 1, "Mitosis")?;
        add(&db, "Art/Notes 4", 1, "# Heart\n\nSymbols")?;
        assert_eq!(find_notebook(&db, "Biology/Cells")?, "Bio/Cells");
        assert_eq!(find_notebook(&db, "Bio/Heart")?, "Bio/Notes 4");
        assert_eq!(find_notebook(&db, "biology/heart")?, "Bio/Notes 4");
        let said = find_notebook(&db, "History/Heart").unwrap_err().to_string();
        assert!(said.contains("There is no notebook"), "{said}");

        let mut found = courses(&db, NaiveDate::default())?;
        find_courses(&mut found, "biology");
        let found: Vec<&str> = found.iter().map(|c| c.course.as_str()).collect();
        assert_eq!(found, ["Bio"]);
        Ok(())
    }

    #[test]
    fn week_1_is_not_week_12() -> Result<()> {
        let db = Db::open(std::path::Path::new(":memory:"))?;
        for name in ["Week 1 Cells", "Week 10 Genes", "Week 12 Trees"] {
            add(&db, &format!("BIO 110/{name}"), 1, "words")?;
        }
        add(&db, "BIO 1101/Lab", 1, "words")?;
        assert_eq!(find_notebook(&db, "week 1")?, "BIO 110/Week 1 Cells");
        assert_eq!(find_notebook(&db, "week 12")?, "BIO 110/Week 12 Trees");
        // Part of a word still works when nothing fits better.
        assert_eq!(find_notebook(&db, "gene")?, "BIO 110/Week 10 Genes");
        // Only the notebooks of that course are in the answer.
        let many = find_notebook(&db, "bio 110").unwrap_err().to_string();
        assert!(
            many.contains("Week 1 Cells") && !many.contains("Lab"),
            "{many}"
        );
        assert!(find_notebook(&db, "").is_err());
        // The same lecture as slides and as a PDF.
        add(&db, "CHEM/Acids", 1, "words")?;
        add(&db, "CHEM/Acids.pptx", 1, "words")?;
        assert_eq!(find_notebook(&db, "acids.pptx")?, "CHEM/Acids.pptx");
        assert_eq!(find_notebook(&db, "chem/acids.PPTX")?, "CHEM/Acids.pptx");
        assert_eq!(find_notebook(&db, "Acids.pdf")?, "CHEM/Acids");
        assert_eq!(find_notebook(&db, "acids")?, "CHEM/Acids");
        Ok(())
    }

    fn add(db: &Db, notebook: &str, page: i64, text: &str) -> Result<()> {
        let source = format!("/n/{notebook}.pdf");
        db.upsert_page(
            &PageInput {
                notebook,
                source_path: &source,
                page,
                text,
                image_path: None,
                flagged: text.contains("??"),
                handwritten: false,
                fingerprint: "",
            },
            Utc::now(),
        )?;
        Ok(())
    }

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, 11).unwrap()
    }

    fn input(course: &str, title: &str) -> LessonInput {
        LessonInput {
            course: course.into(),
            title: title.into(),
            ..Default::default()
        }
    }

    #[test]
    fn lecture_10_comes_after_lecture_2() -> Result<()> {
        let db = Db::open_in_memory()?;
        let names = [
            "Week 01 Cells",
            "week 2",
            "Week 3.2",
            "Week 3.10",
            "Week 10",
            "Week 20261229",
        ];
        for name in names.iter().rev() {
            add(&db, &format!("Bio/{name}"), 1, "Cells")?;
        }
        let courses = courses(&db, day())?;
        let titles: Vec<&str> = courses[0].lessons.iter().map(|l| &*l.title).collect();
        assert_eq!(titles, names);
        Ok(())
    }

    #[test]
    fn folders_inside_a_course_are_not_courses() -> Result<()> {
        for (notebook, course) in [
            ("CS 101/Heaps", "CS 101"),
            ("Fall 2026/CS 101/Heaps", "CS 101"),
            ("BIO 110/Week 3/Cells", "BIO 110"),
            ("BIO 110/Lectures/02/Cells", "BIO 110"),
            ("BIO 110/Lab_4/Cells", "BIO 110"),
            ("Notes/Maths/Sets", "Maths"),
            ("Labour law/Strikes", "Labour law"),
            ("BIO 110/Unit 2 Genetics/DNA", "Unit 2 Genetics"),
            // Nothing better to call these.
            ("Week 3/Cells", "Week 3"),
            ("Algebra", "Algebra"),
        ] {
            assert_eq!(course_of(notebook, "/n/a.pdf"), course, "{notebook}");
        }
        let db = Db::open_in_memory()?;
        for notebook in ["Bio/Week 1/Cells", "Bio/Week 2/Cells", "Law/Week 1/Cells"] {
            add(&db, notebook, 1, "a")?;
        }
        let courses = courses(&db, day())?;
        let sizes = courses.iter().map(|c| (c.course.as_str(), c.lessons.len()));
        let mut sizes: Vec<_> = sizes.collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [("Bio", 2), ("Law", 1)]);
        Ok(())
    }

    #[test]
    fn lab_reports_and_finals_are_part_of_the_course() {
        for notebook in [
            "Biology/Lab reports/Notes",
            "Biology/Attachments/Notes",
            "Biology/Final exam/Notes",
            "Biology/Finals/Notes",
            "Biology/Midterms/Notes",
            "Biology/Lecture slides/Notes",
            "Biology/Problem sheets/Notes",
            "Biology/Practicals/Notes",
            "Biology/Section 2/Notes",
            "Biology/Session 3/Notes",
            "Biology/Block 2/Notes",
            "Biology/Resources/Notes",
            "Biology/Solutions/Notes",
            "Biology/Cheat sheets/Notes",
            "Biology/Past exams/Notes",
            "Biology/Exam prep/Notes",
        ] {
            assert_eq!(course_of(notebook, "/n/a.pdf"), "Biology", "{notebook}");
        }
        assert_eq!(course_of("Final exam/Notes", "/n/a.pdf"), "Final exam");
        assert_eq!(course_of("Biology/Projects/Notes", "/n/a.pdf"), "Projects");
        assert_eq!(course_of("Testing/Notes", "/n/a.pdf"), "Testing");
    }

    #[test]
    fn a_textbook_or_a_workshop_is_no_course() {
        for folder in [
            "Textbook",
            "Coursework",
            "Course materials",
            "Workshop 3",
            "Prelabs",
            "Test papers",
            "Mark schemes",
            "Answer key",
            "Discussion notes",
            "Review sheets",
            "Exam review",
            "Presentations",
            "Trimester 2",
            "Quarter 3",
            "Lab work",
            "PDFs",
            "Labs",
        ] {
            let notebook = format!("Biology/{folder}/Notes");
            assert_eq!(course_of(&notebook, "/n/a.pdf"), "Biology", "{folder}");
        }
        for (notebook, course) in [
            ("Textbook/Notes", "Textbook"),
            ("English/Literature/Notes", "Literature"),
            ("Biology/Projects/Notes", "Projects"),
            ("Speech/Presenting/Notes", "Presenting"),
        ] {
            assert_eq!(course_of(notebook, "/n/a.pdf"), course, "{notebook}");
        }
    }

    #[test]
    fn more_folders_that_students_have_in_a_course() {
        for folder in [
            "Weeks 1-3",
            "Mid-term 2",
            "Cheatsheets",
            "Lab notes",
            "Revision notes",
            "Past exam papers",
            "Mock exams",
            "Practice problems",
            "Tutorial sheet 4",
            "Homework solutions",
            "Syllabus",
            "Flashcards",
        ] {
            let notebook = format!("Biology/{folder}/Cells");
            assert_eq!(course_of(&notebook, "/n/a.pdf"), "Biology", "{folder}");
            let alone = format!("{folder}/Cells");
            assert_eq!(course_of(&alone, "/n/a.pdf"), folder);
        }
    }

    #[test]
    fn semesters_and_quizzes_are_part_of_the_course() {
        for notebook in [
            "Biology/Semester 1/Cells",
            "Biology/Term 2/Cells",
            "Biology/Fall 2026/Cells",
            "Biology/Spring 2026/Cells",
            "Biology/Summer 2026/Cells",
            "Biology/Winter 2026/Cells",
            "Biology/Autumn 2026/Cells",
            "Biology/Quizzes/Q1",
            "Biology/Tests/T1",
            "Biology/Worksheets/W",
            "Biology/Past Paper/P",
            "Biology/Problem Set 4/A",
            "Biology/PSet 4/A",
            "Biology/Wk 3/A",
            "Biology/Day 3/A",
            "Biology/Recitation 2/A",
            "Biology/Class Notes/A",
            "Biology/My Notes/A",
            "Biology/Study Guides/A",
            "Biology/Formula Sheets/A",
        ] {
            assert_eq!(course_of(notebook, "/n/a.pdf"), "Biology", "{notebook}");
        }
        assert_eq!(course_of("Semester 1/Biology/Cells", "/n/a.pdf"), "Biology");
        assert_eq!(course_of("Semester 1/Cells", "/n/a.pdf"), "Semester 1");
    }

    #[test]
    fn a_week_with_a_topic_is_part_of_the_course() {
        for (notebook, course) in [
            ("Biology/Week 3 - Cells/Notes", "Biology"),
            ("Biology/Lecture 05 – Osmosis/Slides", "Biology"),
            ("Biology/Chapter 2. Enzymes/Notes", "Biology"),
            ("Biology/Problem Set 4: Genes/Notes", "Biology"),
            ("Biology/Week 3/Notes", "Biology"),
            ("Week 3 - Cells/Notes", "Week 3 - Cells"),
            ("Biology/Unit 4 Chemistry/Notes", "Unit 4 Chemistry"),
            ("Biology/Class - Mammals/Notes", "Class - Mammals"),
            ("Science/2026 - Physics/Notes", "2026 - Physics"),
            // What stands behind these is often the course.
            ("School/Semester 1 - Biology/Notes", "Semester 1 - Biology"),
            ("School/Fall 2026: Biology/Notes", "Fall 2026: Biology"),
        ] {
            assert_eq!(course_of(notebook, "/n/a.pdf"), course, "{notebook}");
        }
    }

    #[test]
    fn a_year_is_part_of_the_course() -> Result<()> {
        for folder in [
            "Year 12",
            "year_12",
            "Y12/Year 12",
            "12th grade",
            "Form 5",
            "Senior year",
            "2026-27",
            "Klasse 10",
            "10. Klasse",
            "1ère année",
            "2º ano",
        ] {
            let notebook = format!("Biology/{folder}/Notes");
            let course = if folder.starts_with("Y12") {
                "Y12"
            } else {
                "Biology"
            };
            assert_eq!(course_of(&notebook, "/n/a.pdf"), course, "{folder}");
        }
        for (notebook, course) in [
            ("Year 12/Biology/Notes", "Biology"),
            ("Year 12/Notes", "Year 12"),
            ("School/Year 12 - Biology/Notes", "Year 12 - Biology"),
            ("School/Year 12 Biology/Notes", "Year 12 Biology"),
            ("Schule/Klasse 10 - Biologie/Notes", "Klasse 10 - Biologie"),
        ] {
            assert_eq!(course_of(notebook, "/n/a.pdf"), course, "{notebook}");
        }

        // An older eru saved lessons of both in one course.
        let db = Db::open_in_memory()?;
        for course in ["Biology", "Chemistry"] {
            let notebook = format!("{course}/Year 12/{course} notes");
            add(&db, &notebook, 1, "a")?;
            add(&db, &format!("{course}/Year 12/More"), 1, "a")?;
            db.save_lesson(&SavedLesson {
                course: "Year 12".into(),
                title: format!("{course} notes"),
                notebook: Some(notebook),
                status: "learned".into(),
                ..Default::default()
            })?;
        }
        let count = |db: &Db| -> Result<Vec<(String, usize, usize)>> {
            let all = courses(db, day())?.into_iter();
            let mut all: Vec<_> = all
                .map(|c| (c.course, c.learned, c.lessons.len()))
                .collect();
            all.sort();
            Ok(all)
        };
        let two = |learned| {
            ["Biology", "Chemistry"]
                .map(|c| (c.to_string(), learned, 2))
                .to_vec()
        };
        assert_eq!(count(&db)?, two(1));
        // Saving one again doesn't make a second one.
        for course in ["Biology", "Chemistry"] {
            let mut again = input(course, &format!("{course} notes"));
            again.status = Some("learning".into());
            save(&db, &again)?;
        }
        assert_eq!(count(&db)?, two(0));
        Ok(())
    }

    #[test]
    fn folders_inside_a_course_have_names_in_other_languages() {
        for folder in [
            "Übungen",
            // The way a Mac stores it.
            "U\u{308}bungen",
            "Übungsblatt 3",
            "3. Woche",
            "WS 2026-27",
            "Altklausuren",
            "Travaux dirigés",
            "TD 4",
            "Séance 2 - Osmose",
            "1er semestre",
            "2ème partie",
            "Apuntes",
            "2º cuatrimestre",
            "Exámenes parciales",
            "Anotações",
            "Lezione 5",
            "Hoorcolleges",
            "2nd semester",
        ] {
            let notebook = format!("Biologie/{folder}/Notes");
            assert_eq!(course_of(&notebook, "/n/a.pdf"), "Biologie", "{folder}");
        }
        for (notebook, course) in [
            ("Übungen/Notes", "Übungen"),
            ("Uni/Teoría política/Notes", "Teoría política"),
            ("École/Semestre 1 - Biologie/Notes", "Semestre 1 - Biologie"),
            ("Schule/2a Geschichte/Notes", "2a Geschichte"),
            ("Uni/SS Titanic/Notes", "SS Titanic"),
        ] {
            assert_eq!(course_of(notebook, "/n/a.pdf"), course, "{notebook}");
        }
    }

    #[test]
    fn numbers_from_notion_are_not_part_of_a_name() -> Result<()> {
        let id = |n: u8| format!("{n:032x}");
        let folder = format!("Export/Biology {}", id(1));
        let cells = format!("{folder}/Lectures {}/Cells {}", id(2), id(3));
        assert_eq!(course_of(&cells, "/n/a.md"), "Biology");
        for name in ["Cells", "Room 0123", &format!("Cells{}", id(3)), &id(3)] {
            assert_eq!(without_id(name), name);
        }

        let db = Db::open_in_memory()?;
        add(&db, &cells, 1, "a")?;
        add(&db, &format!("{folder}/Genes {}", id(4)), 1, "b")?;
        let names = |db: &Db| -> Result<Vec<(String, String, String)>> {
            let all = courses(db, day())?.into_iter().flat_map(|c| c.lessons);
            Ok(all.map(|l| (l.course, l.title, l.status)).collect())
        };
        let lesson = |title: &str, status: &str| {
            ("Biology".to_string(), title.to_string(), status.to_string())
        };
        assert_eq!(
            names(&db)?,
            [lesson("Genes", "learning"), lesson("Cells", "learning")]
        );
        // The page about the course, next to its folder.
        add(&db, &folder, 1, "d")?;
        assert!(names(&db)?.contains(&lesson("Biology", "learning")));
        // Two with one name stay apart, also when they are saved.
        add(&db, &format!("{folder}/Genes {}", id(5)), 1, "c")?;
        let twins = names(&db)?;
        let mut done = input("Biology", &twins[0].1);
        done.status = Some("learned".into());
        save(&db, &done)?;
        let learned = names(&db)?;
        assert_eq!((learned.len(), &learned[0].1), (4, &twins[0].1));
        assert_eq!(learned.iter().filter(|l| l.2 == "learned").count(), 1);
        let db = Db::open_in_memory()?;
        add(&db, &cells, 1, "a")?;
        add(&db, &format!("{folder}/Genes {}", id(4)), 1, "b")?;
        // An older version saved one with the number behind it.
        db.save_lesson(&SavedLesson {
            course: format!("Biology {}", id(1)),
            title: format!("Cells {}", id(3)),
            notebook: Some(cells),
            status: "learning".into(),
            ..Default::default()
        })?;
        for title in ["Cells", "Genes"] {
            let mut done = input("Biology", title);
            done.status = Some("learned".into());
            save(&db, &done)?;
        }
        assert_eq!(
            names(&db)?,
            [lesson("Genes", "learned"), lesson("Cells", "learned")]
        );
        Ok(())
    }

    #[test]
    fn notebooks_are_lessons_until_split_up() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, "CS 101/Heaps", 1, "a")?;
        add(&db, "Algebra", 1, "groups")?;
        add(&db, "Algebra", 2, "rings??")?;
        let c = courses(&db, day())?;
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|c| c.learning == 1 && c.percent == 0));

        for (title, page, status) in [("Groups", 1, "learned"), ("Rings", 2, "learning")] {
            save(
                &db,
                &LessonInput {
                    notebook: Some("algebra".into()),
                    first_page: Some(page),
                    last_page: Some(page),
                    status: Some(status.into()),
                    ..input("Algebra", title)
                },
            )?;
        }
        let c = courses(&db, day())?;
        let algebra = c.iter().find(|c| c.course == "Algebra").unwrap();
        assert_eq!((algebra.lessons.len(), algebra.percent), (2, 50));
        assert_eq!(algebra.lessons[0].weak_pages, 0);
        assert_eq!(algebra.lessons[1].weak_pages, 1);
        Ok(())
    }

    /// Semester 1/Math/Notes and Semester 2/Math/Notes are both "Notes" in the course Math.
    #[test]
    fn notebooks_with_the_same_name_keep_their_own_progress() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, "S1/Math/Notes", 1, "a")?;
        add(&db, "S2/math/notes", 1, "b")?;
        // What the lesson screen sends when a status is clicked.
        let mark = |notebook: &str, status: &str| -> Result<()> {
            let courses = courses(&db, day())?;
            let l = courses[0]
                .lessons
                .iter()
                .find(|l| l.notebook.as_deref() == Some(notebook))
                .unwrap();
            save(
                &db,
                &LessonInput {
                    notebook: l.notebook.clone(),
                    status: Some(status.into()),
                    ..input(&l.course, &l.title)
                },
            )?;
            Ok(())
        };
        mark("S1/Math/Notes", "learned")?;
        mark("S2/math/notes", "planned")?;
        let c = courses(&db, day())?;
        let status: Vec<_> = c[0]
            .lessons
            .iter()
            .map(|l| (l.notebook.as_deref().unwrap(), l.status.as_str()))
            .collect();
        assert_eq!(
            status,
            [("S1/Math/Notes", "learned"), ("S2/math/notes", "planned")]
        );
        Ok(())
    }

    #[test]
    fn a_planned_lesson_starts_when_its_notes_appear() -> Result<()> {
        let db = Db::open_in_memory()?;
        save(
            &db,
            &LessonInput {
                due: Some("2026-03-10".into()),
                ..input("CS 101", "Tries")
            },
        )?;
        let c = courses(&db, day())?;
        assert_eq!(c[0].lessons[0].status, "planned");
        assert!(c[0].lessons[0].late);
        add(&db, "CS 101/tries", 1, "prefix tree")?;
        let c = courses(&db, day())?;
        assert_eq!(c[0].lessons.len(), 1);
        assert_eq!(c[0].lessons[0].status, "learning");
        // Changing one thing keeps the rest.
        save(
            &db,
            &LessonInput {
                status: Some("learned".into()),
                ..input("cs 101", "tries")
            },
        )?;
        let l = &courses(&db, day())?[0].lessons[0];
        assert_eq!(l.due.as_deref(), Some("2026-03-10"));
        assert_eq!(l.notebook.as_deref(), Some("CS 101/tries"));
        assert!(!l.late);
        Ok(())
    }

    #[test]
    fn names_that_are_nearly_right_update_the_lesson_that_is_there() -> Result<()> {
        let db = Db::open_in_memory()?;
        for notebook in [
            "BIO 110 Cell Biology/Osmosis",
            "Calculus II/Series",
            "Économie/Marchés",
        ] {
            add(&db, notebook, 1, "a")?;
        }
        for (course, title) in [
            ("bio110", "osmosis"),
            ("Calculus 2", "Series.md"),
            ("economie", "Marches"),
            // Only one course like that has such a lesson.
            ("Cell Biology", "Osmosis"),
            ("Calculus", "Series"),
        ] {
            let mut done = input(course, title);
            done.status = Some(" Learned".into());
            let (_, is_new) = save(&db, &done)?;
            assert!(!is_new, "{course}: {title}");
        }
        let c = courses(&db, day())?;
        assert_eq!((c.len(), c.iter().all(|c| c.percent == 100)), (3, true));
        // A plan for a course goes to that course, and a new course can sound like another one.
        assert!(save(&db, &input("BIO 110", "Mitosis"))?.1);
        assert!(save(&db, &input("Calculus", "Limits"))?.1);
        let mut names: Vec<_> = courses(&db, day())?;
        names.sort_by(|a, b| a.course.cmp(&b.course));
        let names: Vec<_> = names
            .iter()
            .map(|c| (&*c.course, c.lessons.len()))
            .collect();
        let bio = ("BIO 110 Cell Biology", 2);
        assert_eq!(
            names,
            [bio, ("Calculus", 1), ("Calculus II", 1), ("Économie", 1)]
        );
        Ok(())
    }

    #[test]
    fn a_notebook_that_was_split_up_is_no_lesson_itself() -> Result<()> {
        let db = Db::open_in_memory()?;
        for page in 1..=9 {
            add(&db, "Bio/Lectures", page, "a")?;
        }
        let mut whole = input("Bio", "Lectures");
        whole.status = Some("learned".into());
        save(&db, &whole)?;
        let part = |title: &str, first, last| LessonInput {
            notebook: Some("lectures".into()),
            first_page: Some(first),
            last_page: Some(last),
            ..input("Bio", title)
        };
        let ids = [
            save(&db, &part("Cells", 2, 3))?.0,
            save(&db, &part("Genes", 6, 7))?.0,
        ];
        let c = courses(&db, day())?;
        let titles: Vec<_> = c[0].lessons.iter().map(|l| &*l.title).collect();
        assert_eq!((titles, c[0].percent), (vec!["Cells", "Genes"], 0));
        // The rest can be told to the student.
        let (lessons, left) = after_saving(&db, &ids)?;
        assert_eq!(lessons.len(), 2);
        let left: Vec<_> = left.iter().map(|p| (p.first_page, p.last_page)).collect();
        assert_eq!(left, [(1, 1), (4, 5), (8, 9)]);
        assert!(save(&db, &part("Nothing", 10, 12)).is_err());
        // Nothing of the lesson from before is lost.
        whole.status = None;
        save(&db, &whole)?;
        let saved = db.saved_lessons()?;
        assert!(
            saved
                .iter()
                .any(|l| l.title == "Lectures" && l.status == "learned")
        );
        Ok(())
    }

    #[test]
    fn a_course_is_found_by_part_of_its_name() -> Result<()> {
        let db = Db::open_in_memory()?;
        for notebook in ["BIO 110 Cell Biology/A", "Microbiology/A", "Calculus II/A"] {
            add(&db, notebook, 1, "a")?;
        }
        for (wanted, course) in [
            ("biology", "BIO 110 Cell Biology"),
            ("bio110", "BIO 110 Cell Biology"),
            ("calc 2", "Calculus II"),
            ("microbio", "Microbiology"),
            ("robiol", "Microbiology"),
        ] {
            let mut all = courses(&db, day())?;
            find_courses(&mut all, wanted);
            let names: Vec<_> = all.iter().map(|c| &*c.course).collect();
            assert_eq!(names, [course], "{wanted}");
        }
        Ok(())
    }

    #[test]
    fn refuses_lessons_that_make_no_sense() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, "A/Heaps", 1, "a")?;
        add(&db, "B/Heaps", 1, "b")?;
        let bad = |f: &dyn Fn(&mut LessonInput)| {
            let mut i = input("A", "x");
            f(&mut i);
            save(&db, &i).is_err()
        };
        assert!(bad(&|i| i.title = "  ".into()));
        assert!(bad(&|i| i.status = Some("done".into())));
        assert!(bad(&|i| i.due = Some("next week".into())));
        assert!(bad(&|i| i.first_page = Some(3)));
        assert!(bad(&|i| i.notebook = Some("nope".into())));
        assert!(bad(&|i| i.notebook = Some("heaps".into())), "two match");
        assert!(!bad(&|i| i.notebook = Some("b/heaps".into())));
        Ok(())
    }
}
