//! The lesson and progress trackers: courses, the lessons in them, and how far along they are.
//!
//! A course is a folder of notebooks, or a PDF notebook that isn't in a folder. Every notebook is
//! a lesson until the user (or their AI app) splits it up or plans more.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::{Result, bail};
use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc};
use serde::{Deserialize, Serialize};

use crate::db::{Db, PageInfo, SavedLesson, StudySession};

/// Pages revised at least this many times count as weak spots.
pub const WEAK_REVISIONS: i64 = 3;
/// How many weeks the progress graph shows.
const WEEKS: i64 = 12;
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
    /// Minutes studied in the last 30 days.
    pub recent_minutes: i64,
    pub last_studied: Option<DateTime<Utc>>,
    pub lessons: Vec<Lesson>,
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

/// Which course a notebook belongs to.
fn course_of(notebook: &str, source_path: &str) -> String {
    let mut parts = notebook.rsplit('/');
    let name = parts.next().unwrap_or(notebook);
    match parts.next() {
        Some(folder) if !folder.is_empty() => folder.to_string(),
        _ if source_path.to_lowercase().ends_with(".pdf") => name.to_string(),
        _ => LOOSE.to_string(),
    }
}

fn short(notebook: &str) -> &str {
    notebook.rsplit('/').next().unwrap_or(notebook)
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn name_key(course: &str, title: &str) -> (String, String) {
    (course.to_lowercase(), title.to_lowercase())
}

/// Every course with its lessons, most recently studied first.
pub fn courses(db: &Db, sessions: &[StudySession], today: NaiveDate) -> Result<Vec<Course>> {
    let infos = db.page_infos()?;
    let mut notebooks: BTreeMap<&str, Vec<&PageInfo>> = BTreeMap::new();
    for p in &infos {
        notebooks.entry(&p.notebook).or_default().push(p);
    }
    let course_by_notebook: BTreeMap<&str, String> = notebooks
        .iter()
        .map(|(&n, pages)| (n, course_of(n, &pages[0].source_path)))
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
            course: saved.course,
            title: saved.title,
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

    // Time belongs to the course its notebook's lessons are filed under.
    let mut filed: HashMap<&str, String> = HashMap::new();
    for l in &lessons {
        if let Some((&n, _)) = l
            .notebook
            .as_deref()
            .and_then(|n| notebooks.get_key_value(n))
        {
            filed.entry(n).or_insert_with(|| l.course.to_lowercase());
        }
    }
    let mut minutes: HashMap<&str, i64> = HashMap::new();
    for s in sessions {
        if let Some(course) = filed.get(s.notebook.as_str()) {
            *minutes.entry(course).or_default() += s.minutes;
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
                        l.notebook.clone(),
                        l.first_page,
                        l.title.to_lowercase(),
                    )
                };
                order(a).cmp(&order(b))
            });
            let count = |s: &str| lessons.iter().filter(|l| l.status == s).count();
            let learned = count("learned");
            Course {
                course: lessons[0].course.clone(),
                planned: count("planned"),
                learning: count("learning"),
                learned,
                percent: learned * 100 / lessons.len(),
                weak_pages: lessons.iter().map(|l| l.weak_pages).sum(),
                recent_minutes: minutes.get(key.as_str()).copied().unwrap_or(0),
                last_studied: lessons.iter().filter_map(|l| l.last_studied).max(),
                lessons,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.last_studied
            .cmp(&a.last_studied)
            .then_with(|| a.course.cmp(&b.course))
    });
    Ok(out)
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

