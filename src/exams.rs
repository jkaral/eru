//! Exams with a date: which notebooks to go over on which day, so that each one is seen again
//! before its exam. Also as a file for a calendar app.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, VecDeque};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;

use crate::config::{Emphasis, Plan, Style};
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
    seen: NaiveDate,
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
                seen: today - Duration::days(item.days_ago),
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
        now.sort_by(|a, b| order(a, day).cmp(&order(b, day)));
        // Two exams on one day take turns, or the second one would get what little is left.
        let mut turns: HashMap<String, usize> = HashMap::new();
        let mut by_exam: BTreeMap<NaiveDate, Vec<(usize, &mut Road)>> = BTreeMap::new();
        for r in now {
            let turn = turns.entry(key(&r.item.area)).or_default();
            *turn += 1;
            by_exam.entry(r.exam).or_default().push((*turn, r));
        }
        let mut waiting: Vec<VecDeque<&mut Road>> = by_exam
            .into_values()
            .map(|mut of| {
                of.sort_by_key(|(turn, r)| (lately(r, day), *turn));
                of.into_iter().map(|(_, r)| r).collect()
            })
            .collect();
        let mut now: Vec<&mut Road> = vec![];
        while let Some(next) = waiting
            .iter_mut()
            .filter(|of| !of.is_empty())
            .min_by_key(|of| order(of[0], day))
        {
            now.extend(next.pop_front());
        }
        // The day before an exam, half of the day is for what was seen for it already. Notebooks
        // for a later exam would take all of it.
        let half = a_day.div_ceil(2);
        let is_last = |r: &Road| r.exam - day == Duration::days(1);
        let (mut first, later): (Vec<_>, Vec<_>) = now.into_iter().partition(|r| is_last(r));
        // Unless more than that wasn't seen for a while.
        let new = first.iter().filter(|r| !lately(r, day)).count();
        let over = first.split_off(first.len().min(half.max(new)));
        first.extend(later);
        let mut now = first;
        now.extend(over);
        now.truncate(a_day.saturating_sub(done));
        if now.is_empty() {
            continue;
        }
        for r in &mut now {
            r.looks += 1;
            r.seen = day;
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

/// Was it seen yesterday, or so lately that more time is left than has passed since?
fn lately(r: &Road, day: NaiveDate) -> bool {
    let ago = day - r.seen;
    ago <= Duration::days(1) || ago < r.exam - day
}

/// What comes first on a day. A notebook presses more the longer ago it was seen, and the less time
/// is left: the share of the way from that day to the exam that is over. So everything is seen once
/// before the next exam gets a third look, also when somebody opens the plan anew every day.
fn order<'a>(r: &Road<'a>, day: NaiveDate) -> impl Ord + use<'a> {
    let (ago, left) = ((day - r.seen).num_days(), (r.exam - day).num_days());
    let shaky = r.item.confidence.is_some_and(|c| c < SHAKY);
    // The same weights as in how long a notebook waits.
    let ago = match r.item.emphasis {
        Emphasis::Light => ago * 4,
        Emphasis::Normal => ago * 6,
        Emphasis::Most => ago * 9,
    } * if shaky { 2 } else { 1 };
    let over = ago * 10_000 / (ago + left * 6).max(1);
    (Reverse(over), r.exam, r.due, r.place)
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
    use crate::config::Area;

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

    /// Somebody who does every day what the plan of that day says, and nothing else: how many days
    /// before its exam each notebook was seen.
    fn followed(plan: &Plan, items: &[Item]) -> (Vec<(String, Vec<i64>)>, Vec<usize>) {
        let mut items = items.to_vec();
        let exam = |i: &Item| {
            let area = plan.areas.iter().find(|a| a.name == i.area).unwrap();
            (area.exam.unwrap() - day(0)).num_days()
        };
        let mut last: Vec<i64> = items.iter().map(|i| -i.days_ago).collect();
        let mut seen: Vec<_> = items.iter().map(|i| (i.notebook.clone(), vec![])).collect();
        let mut a_day = vec![];
        for today in 0..items.iter().map(exam).max().unwrap() {
            for (i, last) in items.iter_mut().zip(&last) {
                i.days_ago = today - last;
                let until = (exam(i) >= today).then(|| exam(i) - last);
                let wait = fitted_wait(plan.style, i.emphasis, i.times, i.confidence, until);
                i.overdue = i.days_ago - wait;
            }
            let s = schedule(plan, &items, day(today), |n| n.into());
            let now = s.days.iter().find(|d| d.date == day(today));
            a_day.push(now.map_or(0, |d| d.notebooks.len()));
            for n in now.iter().flat_map(|d| &d.notebooks) {
                let at = items.iter().position(|i| i.notebook == *n).unwrap();
                seen[at].1.push(exam(&items[at]) - today);
                (last[at], items[at].times) = (today, items[at].times + 1);
            }
        }
        (seen, a_day)
    }

    #[test]
    fn who_follows_the_plan_sees_every_notebook_before_its_exam() {
        // (course, days until its exam, notebooks, last opened so many days ago)
        let finals = [
            ("Maths", 12, 8, 10),
            ("History", 14, 6, 20),
            ("Bio", 15, 12, 5),
            ("Chemistry", 18, 7, 9),
            ("English", 20, 3, 30),
        ];
        let midterms = [("Maths", 7, 5, 3), ("Bio", 8, 5, 3), ("Law", 9, 5, 3)];
        for exams in [&finals[..], &midterms] {
            let plan = plan(&exams.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>());
            let items: Vec<Item> = exams
                .iter()
                .flat_map(|(area, _, n, ago)| notebooks(area, *n, *ago))
                .collect();
            let (seen, a_day) = followed(&plan, &items);
            assert!(a_day.iter().all(|n| *n <= MOST_A_DAY));
            for (notebook, before) in seen {
                // At the latest in the week before, and not only the first exam again and again.
                assert!(
                    before.last().is_some_and(|d| *d <= 7),
                    "{notebook}: {before:?}"
                );
                assert!(before.len() <= 4, "{notebook}: {before:?}");
            }
        }
    }
}
