//! Charts in slides and documents. The file keeps the numbers a chart was drawn from, so eru can
//! write them down as a table instead of only saying that there is a chart.

use std::collections::{BTreeMap, HashMap};

use chrono::{Days, NaiveDate};
use roxmltree::{Document, Node};

use super::{Link, Parts, child, inside, named, one_line, value};

/// Longer tables say little to someone who reads them, and fill the page with numbers.
const MOST_ROWS: usize = 30;
const MOST_SERIES: usize = 8;

/// What the charts of a part say, by the id of the link to each.
pub fn all(file: &mut Parts, links: &HashMap<String, Link>) -> HashMap<String, String> {
    let charts = links.iter().filter(|(_, l)| l.kind.starts_with("chart"));
    charts
        .filter_map(|(id, l)| Some((id.clone(), file.read(&l.to).ok()?)))
        .filter_map(|(id, xml)| Some((id, chart(&Document::parse(&xml).ok()?))))
        .collect()
}

struct Series {
    name: String,
    /// What each value is about, such as a year, and the values, by their place in the row.
    about: BTreeMap<usize, String>,
    values: BTreeMap<usize, String>,
}

fn chart(doc: &Document) -> String {
    let root = doc.root_element();
    let title = inside(root, "chart").and_then(|c| child(c, "title"));
    let title = title.map(words).unwrap_or_default();
    let axes = root.descendants().filter(|n| {
        let axis = ["catAx", "valAx", "dateAx", "serAx"];
        axis.iter().any(|name| named(n, name))
    });
    let axes: Vec<String> = axes
        .filter_map(|a| child(a, "title"))
        .map(words)
        .filter(|w| !w.is_empty())
        .collect();
    let mut head = match title.as_str() {
        "" => "[Chart]".to_string(),
        title => format!("[Chart: {title}]"),
    };
    if !axes.is_empty() {
        head += &format!(" ({})", axes.join(", "));
    }
    let series: Vec<Series> = root
        .descendants()
        .filter(|n| named(n, "ser"))
        .map(series)
        .filter(|s| !s.values.is_empty())
        .collect();
    match table(&series) {
        Some(table) => format!("{head}\n\n{table}\n"),
        None => {
            let names = series.iter().map(|s| s.name.as_str());
            let names: Vec<&str> = names.filter(|n| !n.is_empty()).collect();
            if names.is_empty() {
                head
            } else {
                format!("{head}: {}", names.join(", "))
            }
        }
    }
}

fn table(series: &[Series]) -> Option<String> {
    let first = series.first()?;
    let rows = first.values.len().max(first.about.len());
    let same = series.iter().all(|s| s.about == first.about);
    if !same || rows > MOST_ROWS || series.len() > MOST_SERIES {
        return None;
    }
    let cell = |text: &str| one_line(text).replace('|', "\\|");
    let line = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
    let names = series.iter().map(|s| cell(&s.name));
    let mut out = vec![
        line([String::new()].into_iter().chain(names).collect()),
        format!("|{}", " --- |".repeat(series.len() + 1)),
    ];
    let last = series.iter().filter_map(|s| s.values.keys().last()).max()?;
    for i in 0..=(*last).min(MOST_ROWS) {
        let at = |list: &BTreeMap<usize, String>| list.get(&i).map_or(String::new(), |v| cell(v));
        let values: Vec<String> = series.iter().map(|s| at(&s.values)).collect();
        if values.iter().any(|v| !v.is_empty()) {
            out.push(line([at(&first.about)].into_iter().chain(values).collect()));
        }
    }
    Some(out.join("\n"))
}

/// The words of a title: written in the chart, or taken from a cell.
fn words(node: Node) -> String {
    let pieces = |name: &str| -> String {
        let written = node.descendants().filter(|n| named(n, name));
        written.filter_map(|n| n.text()).collect()
    };
    // The newer kinds of charts have both, with the same words.
    let text = pieces("t");
    one_line(&if text.is_empty() { pieces("v") } else { text })
}

fn series(node: Node) -> Series {
    let list = |names: [&str; 2]| {
        let list = names.iter().find_map(|name| child(node, name));
        list.map(points).unwrap_or_default()
    };
    Series {
        name: child(node, "tx").map(words).unwrap_or_default(),
        about: list(["cat", "xVal"]),
        values: list(["val", "yVal"]),
    }
}

