//! What AI apps pass to a tool. Some models write numbers as text ("3" instead of 3), or a whole
//! list as text, and would get an error instead of the user's notes.

use serde_json::{Map, Value};

/// Turn text into what the tool asks for, where it is clear what was meant.
pub fn repair(schema: &Map<String, Value>, arguments: &mut Map<String, Value>) {
    fields(schema, schema, arguments);
}

fn fields(all: &Map<String, Value>, schema: &Map<String, Value>, given: &mut Map<String, Value>) {
    let Some(wanted) = schema.get("properties").and_then(Value::as_object) else {
        return;
    };
    if wanted.contains_key("first_page") && !wanted.contains_key("page") {
        pages(given);
    }
    for (name, value) in given {
        if let Some(wanted) = wanted.get(name) {
            if name == "confidence"
                && let Some(part) = value.as_str().and_then(out_of)
            {
                *value = Value::from(part);
            }
            one(all, wanted, value);
            // 0.8 is 80 of 100.
            if name == "confidence"
                && let Some(part) = value.as_f64().filter(|_| value.is_f64())
            {
                let of_100 = if part > 0.0 && part < 1.0 {
                    part * 100.0
                } else {
                    part
                };
                *value = whole(Some(of_100.round())).unwrap_or(value.take());
            }
        }
    }
}

/// Some tools have a "page", others a first and a last one. An app that mixes them up means that page,
/// and would get the first ones of the notebook instead: "page": 3, or "pages": "3-5".
fn pages(given: &mut Map<String, Value>) {
    for (name, meant) in [("start_page", "first_page"), ("end_page", "last_page")] {
        if !given.contains_key(meant)
            && let Some(page) = given.remove(name)
        {
            given.insert(meant.into(), page);
        }
    }
    if ["first_page", "last_page"]
        .iter()
        .any(|n| given.contains_key(*n))
    {
        return;
    }
    let Some(value) = given.get("page").or(given.get("pages")) else {
        return;
    };
    let found: Option<Vec<i64>> = match value {
        Value::Array(pages) => pages.iter().map(|p| number(&p.to_string())).collect(),
        Value::String(text) => {
            let text = text.replace([',', '–', '-'], " ").replace(" to ", " ");
            let words = text.split_whitespace().filter(|w| !is_page(w));
            words.map(number).collect()
        }
        other => number(&other.to_string()).map(|n| vec![n]),
    };
    let Some(found) = found else {
        return;
    };
    if let (Some(first), Some(last)) = (found.iter().min(), found.iter().max()) {
        given.insert("first_page".into(), Value::from(*first));
        given.insert("last_page".into(), Value::from(*last));
    }
}

fn is_page(word: &str) -> bool {
    ["page", "pages", "p", "p.", "pp", "pp."].contains(&word.to_lowercase().as_str())
}

/// "3", "\"3\"", "p3" and "3.0"
fn number(text: &str) -> Option<i64> {
    let text = text.trim_matches('"').trim_start_matches(['p', 'P', '.']);
    whole(text.parse().ok())?.as_i64()
}

/// "7/10" is 70 of 100.
fn out_of(text: &str) -> Option<i64> {
    let (part, all) = text
        .split_once('/')
        .or_else(|| text.split_once(" out of "))?;
    let (part, all): (f64, f64) = (part.trim().parse().ok()?, all.trim().parse().ok()?);
    (all > 0.0 && (0.0..=all).contains(&part)).then(|| (part / all * 100.0).round() as i64)
}

/// "7 days" and "page 3" are numbers with a word that says what is counted.
fn bare(text: &str) -> &str {
    let counts = |word: &str| is_page(word) || ["day", "days"].contains(&word);
    match text.split_once(' ') {
        Some((number, word)) if counts(word) => number,
        Some((word, number)) if is_page(word) => number.trim_start(),
        _ => text,
    }
}

fn one(all: &Map<String, Value>, wanted: &Value, value: &mut Value) {
    let kind = |kind: &str| match &wanted["type"] {
        Value::String(only) => only == kind,
        Value::Array(some) => some.iter().any(|k| k == kind),
        _ => false,
    };
    if !kind("string")
        && let Value::String(text) = value
    {
        let text = text.trim();
        let new = if kind("integer") {
            whole(bare(text).trim_end_matches('%').trim_end().parse().ok())
        } else if kind("boolean") {
            text.to_lowercase().parse().ok().map(Value::Bool)
        } else if kind("array") {
            serde_json::from_str(text).ok().filter(Value::is_array)
        } else {
            None
        };
        if kind("null") && matches!(text, "" | "null" | "None") {
            *value = Value::Null;
        } else if let Some(new) = new {
            *value = new;
        }
    }
    if kind("integer")
        && value.is_f64()
        && let Some(new) = whole(value.as_f64())
    {
        *value = new;
    }
    if let Value::Array(items) = value {
        for item in items {
            let reference = wanted["items"]["$ref"].as_str();
            let schema = match reference.and_then(|r| r.strip_prefix("#/$defs/")) {
                Some(name) => all.get("$defs").map(|defs| &defs[name]),
                None => wanted.get("items"),
            };
            if let (Some(Value::Object(schema)), Value::Object(item)) = (schema, item) {
                fields(all, schema, item);
            }
        }
    }
}