/// Save a lesson exactly as given. With an `id` this replaces that lesson, else it is a new one.
pub fn put(db: &Db, id: Option<i64>, input: &LessonInput) -> Result<()> {
    let (course, title) = names(input)?;
    let taken = db
        .saved_lessons()?
        .iter()
        .any(|l| same(&l.course, &course) && same(&l.title, &title) && Some(l.id) != id);
    if taken {
        bail!("{course} already has a lesson called \"{title}\".");
    }
    let mut l = SavedLesson {
        course,
        title,
        status: "planned".into(),
        ..Default::default()
    };
    fill(db, &mut l, input)?;
    // Under its old name it would stay behind as a second lesson.
    db.replace_lesson(id, &l)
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

/// Save a lesson, filling in what the input leaves out from the lesson as it is now.
pub fn save(db: &Db, input: &LessonInput) -> Result<()> {
    let (course, title) = names(input)?;
    let today = Utc::now().date_naive();
    let now = courses(db, &[], today)?
        .into_iter()
        .flat_map(|c| c.lessons)
        .find(|l| same(&l.course, &course) && same(&l.title, &title));
    let mut l = SavedLesson {
        course,
        title,
        status: "planned".into(),
        ..Default::default()
    };
    if let Some(now) = now {
        l.notebook = now.notebook;
        l.first_page = now.first_page;
        l.last_page = now.last_page;
        l.status = now.status;
        l.due = now.due;
    } else if input.notebook.as_deref().is_some_and(|n| !n.is_empty()) {
        l.status = "learning".into();
    }
    fill(db, &mut l, input)?;
    db.save_lesson(&l)
}

/// Copy what the input says into a lesson, checking that it makes sense.
fn fill(db: &Db, l: &mut SavedLesson, input: &LessonInput) -> Result<()> {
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
    if let Some(s) = &input.status {
        if !["planned", "learning", "learned"].contains(&s.as_str()) {
            bail!("The status has to be planned, learning or learned.");
        }
        l.status = s.clone();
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

/// Find a notebook from what someone calls it: its full name, its short name, or part of it.
pub fn find_notebook(db: &Db, name: &str) -> Result<String> {
    let all: Vec<String> = db.notebooks()?.into_iter().map(|n| n.notebook).collect();
    let name = name.trim();
    let wanted = name.to_lowercase();
    if let Some(n) = all.iter().find(|n| *n == name) {
        return Ok(n.clone());
    }
    let tests: [&dyn Fn(&str) -> bool; 3] = [
        &|n| n.to_lowercase() == wanted,
        &|n| short(n).to_lowercase() == wanted,
        &|n| !wanted.is_empty() && n.to_lowercase().contains(&wanted),
    ];
    for test in tests {
        let found: Vec<&String> = all.iter().filter(|n| test(n)).collect();
        match found.as_slice() {
            [] => {}
            [one] => return Ok((*one).clone()),
            many => {
                let names: Vec<&str> = many.iter().take(10).map(|n| n.as_str()).collect();
                bail!(
                    "More than one notebook matches \"{name}\": {}. Use the full name.",
                    names.join("; ")
                );
            }
        }
    }
    bail!("There is no notebook called \"{name}\". list_notebooks shows them all.")
}

#[derive(Debug, Serialize)]
pub struct Week {
    /// The Monday it starts on.
    pub from: NaiveDate,
    pub minutes: i64,
}

/// Minutes studied in each of the last weeks, oldest first. The last one is this week.
pub fn weeks<Tz: TimeZone>(sessions: &[StudySession], today: NaiveDate, tz: &Tz) -> Vec<Week> {
    let monday = |d: NaiveDate| d - Duration::days(d.weekday().num_days_from_monday() as i64);
    let mut out: Vec<Week> = (0..WEEKS)
        .rev()
        .map(|w| Week {
            from: monday(today) - Duration::weeks(w),
            minutes: 0,
        })
        .collect();
    for s in sessions {
        let week = monday(s.started.with_timezone(tz).date_naive());
        if let Some(w) = out.iter_mut().find(|w| w.from == week) {
            w.minutes += s.minutes;
        }
    }
    out
}

/// The first day `weeks` needs sessions for.
pub fn weeks_since(now: DateTime<Utc>) -> DateTime<Utc> {
    now - Duration::weeks(WEEKS + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::PageInput;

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
    fn notebooks_are_lessons_until_split_up() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, "CS 101/Heaps", 1, "a")?;
        add(&db, "Algebra", 1, "groups")?;
        add(&db, "Algebra", 2, "rings??")?;
        let c = courses(&db, &[], day())?;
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
        let c = courses(&db, &[], day())?;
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
            let courses = courses(&db, &[], day())?;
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
            )
        };
        mark("S1/Math/Notes", "learned")?;
        mark("S2/math/notes", "planned")?;
        let c = courses(&db, &[], day())?;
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
        let c = courses(&db, &[], day())?;
        assert_eq!(c[0].lessons[0].status, "planned");
        assert!(c[0].lessons[0].late);
        add(&db, "CS 101/tries", 1, "prefix tree")?;
        let c = courses(&db, &[], day())?;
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
        let l = &courses(&db, &[], day())?[0].lessons[0];
        assert_eq!(l.due.as_deref(), Some("2026-03-10"));
        assert_eq!(l.notebook.as_deref(), Some("CS 101/tries"));
        assert!(!l.late);
        Ok(())
    }

    #[test]
    fn editing_a_lesson_replaces_it() -> Result<()> {
        let db = Db::open_in_memory()?;
        put(&db, None, &input("CS 101", "Tries"))?;
        assert!(put(&db, None, &input("cs 101", "tries")).is_err(), "taken");
        let id = db.saved_lessons()?[0].id;
        put(&db, Some(id), &input("CS 101", "Prefix trees"))?;
        let saved = db.saved_lessons()?;
        assert_eq!((saved.len(), saved[0].title.as_str()), (1, "Prefix trees"));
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

    #[test]
    fn adds_up_weeks() {
        let at = |d| Utc.with_ymd_and_hms(2026, 3, d, 12, 0, 0).unwrap();
        let session = |d, minutes| StudySession {
            notebook: "n".into(),
            started: at(d),
            ended: at(d),
            minutes,
            pages_touched: 1,
        };
        // March 9 2026 is a Monday.
        let w = weeks(
            &[session(8, 5), session(9, 20), session(11, 10)],
            day(),
            &Utc,
        );
        assert_eq!(w.len(), 12);
        assert_eq!((w[10].minutes, w[11].minutes), (5, 30));
    }
}