/// The values that Office saved with a chart, by their place.
fn points(list: Node) -> BTreeMap<usize, String> {
    let format = inside(list, "formatCode").and_then(|f| f.text());
    let is_date = format.is_some_and(|f| f.contains("yy") || f.contains("mmm"));
    // Categories can have groups above them. The first level is the one next to the chart.
    let level = inside(list, "lvl").unwrap_or(list);
    let points = level.descendants().filter(|n| named(n, "pt"));
    points
        .filter_map(|p| {
            let text = child(p, "v")?.text()?.trim();
            let day = is_date.then(|| day(text)).flatten();
            let text = day.unwrap_or_else(|| short_number(text));
            Some((value(p, "idx")?.parse().ok()?, text))
        })
        .collect()
}

/// Excel counts the days from the end of 1899.
fn day(number: &str) -> Option<String> {
    let days = number.parse::<f64>().ok()?;
    let start = NaiveDate::from_ymd_opt(1899, 12, 30)?;
    let day = start.checked_add_days(Days::new(days as u64))?;
    Some(day.format("%Y-%m-%d").to_string())
}

/// Computers write 0.3 as 0.30000000000000004.
fn short_number(text: &str) -> String {
    match text.parse::<f64>() {
        Ok(n) if text.len() > 8 && (0.01..1e12).contains(&n.abs()) => {
            let short = format!("{n:.3}");
            short.trim_end_matches('0').trim_end_matches('.').into()
        }
        _ => text.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(name: &str, format: &str, values: &[&str]) -> String {
        let points = values.iter().enumerate();
        let points = points.map(|(i, v)| format!(r#"<pt idx="{i}"><v>{v}</v></pt>"#));
        let points: String = points.collect();
        format!(
            "<{name}><f>Sheet1!A1</f><formatCode>{format}</formatCode><lvl>{points}</lvl></{name}>"
        )
    }

    fn draw(title: &str, series: &str) -> String {
        let xml = format!(
            "<chartSpace><chart><title><tx><rich><p><r><t>{title}</t></r></p></rich></tx></title>
             <plotArea><lineChart>{series}</lineChart>
             <valAx><title><tx><p><r><t>Percent</t></r></p></tx></title></valAx></plotArea></chart></chartSpace>"
        );
        chart(&Document::parse(&xml).unwrap())
    }

    #[test]
    fn a_chart_becomes_a_table() {
        let one = |name: &str, about: &[&str], format: &str, values: &[&str]| {
            [
                "<ser>".to_string(),
                list("tx", "", &[name]),
                list("cat", format, about),
                list("val", "General", values),
                "</ser>".into(),
            ]
            .concat()
        };
        let years = ["2019", "2020"];
        let both = one("Prices", &years, "", &["1.7", "0.30000000000000004"])
            + &one("Jobs | all", &years, "", &["5", "0.0000123"]);
        assert_eq!(
            draw("Canada", &both),
            "[Chart: Canada] (Percent)\n\n|  | Prices | Jobs \\| all |\n| --- | --- | --- |\n\
             | 2019 | 1.7 | 5 |\n| 2020 | 0.3 | 0.0000123 |\n"
        );
        let dates = one("Rain", &["43831"], "yyyy\\-mm\\-dd", &["4"]);
        assert!(draw("", &dates).starts_with("[Chart] (Percent)\n\n|  | Rain |"));
        assert!(draw("", &dates).contains("| 2020-01-01 | 4 |"));

        // Series about other things, and too many numbers, are named only.
        let other = one("A", &["x"], "", &["1"]) + &one("B", &["y"], "", &["2"]);
        assert_eq!(draw("Two", &other), "[Chart: Two] (Percent): A, B");
        let many: Vec<String> = (0..40).map(|n| n.to_string()).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let long = one("Pulse", &many, "", &many);
        assert_eq!(draw("Run", &long), "[Chart: Run] (Percent): Pulse");
        assert_eq!(draw("", ""), "[Chart] (Percent)");
        let newer = "<chartSpace><chart><title><tx><txData><v>Costs</v></txData></tx><txPr><p><r><t>Costs</t></r></p></txPr></title></chart></chartSpace>";
        assert_eq!(chart(&Document::parse(newer).unwrap()), "[Chart: Costs]");
    }
}