fn whole(number: Option<f64>) -> Option<Value> {
    number
        .filter(|n| n.fract() == 0.0 && n.abs() < 1e15)
        .map(|n| Value::from(n as i64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{ActivityArgs, ConfidenceArgs, QuestionArgs, ReadArgs, SearchArgs};
    use rmcp::handler::server::tool::schema_for_type;
    use serde_json::json;

    fn repaired<T: schemars::JsonSchema + std::any::Any>(given: Value) -> Value {
        let schema = schema_for_type::<T>();
        let Value::Object(mut given) = given else {
            panic!()
        };
        repair(&schema, &mut given);
        Value::Object(given)
    }

    #[test]
    fn numbers_and_lists_that_are_written_as_text() {
        assert_eq!(
            repaired::<ReadArgs>(json!({
                "notebook": "2", "first_page": "3", "last_page": 5.0, "part": "",
                "include_images": "True"
            })),
            json!({
                "notebook": "2", "first_page": 3, "last_page": 5, "part": null,
                "include_images": true
            })
        );
        assert_eq!(
            repaired::<ConfidenceArgs>(json!({ "confidence": "85%", "topic": "7", "note": "" })),
            json!({ "confidence": 85, "topic": "7", "note": "" })
        );
        for (given, meant) in [(0.8, 80), (72.5, 73), (0.0, 0)] {
            let fixed = repaired::<ConfidenceArgs>(json!({ "confidence": given }));
            assert_eq!(fixed, json!({ "confidence": meant }));
        }
        let whole = json!({ "questions": [{ "page": 2, "question": "Q", "answer": "4" }] });
        for given in [
            json!({ "questions": [{ "page": "2", "question": "Q", "answer": "4" }] }),
            json!({ "questions": r#"[{ "page": "2", "question": "Q", "answer": "4" }]"# }),
        ] {
            assert_eq!(repaired::<QuestionArgs>(given), whole);
        }
    }

    #[test]
    fn a_page_for_a_tool_that_asks_for_the_first_and_the_last_one() {
        for (given, first, last) in [
            (json!({ "page": 3 }), 3, 3),
            (json!({ "page": "3" }), 3, 3),
            (json!({ "pages": "3-5" }), 3, 5),
            (json!({ "pages": "pages 3 to 5" }), 3, 5),
            (json!({ "pages": "p. 3" }), 3, 3),
            (json!({ "pages": [5, 3, 4] }), 3, 5),
            (json!({ "start_page": 3, "end_page": 5 }), 3, 5),
            (json!({ "first_page": "page 3", "last_page": 5 }), 3, 5),
            (json!({ "first_page": 3, "last_page": 5, "page": 9 }), 3, 5),
        ] {
            let mut whole = given.clone();
            whole["notebook"] = json!("Bio");
            let fixed = repaired::<ReadArgs>(whole);
            assert_eq!(fixed["first_page"], first, "{given}");
            assert_eq!(fixed["last_page"], last, "{given}");
        }
        for unclear in [json!({ "pages": "all" }), json!({ "pages": "the last 2" })] {
            assert_eq!(repaired::<ReadArgs>(unclear.clone()), unclear);
        }
        // Here a page is a page.
        let question = json!({ "questions": [{ "page": 2, "question": "Q", "answer": "4" }] });
        assert_eq!(repaired::<QuestionArgs>(question.clone()), question);
    }

    #[test]
    fn numbers_with_the_word_that_is_counted() {
        for (given, meant) in [("7/10", 70), ("7 out of 10", 70), ("3/4", 75), ("85 %", 85)] {
            let fixed = repaired::<ConfidenceArgs>(json!({ "confidence": given }));
            assert_eq!(fixed, json!({ "confidence": meant }));
        }
        for unclear in ["11/10", "high", "1/0", "3/4/2026"] {
            let given = json!({ "confidence": unclear });
            assert_eq!(repaired::<ConfidenceArgs>(given.clone()), given);
        }
        let days = repaired::<ActivityArgs>(json!({ "days": "7 days" }));
        assert_eq!(days, json!({ "days": 7 }));
    }

    #[test]
    fn what_is_not_clear_stays_as_it_is() {
        for given in [
            json!({ "query": "3", "limit": "a few" }),
            json!({ "query": "true", "limit": 2.5 }),
            json!({ "query": "[1]", "limit": "2.5", "other": "3" }),
        ] {
            assert_eq!(repaired::<SearchArgs>(given.clone()), given);
        }
    }
}
