//! What to look at next: the areas the user studies, how long ago they opened each notebook, when
//! each one is due, and how sure they were the last time an AI app went over it with them.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use rayon::prelude::*;
use serde::Serialize;

use crate::config::{Area, Emphasis, Plan, Style};
use crate::db::{Db, Recall, WeakSpot};
use crate::exams::{self, Schedule};
use crate::lessons::{self, Course, Lesson, WEAK_REVISIONS, in_order};
use crate::practise;
use crate::practise::about::{about, says_nothing};

/// Notebooks untouched for longer than this are finished courses, not overdue reviews, unless the
/// user says they are studying them.
const FORGOTTEN_AFTER: i64 = 120;
/// Days since a notebook was opened, in steps. Longest ago comes first.
pub const STEPS: [i64; 5] = [3, 7, 14, 30, 60];
/// Below this the user was shaky on something.
pub const SHAKY: i64 = 70;
/// From here on a weak spot is no longer one.
pub const SOLID: i64 = 80;

/// Days to wait after the 1st, 2nd, 3rd... day of study before looking at a notebook again.
fn waits(style: Style) -> [i64; 6] {
    match style {
        Style::Steady => [1, 3, 7, 14, 30, 60],
        Style::Weekly => [7, 7, 14, 14, 30, 60],
        Style::Exam => [1, 2, 4, 7, 10, 14],
    }
}

/// How long to wait before a notebook comes back.
fn wait(style: Style, emphasis: Emphasis, days_studied: usize, confidence: Option<i64>) -> i64 {
    let waits = waits(style);
    let mut days = waits[days_studied.clamp(1, waits.len()) - 1];
    days = match emphasis {
        Emphasis::Light => days * 3 / 2,
        Emphasis::Normal => days,
        Emphasis::Most => (days * 2 + 2) / 3,
    };
    if confidence.is_some_and(|c| c < SHAKY) {
        days = (days + 1) / 2;
    }
    days.max(1)
}

