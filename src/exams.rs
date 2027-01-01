//! Exams with a date: which notebooks to go over on which day, so that each one is seen again
//! before its exam. Also as a file for a calendar app.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;

use crate::config::{Plan, Style};
use crate::lessons::{in_order, name_with, without_id};
use crate::review::{Item, SHAKY, fitted_wait};

/// More notebooks than this in a day is a plan nobody keeps.
const MOST_A_DAY: usize = 5;
/// Exams further away than this are shown, but not planned yet.
const FURTHEST: i64 = 366;

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Schedule {
    /// Exams that haven't been yet, the next one first.
    pub exams: Vec<Exam>,
    /// Only the days that have something to do.
    pub days: Vec<Day>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Exam {
    pub area: String,
    pub date: NaiveDate,
    pub days_left: i64,
    /// Notebooks that should be seen again before the exam, but don't fit any more.
    pub too_many: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Day {
    pub date: NaiveDate,
    pub notebooks: Vec<String>,
}

/// A notebook on its way to an exam.
struct Road<'a> {
    item: &'a Item,
    exam: NaiveDate,
    due: NaiveDate,
    looks: usize,
    /// Where it is in the notes.
    place: usize,
}

/// Spread the notebooks of each exam over the days that are left. `key` makes names comparable.
pub fn schedule(
    plan: &Plan,
    items: &[Item],
    today: NaiveDate,
    key: impl Fn(&str) -> String,
) -> Schedule {
    let mut exams: Vec<Exam> = plan
        .areas
        .iter()
        .filter_map(|a| {
            let date = a.exam.filter(|d| *d >= today)?;
            Some(Exam {
                area: a.name.clone(),
                date,
                days_left: (date - today).num_days(),
                too_many: 0,
            })
        })
        .collect();
    exams.sort_by(|a, b| (a.date, &a.area).cmp(&(b.date, &b.area)));
    let dates: HashMap<String, NaiveDate> = exams
        .iter()
        .filter(|e| e.days_left <= FURTHEST)
        .map(|e| (key(&e.area), e.date))
        .collect();
    let mut sorted: Vec<&Item> = items.iter().collect();
    sorted.sort_by_cached_key(|i| in_order(&i.notebook));
    let mut roads: Vec<Road> = sorted
        .into_iter()
        .enumerate()
        .filter_map(|(place, item)| {
            Some(Road {
                item,
                exam: *dates.get(&key(&item.area))?,
                due: today - Duration::days(item.overdue),
                looks: 0,
                place,
            })
        })
        .collect();

    let a_day = a_day(&roads, today);
    let last = roads.iter().map(|r| r.exam).max().unwrap_or(today);
    let mut days = vec![];
    for day in today.iter_days().take_while(|d| *d < last) {
        // What was studied today already is part of today's share.
        let done = if day == today {
            roads.iter().filter(|r| r.item.days_ago == 0).count()
        } else {
            0
        };
        let mut now: Vec<&mut Road> = roads
            .iter_mut()
            .filter(|r| r.due <= day && day < r.exam)
            .collect();
        now.sort_by(|a, b| order(a).cmp(&order(b)));
        // Two exams on one day take turns, or the second one would get what little is left.
        let mut turns: BTreeMap<_, usize> = BTreeMap::new();
        let mut now: Vec<_> = now
            .into_iter()
            .map(|r| {
                let group = (r.looks, r.exam, Reverse(r.item.emphasis));
                let turn = turns.entry((group, key(&r.item.area))).or_default();
                *turn += 1;
                ((group, *turn), r)
            })
            .collect();
        now.sort_by_key(|(place, _)| *place);
        // The day before an exam, half of the day is for what was seen for it already. New
        // notebooks for a later exam would take all of it.
        let half = a_day.div_ceil(2);
        let is_last = |r: &Road| r.exam - day == Duration::days(1);
        let (mut first, later): (Vec<_>, Vec<_>) = now.into_iter().partition(|(_, r)| is_last(r));
        // What wasn't seen yet still goes first: these are in order.
        let new = first.iter().filter(|(_, r)| r.looks == 0).count();
        let over = first.split_off(first.len().min(new.max(half)));
        let now = first.into_iter().chain(later).chain(over);
        let mut now: Vec<&mut Road> = now.map(|(_, r)| r).collect();
        now.truncate(a_day.saturating_sub(done));
        if now.is_empty() {
            continue;
        }
        for r in &mut now {
            r.looks += 1;
            r.due = day + Duration::days(next_wait(plan.style, r, day));
        }
        days.push(Day {
            date: day,
            notebooks: now.iter().map(|r| r.item.notebook.clone()).collect(),
        });
    }
    for e in &mut exams {
        e.too_many = roads
            .iter()
            .filter(|r| key(&r.item.area) == key(&e.area))
            .filter(|r| e.days_left > 0 && r.looks == 0 && r.due < r.exam)
            .count();
    }
    Schedule { exams, days }
}

fn next_wait(style: Style, r: &Road, day: NaiveDate) -> i64 {
    let i = r.item;
    fitted_wait(
        style,
        i.emphasis,
        i.times + r.looks,
        i.confidence,
        Some((r.exam - day).num_days()),
    )
}

/// What comes first on a day: notebooks that aren't in the plan yet, the next exam, what matters
/// most, what has waited longest, and what the student was shaky on.
fn order<'a>(r: &Road<'a>) -> impl Ord + use<'a> {
    (
        r.looks,
        r.exam,
        Reverse(r.item.emphasis),
        r.due,
        r.item.confidence.is_none_or(|c| c >= SHAKY),
        r.place,
    )
}