/// The same, but with an exam ahead at most a third of the days until then, so that there is time to
/// see it once more.
pub fn fitted_wait(
    style: Style,
    emphasis: Emphasis,
    days_studied: usize,
    confidence: Option<i64>,
    until_exam: Option<i64>,
) -> i64 {
    let days = wait(style, emphasis, days_studied, confidence);
    match until_exam {
        Some(left) => days.min((left + 2) / 3).max(1),
        None => days,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub notebook: String,
    /// What it is about, when its name is only a date or a number (`say_about`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    pub area: String,
    pub emphasis: Emphasis,
    pub last_studied: DateTime<Utc>,
    pub days_ago: i64,
    /// Days past the date it should have been looked at again (0 = due today, below 0 = not yet).
    pub overdue: i64,
    /// On how many different days it was studied so far.
    pub times: usize,
    pub weak_pages: usize,
    pub confidence: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct AreaInfo {
    pub name: String,
    pub chosen: bool,
    /// For an area that isn't chosen, this and the exam are what the student said before.
    pub emphasis: Emphasis,
    pub exam: Option<NaiveDate>,
    pub notebooks: usize,
    /// Days since any of its notebooks was studied.
    pub days_ago: Option<i64>,
    pub weak_pages: usize,
    pub confidence: Option<i64>,
}

/// Something an AI app went over with the user, and how that changed.
#[derive(Debug, Serialize)]
pub struct Topic {
    pub topic: String,
    pub notebook: String,
    pub page: Option<i64>,
    pub app: String,
    pub at: DateTime<Utc>,
    /// The first score and the latest one.
    pub first: i64,
    pub confidence: i64,
    pub times: usize,
    pub note: String,
    /// The user was unsure of it at first, or it is on a weak page.
    pub shaky: bool,
}

/// How sure the user is of the things they were shaky on.
#[derive(Debug, Default, Serialize)]
pub struct Confidence {
    pub start: Option<i64>,
    pub now: Option<i64>,
    pub shaky: usize,
    pub solid: usize,
    /// The average after each review, oldest first.
    pub history: Vec<i64>,
}

#[derive(Debug, Serialize)]
pub struct Weak {
    #[serde(flatten)]
    pub spot: WeakSpot,
    pub confidence: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub areas: Vec<AreaInfo>,
    /// Every notebook in the chosen areas, longest ago first.
    pub items: Vec<Item>,
    pub weak_spots: Vec<Weak>,
    pub topics: Vec<Topic>,
    pub confidence: Confidence,
    pub exams: Schedule,
}

impl Overview {
    /// Notebooks due for another look, most overdue first.
    pub fn due(&self) -> Vec<&Item> {
        let mut due: Vec<&Item> = self.studied_now().filter(|i| i.overdue >= 0).collect();
        due.sort_by_cached_key(|i| (Reverse(i.overdue), in_order(&i.notebook)));
        due
    }

    /// The notebooks of the chosen areas, or without any, all but those of finished courses.
    fn studied_now(&self) -> impl Iterator<Item = &Item> {
        let anything_chosen = self.areas.iter().any(|a| a.chosen);
        let is_now = move |i: &&Item| anything_chosen || i.days_ago <= FORGOTTEN_AFTER;
        self.items.iter().filter(is_now)
    }

    /// The names of those.
    pub fn now(&self) -> HashSet<&str> {
        self.studied_now().map(|i| i.notebook.as_str()).collect()
    }

    /// Weak pages the user isn't sure of yet: (marked, rewritten often).
    pub fn weak_counts(&self) -> (usize, usize) {
        let open = || self.weak_spots.iter().filter(|w| !w.is_solid());
        let marked = open().filter(|w| w.spot.flagged).count();
        (marked, open().count() - marked)
    }
}

impl Weak {
    /// This, and what the page is about when the marked line doesn't say so. "Why??" can be on any.
    pub fn shown(&self) -> serde_json::Value {
        let mut shown = serde_json::json!(self);
        if let Some(title) = practise::title_beside(&self.spot.text, &self.spot.snippet) {
            shown["about"] = title.into();
        }
        shown
    }

    pub fn is_solid(&self) -> bool {
        self.confidence.is_some_and(|c| c >= SOLID)
    }
}

/// Which area each notebook belongs to. Its lessons can be in several: then a wanted one goes first.
fn area_of(courses: &[Course], wanted: impl Fn(&str) -> bool) -> HashMap<&str, &str> {
    let mut area_of: HashMap<&str, &str> = HashMap::new();
    for l in courses.iter().flat_map(|c| &c.lessons) {
        if let Some(n) = &l.notebook {
            let area = area_of.entry(n).or_insert(&l.course);
            if !wanted(area) && wanted(&l.course) {
                *area = &l.course;
            }
        }
    }
    area_of
}

/// Makes the names of areas and courses comparable.
fn key(name: &str) -> String {
    lessons::without_id(name.trim()).to_lowercase()
}

/// The study plan with the names that courses have now. The student may have renamed the folder of a
/// course, and its exam and everything due would be gone from Review.
pub fn plan_now(db: &Db, plan: &Plan, courses: &[Course]) -> Result<Plan> {
    // A lesson can still be planned in a course that has no notes any more.
    let has_notes = |c: &&Course| c.lessons.iter().any(|l| l.pages > 0);
    let there = courses.iter().filter(has_notes).map(|c| key(&c.course));
    let there: HashSet<String> = there.collect();
    let mut plan = plan.clone();
    for i in 0..plan.areas.len() {
        let mut name = plan.areas[i].name.clone();
        // It can have been renamed more than once, and back again.
        for _ in 0..10 {
            if there.contains(&key(&name)) {
                break;
            }
            match db.new_name_of(&key(&name))? {
                Some(new) => name = new,
                None => break,
            }
        }
        let is_new = !plan.areas.iter().any(|a| key(&a.name) == key(&name));
        if is_new && there.contains(&key(&name)) {
            plan.areas[i].name = name;
        }
    }
    // An older eru took "Übungen" for a course. Its notes are in the courses around it now.
    let mut areas: Vec<Area> = vec![];
    let mut instead: Vec<Area> = vec![];
    for area in std::mem::take(&mut plan.areas) {
        if there.contains(&key(&area.name)) || !lessons::is_part(&area.name) {
            areas.push(area);
            continue;
        }
        let around: Vec<&Course> = courses
            .iter()
            .filter(|c| c.lessons.iter().any(|l| is_below(l, &area.name)))
            .collect();
        if around.is_empty() {
            areas.push(area.clone());
        }
        for course in &around {
            instead.push(Area {
                name: course.course.clone(),
                emphasis: area.emphasis,
                // Nobody knows which of several the exam is in.
                exam: area.exam.filter(|_| around.len() == 1),
            });
        }
    }
    for area in instead {
        if !areas.iter().any(|a| key(&a.name) == key(&area.name)) {
            areas.push(area);
        }
    }
    plan.areas = areas;
    Ok(plan)
}

/// Are the notes of this lesson in a folder with that name?
fn is_below(lesson: &Lesson, folder: &str) -> bool {
    let notebook = lesson.notebook.as_deref().unwrap_or("");
    let (folders, _) = notebook.rsplit_once('/').unwrap_or_default();
    folders.split('/').any(|f| key(f) == key(folder))
}

/// The notebooks in the areas that matter most to the user.
pub fn matter_most(plan: &Plan, courses: &[Course]) -> HashSet<String> {
    let most: HashSet<String> = plan
        .areas
        .iter()
        .filter(|a| a.emphasis == Emphasis::Most)
        .map(|a| key(&a.name))
        .collect();
    area_of(courses, |c| most.contains(&key(c)))
        .into_iter()
        .filter(|(_, area)| most.contains(&key(area)))
        .map(|(notebook, _)| notebook.to_string())
        .collect()
}

/// Put everything about reviewing together.
pub fn overview<Tz: TimeZone>(
    db: &Db,
    plan: &Plan,
    courses: &[Course],
    now: DateTime<Utc>,
    tz: &Tz,
) -> Result<Overview> {
    let plan = &plan_now(db, plan, courses)?;
    let today = now.with_timezone(tz).date_naive();
    let days_since = |at: DateTime<Utc>| (today - at.with_timezone(tz).date_naive()).num_days();
    let chosen: HashMap<String, Emphasis> = plan
        .areas
        .iter()
        .map(|a| (key(&a.name), a.emphasis))
        .collect();

    let exams: HashMap<String, NaiveDate> = plan
        .areas
        .iter()
        .filter_map(|a| Some((key(&a.name), a.exam?)))
        .collect();

    let area_of = area_of(courses, |c| chosen.contains_key(&key(c)));
    let wanted = |notebook: &str| {
        chosen.is_empty()
            || area_of
                .get(notebook)
                .is_some_and(|a| chosen.contains_key(&key(a)))
    };

    let copies = copies(db, wanted)?;
    let name = |notebook: &str| copies.get(notebook).map_or(notebook, |n| n).to_string();
    let mut recalls = db.recalls()?;
    recalls
        .iter_mut()
        .for_each(|r| r.notebook = name(&r.notebook));
    let mut weak = weak_spots(db, &recalls, WEAK_REVISIONS, &copies)?;
    let weak_pages: HashSet<(String, i64)> = weak
        .iter()
        .map(|w| (w.spot.notebook.clone(), w.spot.page))
        .collect();
    let topics = topics(&recalls, &weak_pages);
    let sure = |notebook: &str| {
        average(
            topics
                .iter()
                .filter(|t| t.notebook == notebook)
                .map(|t| t.confidence),
        )
    };

    let mut studied: HashMap<String, (DateTime<Utc>, BTreeSet<NaiveDate>)> = HashMap::new();
    for (notebook, at) in db.study_times()? {
        let (last, days) = studied
            .entry(name(&notebook))
            .or_insert_with(|| (at, BTreeSet::new()));
        *last = (*last).max(at);
        days.insert(at.with_timezone(tz).date_naive());
    }
    // There is nothing to look at again in those.
    let empty = db.empty_notebooks()?;
    let mut items: Vec<Item> = studied
        .into_iter()
        .filter(|(notebook, _)| !empty.contains(notebook))
        .filter_map(|(notebook, (last, days))| {
            let area = area_of.get(notebook.as_str())?.to_string();
            let emphasis = chosen.get(&key(&area)).copied().unwrap_or_default();
            let confidence = sure(&notebook);
            let days_ago = days_since(last).max(0);
            // Once the exam is over, the notebook goes back to the usual waits.
            let until_exam = exams
                .get(&key(&area))
                .map(|d| (*d - today).num_days())
                .filter(|left| *left >= 0)
                .map(|left| left + days_ago);
            let wait = fitted_wait(plan.style, emphasis, days.len(), confidence, until_exam);
            Some(Item {
                emphasis,
                last_studied: last,
                days_ago,
                overdue: days_ago - wait,
                times: days.len(),
                weak_pages: weak
                    .iter()
                    .filter(|w| w.spot.notebook == notebook && !w.is_solid())
                    .count(),
                confidence,
                area,
                about: None,
                notebook,
            })
        })
        .collect();

    let mut by_area: HashMap<String, Vec<&Item>> = HashMap::new();
    for i in &items {
        by_area.entry(key(&i.area)).or_default().push(i);
    }
    let mut areas: Vec<AreaInfo> = courses
        .iter()
        .map(|c| {
            let mine = || by_area.get(&key(&c.course)).into_iter().flatten();
            let emphasis = chosen.get(&key(&c.course));
            let aside = plan.aside.iter().find(|a| key(&a.name) == key(&c.course));
            let aside = aside.filter(|_| emphasis.is_none());
            AreaInfo {
                name: c.course.clone(),
                chosen: emphasis.is_some(),
                emphasis: emphasis
                    .copied()
                    .or(aside.map(|a| a.emphasis))
                    .unwrap_or_default(),
                exam: exams
                    .get(&key(&c.course))
                    .copied()
                    .or(aside.and_then(|a| a.exam)),
                notebooks: mine().count(),
                days_ago: mine().map(|i| i.days_ago).min(),
                weak_pages: mine().map(|i| i.weak_pages).sum(),
                confidence: average(mine().filter_map(|i| i.confidence)),
            }
        })
        .collect();
    // Areas the user typed in before there were any notes for them.
    for a in &plan.areas {
        if !areas.iter().any(|x| key(&x.name) == key(&a.name)) {
            areas.push(AreaInfo {
                name: a.name.clone(),
                chosen: true,
                emphasis: a.emphasis,
                exam: a.exam,
                notebooks: 0,
                days_ago: None,
                weak_pages: 0,
                confidence: None,
            });
        }
    }

    items.retain(|i| wanted(&i.notebook));
    let step = |i: &Item| STEPS.iter().filter(|&&s| i.days_ago >= s).count();
    items.sort_by_cached_key(|i| {
        let first = Reverse((step(i), i.emphasis, i.days_ago));
        (first, in_order(&i.notebook))
    });
    weak.retain(|w| wanted(&w.spot.notebook));
    Ok(Overview {
        exams: exams::schedule(plan, &items, today, key),
        areas,
        items,
        weak_spots: weak,
        confidence: confidence(&recalls, &topics),
        topics,
    })
}

/// Look up what these are about. It reads every one of them, so only for a list someone will see.
pub fn say_about(db: &Db, items: &mut [Item]) -> Result<()> {
    let mut unclear = vec![];
    for i in items.iter_mut().filter(|i| says_nothing(&i.notebook)) {
        let first = db.read_pages(&i.notebook, 1, 1)?.into_iter().next();
        unclear.extend(first.map(|page| (i, page)));
    }
    // Someone with years of daily notes has more than a thousand.
    unclear
        .into_par_iter()
        .for_each(|(i, page)| i.about = about(&i.notebook, &page));
    Ok(())
}

/// What "Results" or "Definition" is about: the title of its page, or else of the notebook. It
/// reads those, so only for a list someone will see.
pub fn subject_of(db: &Db, t: &Topic) -> Result<Option<String>> {
    if !practise::is_general(&t.topic) {
        return Ok(None);
    }
    for page in [t.page.unwrap_or(1), 1] {
        let text = db.read_pages(&t.notebook, page, page)?.into_iter().next();
        let title = text.and_then(|p| practise::title_beside(&p.text, &t.topic));
        if title.is_some() {
            return Ok(title);
        }
    }
    Ok(None)
}

/// The same lecture can be there more than once, as "Lecture 5 (1)" or in another folder. It is
/// reviewed as one: this has the name that stands for each of the others. That's one in a wanted
/// area if there is one, of those the one with the most pages, and then the shortest name.
pub fn copies(db: &Db, wanted: impl Fn(&str) -> bool) -> Result<HashMap<String, String>> {
    let mut names = HashMap::new();
    for mut same in db.copies()? {
        same.sort_by_key(|(n, pages)| (!wanted(n), Reverse(*pages), n.chars().count(), n.clone()));
        let (kept, _) = same.remove(0);
        names.extend(same.into_iter().map(|(n, _)| (n, kept.clone())));
    }
    Ok(names)
}

/// Weak spots with the latest confidence for each page. The ones that are solid now come last.
pub fn weak_spots(
    db: &Db,
    recalls: &[Recall],
    min_revisions: i64,
    copies: &HashMap<String, String>,
) -> Result<Vec<Weak>> {
    let name = |notebook: &str| copies.get(notebook).map_or(notebook, |n| n).to_string();
    let mut scores: HashMap<(String, i64), Vec<(&str, i64)>> = HashMap::new();
    for r in recalls {
        if let Some(page) = r.page {
            let all = scores.entry((name(&r.notebook), page)).or_default();
            all.push((&r.topic, r.confidence));
        }
    }
    let mut out: Vec<Weak> = vec![];
    let mut seen = HashSet::new();
    for mut spot in db.weak_spots(min_revisions, 1000)? {
        spot.notebook = name(&spot.notebook);
        let place = (spot.notebook.clone(), spot.page);
        let confidence = scores.get(&place).and_then(|scores| {
            if spot.flagged && spot.image_path.is_none() {
                practise::sure_of_marked(&spot.notebook, &spot.text, scores)
            } else {
                scores.last().map(|(_, sure)| *sure)
            }
        });
        if seen.insert(place) {
            out.push(Weak { spot, confidence });
        }
    }
    out.sort_by_key(|w| w.is_solid());
    Ok(out)
}

fn average(values: impl Iterator<Item = i64>) -> Option<i64> {
    let (sum, n) = values.fold((0, 0), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| (sum + n / 2) / n)
}

/// One entry per topic, the last reviewed first.
fn topics(recalls: &[Recall], weak_pages: &HashSet<(String, i64)>) -> Vec<Topic> {
    let mut out: Vec<Topic> = vec![];
    for r in recalls {
        match out.iter_mut().find(|t| same_topic(t, r)) {
            Some(t) => {
                t.app = r.app.clone();
                t.at = r.at;
                t.confidence = r.confidence;
                t.note = r.note.clone();
                t.page = r.page.or(t.page);
                t.times += 1;
            }
            None => out.push(Topic {
                topic: r.topic.clone(),
                notebook: r.notebook.clone(),
                page: r.page,
                app: r.app.clone(),
                at: r.at,
                first: r.confidence,
                confidence: r.confidence,
                times: 1,
                note: r.note.clone(),
                shaky: false,
            }),
        }
    }
    for t in &mut out {
        t.shaky = t.first < SHAKY
            || t.page
                .is_some_and(|p| weak_pages.contains(&(t.notebook.clone(), p)));
    }
    out.sort_by_key(|t| Reverse(t.at));
    out
}

fn same_topic(t: &Topic, r: &Recall) -> bool {
    t.notebook == r.notebook && t.topic.to_lowercase() == r.topic.to_lowercase()
}

fn confidence(recalls: &[Recall], topics: &[Topic]) -> Confidence {
    let shaky: Vec<&Topic> = topics.iter().filter(|t| t.shaky).collect();
    let mut latest: HashMap<usize, i64> = HashMap::new();
    let mut history = vec![];
    for r in recalls {
        if let Some(i) = shaky.iter().position(|t| same_topic(t, r)) {
            latest.insert(i, r.confidence);
            history.extend(average(latest.values().copied()));
        }
    }
    Confidence {
        start: average(shaky.iter().map(|t| t.first)),
        now: average(shaky.iter().map(|t| t.confidence)),
        shaky: shaky.len(),
        solid: shaky.iter().filter(|t| t.confidence >= SOLID).count(),
        history: history.split_off(history.len().saturating_sub(24)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::PageInput;
    use crate::lessons;
    use chrono::Duration;

    fn add(db: &Db, notebook: &str, days_ago: i64) -> Result<()> {
        db.upsert_page(
            &PageInput {
                notebook,
                source_path: &format!("/n/{notebook}.pdf"),
                page: 1,
                text: "why??",
                image_path: None,
                flagged: true,
                handwritten: false,
                fingerprint: "",
            },
            Utc::now() - Duration::days(days_ago),
        )?;
        Ok(())
    }

    /// Versions before 0.9 took "Übungen" for a course.
    #[test]
    fn a_folder_that_was_chosen_stands_for_the_courses_around_it() -> Result<()> {
        let db = Db::open_in_memory()?;
        for name in [
            "Analysis/Übungen/Blatt 1",
            "Physik/Übungen/Blatt 1",
            "Latein/Caesar",
        ] {
            add(&db, name, 20)?;
        }
        let area = |name: &str, emphasis| Area {
            name: name.into(),
            emphasis,
            exam: None,
        };
        let courses = lessons::courses(&db, Utc::now().date_naive())?;
        let areas = |chosen: Vec<Area>| -> Result<Vec<Area>> {
            let plan = Plan {
                areas: chosen,
                ..Default::default()
            };
            let mut now = plan_now(&db, &plan, &courses)?.areas;
            now.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(now)
        };
        use Emphasis::{Light, Most};
        assert_eq!(
            areas(vec![area("Übungen", Most), area("Physik", Light)])?,
            [area("Analysis", Most), area("Physik", Light)]
        );
        assert_eq!(areas(vec![area("Klausuren", Most)])?.len(), 1);
        Ok(())
    }

    #[test]
    fn results_say_what_they_are_about() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (page, text) in [
            (1, "Titration of acids\nSlowly"),
            (2, "Results\nIt was 0.1 M"),
        ] {
            db.upsert_page(
                &PageInput {
                    notebook: "Lab 3",
                    source_path: "/n/Lab 3.pdf",
                    page,
                    text,
                    image_path: None,
                    flagged: false,
                    handwritten: false,
                    fingerprint: "",
                },
                Utc::now(),
            )?;
        }
        let about = |topic: &str, page| {
            let recall = Recall {
                at: Utc::now(),
                app: "eru".into(),
                notebook: "Lab 3".into(),
                page,
                topic: topic.into(),
                confidence: 15,
                note: String::new(),
            };
            subject_of(&db, &topics(&[recall], &HashSet::new())[0])
        };
        let wanted = Some("Titration of acids".to_string());
        for page in [None, Some(1), Some(2)] {
            assert_eq!(about("Results", page)?, wanted, "{page:?}");
        }
        assert_eq!(about("Results, page 2", Some(2))?, wanted);
        assert_eq!(about("Burette", None)?, None);
        Ok(())
    }

    /// Exported again after the next class, next to the file from before.
    #[test]
    fn a_lecture_that_grew_is_reviewed_once() -> Result<()> {
        let same = |all: &[(&str, &[&str])]| -> Result<Vec<(String, String)>> {
            let db = Db::open_in_memory()?;
            for (notebook, pages) in all {
                for (page, text) in (1..).zip(*pages) {
                    db.upsert_page(
                        &PageInput {
                            notebook,
                            source_path: notebook,
                            page,
                            text,
                            image_path: None,
                            flagged: false,
                            handwritten: false,
                            fingerprint: "",
                        },
                        Utc::now(),
                    )?;
                }
            }
            let mut found: Vec<_> = copies(&db, |n| !n.starts_with("Old/"))?
                .into_iter()
                .collect();
            found.sort();
            Ok(found)
        };
        let pair = |a: &str, b: &str| vec![(a.to_string(), b.to_string())];
        let one = "Osmosis: water moves to where there is more salt";
        let two = "Diffusion: particles spread out until they are even";
        let three = "Active transport costs energy, and goes the other way";
        let more = "Active transport costs energy, and goes the other way. ATP pays for it";
        let four = "The sodium pump: three out, two in, for each ATP it uses";

        let new = ("Bio/Lecture 5 (1)", &[one, two, three, four][..]);
        let grew = |old: &str, pages: &[&str]| same(&[(old, pages), new]);
        let as_new = pair("Bio/Lecture 5", "Bio/Lecture 5 (1)");
        assert_eq!(grew("Bio/Lecture 5", &[one, two, three])?, as_new);
        assert_eq!(grew("Bio/Lecture 5", &[one, two])?, as_new);
        // More was written on the page that was the last one.
        let longer = ("Bio/lecture 5 copy 2", &[one, two, more, four][..]);
        assert_eq!(
            same(&[("Bio/Lecture 5", &[one, two, three]), longer])?,
            pair("Bio/Lecture 5", "Bio/lecture 5 copy 2")
        );
        // The one in a course the student chose stands for it, even if it's shorter.
        assert_eq!(
            same(&[
                ("Old/Lecture 5", &[one, two, three, four]),
                ("Bio/Lecture 5", &[one, two, three]),
            ])?,
            pair("Old/Lecture 5", "Bio/Lecture 5")
        );

        // Another title, such as all lectures in one file.
        assert!(grew("Bio/Lecture 6", &[one, two, three])?.is_empty());
        // Only the start is the same.
        assert!(grew("Bio/Lecture 5", &[one, two, more, one])?.is_empty());
        assert!(grew("Bio/Lecture 5", &[one])?.is_empty());
        assert!(grew("Bio/Lecture 5", &["Week 1", two])?.is_empty());
        assert!(grew("Bio/Lecture 5", &[one, three, four])?.is_empty());
        Ok(())
    }

    #[test]
    fn a_lecture_that_is_there_twice_is_reviewed_once() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (notebook, days) in [
            ("Biology 12/Lecture 5 (1)", 20),
            ("Biology 12/Lecture 5", 30),
            ("Old/Lecture 5", 40),
        ] {
            db.upsert_page(
                &PageInput {
                    notebook,
                    source_path: notebook,
                    page: 1,
                    text: "Osmosis: water moves to where the salt is, but why??",
                    image_path: None,
                    flagged: true,
                    handwritten: false,
                    fingerprint: "",
                },
                Utc::now() - Duration::days(days),
            )?;
        }
        let names = |o: &Overview| -> Vec<String> {
            let weak = o.weak_spots.iter().map(|w| w.spot.notebook.clone());
            o.items
                .iter()
                .map(|i| i.notebook.clone())
                .chain(weak)
                .collect()
        };
        let all = look(&db, &Plan::default())?;
        assert_eq!(names(&all), ["Old/Lecture 5", "Old/Lecture 5"]);
        assert_eq!((all.items[0].days_ago, all.items[0].times), (20, 3));
        // Of the course the student chose, not of another one.
        let plan = Plan {
            areas: vec![area("Biology 12", Emphasis::Most)],
            ..Plan::default()
        };
        let chosen = look(&db, &plan)?;
        assert_eq!(names(&chosen), ["Biology 12/Lecture 5"; 2]);
        // Going over one of them counts for all.
        db.save_recall(&Recall {
            at: Utc::now(),
            app: "Claude Desktop".into(),
            notebook: "Old/Lecture 5".into(),
            page: Some(1),
            topic: "Osmosis".into(),
            confidence: 90,
            note: String::new(),
        })?;
        assert_eq!(look(&db, &plan)?.items[0].confidence, Some(90));
        assert!(look(&db, &plan)?.weak_spots[0].is_solid());
        Ok(())
    }

    #[test]
    fn lectures_of_the_same_day_are_due_in_order() -> Result<()> {
        let db = Db::open_in_memory()?;
        for notebook in ["Bio/Lecture 10", "Bio/Lecture 2", "Bio/Lecture 1"] {
            add(&db, notebook, 20)?;
        }
        let review = look(&db, &Plan::default())?;
        let due: Vec<&str> = review.due().iter().map(|i| &*i.notebook).collect();
        assert_eq!(due, ["Bio/Lecture 1", "Bio/Lecture 2", "Bio/Lecture 10"]);
        Ok(())
    }

    #[test]
    fn a_note_with_only_a_title_is_not_due() -> Result<()> {
        let db = Db::open_in_memory()?;
        let write = |notebook: &str, text: &str, handwritten: bool| {
            db.upsert_page(
                &PageInput {
                    notebook,
                    source_path: &format!("/n/{notebook}"),
                    page: 1,
                    text,
                    image_path: None,
                    flagged: false,
                    handwritten,
                    fingerprint: "",
                },
                Utc::now() - Duration::days(20),
            )
        };
        write(
            "Biology/Mitosis",
            "---\ntags: [cells]\n---\n# Mitosis\n",
            false,
        )?;
        write("Biology/Meiosis", "# Meiosis\nfour cells", false)?;
        write("Biology/Not read yet", "", true)?;
        let all = look(&db, &Plan::default())?;
        let mut due: Vec<_> = all.due().iter().map(|i| i.notebook.clone()).collect();
        due.sort();
        assert_eq!(due, ["Biology/Meiosis", "Biology/Not read yet"]);
        Ok(())
    }

    fn look(db: &Db, plan: &Plan) -> Result<Overview> {
        let now = Utc::now();
        let courses = lessons::courses(db, now.date_naive())?;
        overview(db, plan, &courses, now, &Utc)
    }

    fn area(name: &str, emphasis: Emphasis) -> Area {
        Area {
            name: name.into(),
            emphasis,
            exam: None,
        }
    }

    fn recall(db: &Db, topic: &str, confidence: i64) -> Result<()> {
        db.save_recall(&Recall {
            at: Utc::now(),
            app: "Claude Desktop".into(),
            notebook: "CS/Heaps".into(),
            page: Some(1),
            topic: topic.into(),
            confidence,
            note: String::new(),
        })
    }

    #[test]
    fn knowing_another_part_of_a_note_leaves_the_weak_spot() -> Result<()> {
        let db = Db::open_in_memory()?;
        let text = "# Heaps\n\n## Insert\nWhy bubble up??\n\n## Build\nIn linear time, ok??\n\n\
            ## Uses\nPriority queues\n";
        db.upsert_page(
            &PageInput {
                notebook: "CS/Heaps",
                source_path: "/n/CS/Heaps.md",
                page: 1,
                text,
                image_path: None,
                flagged: true,
                handwritten: false,
                fingerprint: "",
            },
            Utc::now(),
        )?;
        let sure =
            || -> Result<Option<i64>> { Ok(look(&db, &Plan::default())?.weak_spots[0].confidence) };
        recall(&db, "Uses", 90)?;
        assert_eq!(sure()?, None);
        recall(&db, "Insert", 15)?;
        recall(&db, "Uses", 90)?;
        assert_eq!(sure()?, Some(15));
        recall(&db, "insert", 90)?;
        assert_eq!(sure()?, None);
        recall(&db, "Build", 90)?;
        assert_eq!(sure()?, Some(90));
        // An AI app went over all of it, and names it in its own way.
        recall(&db, "Binary heaps", 40)?;
        assert_eq!(sure()?, Some(40));
        recall(&db, "Build", 90)?;
        assert_eq!(sure()?, Some(40));
        Ok(())
    }

    #[test]
    fn waits_follow_the_plan() {
        use Emphasis::*;
        assert_eq!(wait(Style::Steady, Normal, 1, None), 1);
        assert_eq!(wait(Style::Steady, Normal, 3, None), 7);
        assert_eq!(wait(Style::Steady, Most, 3, None), 5);
        assert_eq!(wait(Style::Steady, Light, 3, None), 10);
        assert_eq!(wait(Style::Steady, Normal, 3, Some(40)), 4);
        assert_eq!(wait(Style::Steady, Normal, 99, Some(90)), 60);
        assert_eq!(wait(Style::Weekly, Normal, 1, None), 7);
        assert_eq!(wait(Style::Exam, Normal, 9, None), 14);
    }

    #[test]
    fn a_list_of_tasks_is_not_suggested() -> Result<()> {
        let db = Db::open_in_memory()?;
        let add = |notebook: &str, end: &str, text: &str| {
            db.upsert_page(
                &PageInput {
                    notebook,
                    source_path: &format!("/n/{notebook}.{end}"),
                    page: 1,
                    text,
                    image_path: None,
                    flagged: false,
                    handwritten: false,
                    fingerprint: "",
                },
                Utc::now() - Duration::days(9),
            )
        };
        let tasks = "---\ntags: daily\n---\n# Thursday\n\n- [ ] email Sam\n- [x] laundry\n";
        add("Bio/Thursday", "md", tasks)?;
        add(
            "Bio/Mitosis",
            "md",
            "- [ ] email Sam\n\nChromosomes condense.",
        )?;
        add("CS/Heaps", "md", tasks)?;
        add("Bio/Worksheet", "pdf", "- [ ] cell wall\n- [ ] nucleus\n")?;
        let template = "# {{title}}\n\n## Summary\nWrite two sentences.\n";
        add("Bio/Lecture template", "md", template)?;
        recall(&db, "Tasks", 40)?;
        let o = look(&db, &Plan::default())?;
        let mut found: Vec<&str> = o.due().iter().map(|i| i.notebook.as_str()).collect();
        found.sort();
        assert_eq!(found, ["Bio/Mitosis", "Bio/Worksheet", "CS/Heaps"]);
        Ok(())
    }

    #[test]
    fn reviewing_makes_the_wait_longer() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, "CS/Heaps", 5)?;
        let plan = Plan::default();
        let o = look(&db, &plan)?;
        assert_eq!((o.due()[0].times, o.due()[0].overdue), (1, 4));
        db.mark_reviewed("CS/Heaps", Utc::now() - Duration::days(2))?;
        // Studied on two days now, so the wait is 3 days and only 2 have passed.
        assert!(look(&db, &plan)?.due().is_empty());
        db.mark_reviewed("No such notebook", Utc::now())?;
        assert_eq!(db.study_times()?.len(), 2);
        Ok(())
    }

    #[test]
    fn an_exam_brings_its_notebooks_back_in_time() -> Result<()> {
        let db = Db::open_in_memory()?;
        for days_ago in [40, 30, 20, 9] {
            add(&db, "CS/Heaps", days_ago)?;
            db.mark_reviewed("CS/Heaps", Utc::now() - Duration::days(days_ago))?;
        }
        let mut plan = Plan {
            areas: vec![area("cs", Emphasis::Normal)],
            ..Plan::default()
        };
        assert_eq!(look(&db, &plan)?.items[0].overdue, 9 - 14);
        plan.areas[0].exam = Some(Utc::now().date_naive() + Duration::days(6));
        let o = look(&db, &plan)?;
        assert_eq!(o.items[0].overdue, 9 - 5);
        assert_eq!(
            (o.exams.exams[0].days_left, o.areas[0].exam),
            (6, plan.areas[0].exam)
        );
        assert_eq!(o.exams.days[0].notebooks, ["CS/Heaps"]);
        // Afterwards nothing is left of it.
        plan.areas[0].exam = Some(Utc::now().date_naive() - Duration::days(1));
        let o = look(&db, &plan)?;
        assert_eq!((o.items[0].overdue, o.exams.days.len()), (9 - 14, 0));
        Ok(())
    }

    #[test]
    fn shows_only_chosen_areas_longest_ago_first() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (n, d) in [
            ("CS/Heaps", 8),
            ("CS/Tries", 200),
            ("Bio/Cells", 12),
            ("Art/Old", 40),
        ] {
            add(&db, n, d)?;
        }
        let names =
            |o: &Overview| -> Vec<String> { o.items.iter().map(|i| i.notebook.clone()).collect() };
        let all = look(&db, &Plan::default())?;
        assert_eq!(
            names(&all),
            ["CS/Tries", "Art/Old", "Bio/Cells", "CS/Heaps"]
        );
        assert_eq!(all.due().len(), 3, "200 days ago is a finished course");

        let plan = Plan {
            areas: vec![
                area("cs", Emphasis::Most),
                area("Bio", Emphasis::Normal),
                area("Latin", Emphasis::Normal),
            ],
            ..Default::default()
        };
        let o = look(&db, &plan)?;
        // 8 and 12 days are in the same step, so the course that matters most goes first.
        assert_eq!(names(&o), ["CS/Tries", "CS/Heaps", "Bio/Cells"]);
        assert_eq!(o.due().len(), 3);
        assert_eq!(o.weak_spots.len(), 3);
        let latin = o.areas.iter().find(|a| a.name == "Latin").unwrap();
        assert!(latin.chosen && latin.notebooks == 0 && latin.days_ago.is_none());
        assert!(o.areas.iter().any(|a| a.name == "Art" && !a.chosen));
        Ok(())
    }

    #[test]
    fn a_notebook_split_over_two_courses_counts_for_the_chosen_one() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, "CS/Heaps", 5)?;
        for (course, title) in [("Exam", "Heaps 1"), ("Theory", "Heaps 2")] {
            db.save_lesson(&crate::db::SavedLesson {
                course: course.into(),
                title: title.into(),
                notebook: Some("CS/Heaps".into()),
                status: "learning".into(),
                ..Default::default()
            })?;
        }
        for name in ["Exam", "Theory"] {
            let plan = Plan {
                areas: vec![area(name, Emphasis::Normal)],
                ..Default::default()
            };
            let o = look(&db, &plan)?;
            assert_eq!((o.items.len(), o.weak_spots.len()), (1, 1), "{name}");
        }
        Ok(())
    }

    #[test]
    fn confidence_follows_what_the_user_was_shaky_on() -> Result<()> {
        let db = Db::open_in_memory()?;
        add(&db, "CS/Heaps", 1)?;
        assert!(look(&db, &Plan::default())?.confidence.now.is_none());
        recall(&db, "Sift down", 40)?;
        assert_eq!(look(&db, &Plan::default())?.weak_counts(), (1, 0));
        recall(&db, "Building a heap", 60)?;
        recall(&db, "sift down", 90)?;
        let o = look(&db, &Plan::default())?;
        assert_eq!((o.confidence.start, o.confidence.now), (Some(50), Some(75)));
        assert_eq!((o.confidence.shaky, o.confidence.solid), (2, 1));
        assert_eq!(o.confidence.history, [40, 50, 75]);
        assert_eq!(o.topics[0].times, 2);
        // The page's latest score is solid, so it isn't a weak spot anymore.
        assert_eq!(o.weak_counts(), (0, 0));
        Ok(())
    }
}