/// How many notebooks a day, so that every one is seen once in the first two thirds of the time.
/// The rest is for seeing them again.
fn a_day(roads: &[Road], today: NaiveDate) -> usize {
    roads
        .iter()
        .map(|r| {
            let days = ((r.exam - today).num_days().max(1) as usize * 2).div_ceil(3);
            let before = roads.iter().filter(|o| o.exam <= r.exam).count();
            before.div_ceil(days)
        })
        .max()
        .unwrap_or(0)
        .min(MOST_A_DAY)
}

/// The plan as an iCalendar file: whole days, so it never says at what time to study. `items` say what
/// notebooks are about whose names don't.
/// `apart` tells notebooks with the same name apart.
pub fn calendar(
    s: &Schedule,
    items: &[Item],
    apart: &HashMap<&str, String>,
    now: DateTime<Utc>,
) -> String {
    let abouts = items
        .iter()
        .filter_map(|i| Some((&*i.notebook, i.about.as_deref()?)));
    let abouts: HashMap<&str, &str> = abouts.collect();
    let mut out = String::new();
    for l in [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//eru//study plan//EN",
    ] {
        line(&mut out, l);
    }
    // The same day keeps the same id, so that a newer plan replaces it.
    let mut event = |id: String, date: NaiveDate, title: String, about: String| {
        line(&mut out, "BEGIN:VEVENT");
        line(&mut out, &format!("UID:{id}@eru"));
        line(
            &mut out,
            &format!("DTSTAMP:{}", now.format("%Y%m%dT%H%M%SZ")),
        );
        line(
            &mut out,
            &format!("DTSTART;VALUE=DATE:{}", date.format("%Y%m%d")),
        );
        let next = date + Duration::days(1);
        line(
            &mut out,
            &format!("DTEND;VALUE=DATE:{}", next.format("%Y%m%d")),
        );
        line(&mut out, &format!("SUMMARY:{}", escaped(&title)));
        if !about.is_empty() {
            line(&mut out, &format!("DESCRIPTION:{}", escaped(&about)));
        }
        line(&mut out, "TRANSP:TRANSPARENT");
        line(&mut out, "END:VEVENT");
    };
    for e in &s.exams {
        let id: String = e.area.bytes().map(|b| format!("{b:02x}")).collect();
        event(
            format!("exam-{id}"),
            e.date,
            format!("Exam: {}", without_id(&e.area)),
            String::new(),
        );
    }
    for d in &s.days {
        let short = |n: &String| {
            let place = apart.get(n.as_str()).map(String::as_str);
            name_with(n, &[place, abouts.get(n.as_str()).copied()])
        };
        let whole = |n: &String| n.split('/').map(without_id).collect::<Vec<_>>().join("/");
        let names: Vec<String> = d.notebooks.iter().map(short).collect();
        let places: Vec<String> = d.notebooks.iter().map(whole).collect();
        event(
            format!("review-{}", d.date.format("%Y%m%d")),
            d.date,
            format!("Go over {}", names.join(", ")),
            places.join("\n"),
        );
    }
    line(&mut out, "END:VCALENDAR");
    out
}

fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\r', "")
        .replace('\n', "\\n")
}

/// Calendar files allow 75 bytes on a line. Longer ones go on behind a space.
fn line(out: &mut String, text: &str) {
    let mut used = 0;
    for c in text.chars() {
        if used + c.len_utf8() > 74 {
            out.push_str("\r\n ");
            used = 0;
        }
        out.push(c);
        used += c.len_utf8();
    }
    out.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Area, Emphasis};

    fn day(n: i64) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 4, 1).unwrap() + Duration::days(n)
    }

    /// Notebooks that were last opened so many days ago, and are due since yesterday.
    fn notebooks(area: &str, n: usize, days_ago: i64) -> Vec<Item> {
        (0..n)
            .map(|i| Item {
                notebook: format!("{area}/{i:02}"),
                about: None,
                area: area.into(),
                emphasis: Emphasis::Normal,
                last_studied: Utc::now(),
                days_ago,
                overdue: 1,
                times: 1,
                weak_pages: 0,
                confidence: None,
            })
            .collect()
    }

    #[test]
    fn two_exams_on_one_day_share_the_days_before() {
        let mut items = notebooks("History", 14, 20);
        items.extend(notebooks("Physics", 3, 2));
        let both = [("History", 2), ("Physics", 2)];
        let s = schedule(&plan(&both), &items, day(0), |n| n.into());
        let physics = |d: &Day| d.notebooks.iter().filter(|n| n.starts_with("Ph")).count();
        assert_eq!(s.days.iter().map(physics).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(s.days[0].notebooks[0], "History/00");
        let left: Vec<usize> = s.exams.iter().map(|e| e.too_many).collect();
        assert_eq!(left, [7, 0]);
    }

    fn plan(exams: &[(&str, i64)]) -> Plan {
        let area = |(name, date): &(&str, i64)| Area {
            name: name.to_string(),
            emphasis: Emphasis::Normal,
            exam: Some(day(*date)),
        };
        Plan {
            areas: exams.iter().map(area).collect(),
            ..Plan::default()
        }
    }

    fn make(exams: &[(&str, i64)], items: &[Item]) -> Schedule {
        schedule(&plan(exams), items, day(0), |s| s.to_lowercase())
    }

    fn times(s: &Schedule, notebook: &str) -> usize {
        let has = |d: &&Day| d.notebooks.iter().any(|n| n == notebook);
        s.days.iter().filter(has).count()
    }

    #[test]
    fn an_exam_tomorrow_leaves_only_today() {
        let s = make(&[("Bio", 1)], &notebooks("Bio", 3, 9));
        assert_eq!((s.days.len(), s.days[0].date), (1, day(0)));
        assert_eq!((s.days[0].notebooks.len(), s.exams[0].too_many), (3, 0));
        // More than a day can hold: say how many are left out.
        let s = make(&[("Bio", 1)], &notebooks("Bio", 8, 9));
        assert_eq!((s.days[0].notebooks.len(), s.exams[0].too_many), (5, 3));
    }

    #[test]
    fn a_month_is_enough_to_see_everything_twice() {
        let items = notebooks("Bio", 12, 9);
        let s = make(&[("bio", 30)], &items);
        assert_eq!(s.exams[0].too_many, 0);
        assert!(items.iter().all(|i| times(&s, &i.notebook) >= 2), "{s:?}");
        assert!(
            s.days
                .iter()
                .all(|d| d.notebooks.len() == 1 && d.date < day(30))
        );
        // Every one is seen once before any is seen again.
        let first: Vec<_> = s.days[..12].iter().map(|d| &d.notebooks[0]).collect();
        assert!(items.iter().all(|i| first.contains(&&i.notebook)));
    }

    #[test]
    fn two_exams_on_a_day_share_the_time() {
        let mut items = notebooks("Bio", 4, 9);
        items.extend(notebooks("Maths", 4, 9));
        let s = make(&[("Maths", 6), ("Bio", 6)], &items);
        assert!(items.iter().all(|i| times(&s, &i.notebook) >= 1), "{s:?}");
        assert!(s.days.iter().all(|d| d.notebooks.len() <= 2));
    }

    #[test]
    fn the_day_before_an_exam_is_for_that_exam() {
        let mut items = notebooks("Bio", 3, 9);
        items.extend(notebooks("Maths", 40, 9));
        let s = make(&[("Bio", 5), ("Maths", 12)], &items);
        let before = s.days.iter().find(|d| d.date == day(4)).unwrap();
        assert_eq!(
            before.notebooks[..3],
            ["Bio/00", "Bio/01", "Bio/02"].map(String::from)
        );
        // The other exam keeps the rest of it.
        assert_eq!(before.notebooks.len(), 5);
        assert!(before.notebooks[3].starts_with("Maths"));
    }

    #[test]
    fn exams_that_are_over_or_far_away_plan_nothing() {
        let items = notebooks("Bio", 2, 9);
        assert_eq!(make(&[("Bio", -1)], &items), Schedule::default());
        let s = make(&[("Bio", 0)], &items);
        assert_eq!(
            (s.exams[0].days_left, s.exams[0].too_many, s.days.len()),
            (0, 0, 0)
        );
        let s = make(&[("Bio", 99_999)], &items);
        assert_eq!(
            (s.exams.len(), s.days.len(), s.exams[0].too_many),
            (1, 0, 0)
        );
    }

    #[test]
    fn what_was_studied_today_is_part_of_todays_share() {
        let mut items = notebooks("Bio", 6, 9);
        assert_eq!(make(&[("Bio", 9)], &items).days[0].date, day(0));
        (items[0].days_ago, items[0].overdue) = (0, -1);
        assert_eq!(make(&[("Bio", 9)], &items).days[0].date, day(1));
    }

    #[test]
    fn the_calendar_follows_the_format() {
        let mut items = notebooks("Bio", 1, 9);
        items[0].notebook = format!("Bio/Cells, tissues; {}", "ü".repeat(60));
        let ics = calendar(
            &make(&[("Bio", 2)], &items),
            &items,
            &HashMap::new(),
            Utc::now(),
        );
        assert!(ics.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"));
        assert!(ics.ends_with("END:VEVENT\r\nEND:VCALENDAR\r\n"));
        assert!(
            ics.split("\r\n")
                .all(|l| l.len() <= 75 && !l.contains('\n'))
        );
        let whole = ics.replace("\r\n ", "");
        assert!(whole.contains("SUMMARY:Go over Cells\\, tissues\\; ü"));
        assert!(whole.contains("SUMMARY:Exam: Bio\r\n"));
        assert!(whole.contains("DTSTART;VALUE=DATE:20270403\r\nDTEND;VALUE=DATE:20270404"));
    }

    #[test]
    fn the_numbers_of_notion_stay_out_of_the_calendar() {
        let id = "0123456789abcdef".repeat(2);
        let mut items = notebooks("Bio", 1, 9);
        items[0].notebook = format!("Bio {id}/Cells {id}/Energy {id}");
        let ics = calendar(
            &make(&[("Bio", 2)], &items),
            &items,
            &HashMap::new(),
            Utc::now(),
        );
        let whole = ics.replace("\r\n ", "");
        assert!(whole.contains("SUMMARY:Go over Energy\r\nDESCRIPTION:Bio/Cells/Energy\r\n"));
    }

    #[test]
    fn the_calendar_says_what_a_daily_note_is_about() {
        let mut items = notebooks("Daily", 1, 9);
        items[0].notebook = "Daily/2026-12-07".into();
        items[0].about = Some("Biology, History".into());
        let ics = calendar(
            &make(&[("Daily", 2)], &items),
            &items,
            &HashMap::new(),
            Utc::now(),
        );
        let whole = ics.replace("\r\n ", "");
        assert!(whole.contains("SUMMARY:Go over 2026-12-07 (Biology\\, History)\r\n"));
    }

    #[test]
    fn the_calendar_tells_notebooks_with_one_name_apart() {
        let mut items = notebooks("Bio", 2, 9);
        for (item, year) in items.iter_mut().zip(["Year 12", "Year 13"]) {
            item.notebook = format!("Bio/{year}/Cells");
        }
        let names: Vec<String> = items.iter().map(|i| i.notebook.clone()).collect();
        let apart = crate::lessons::apart(&names);
        let ics = calendar(&make(&[("Bio", 2)], &items), &items, &apart, Utc::now());
        let whole = ics.replace("\r\n ", "");
        for year in ["Year 12", "Year 13"] {
            assert!(whole.contains(&format!("Cells ({year})")), "{whole}");
        }
    }
}
