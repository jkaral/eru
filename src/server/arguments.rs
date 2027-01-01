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
    for (name, value) in given {
        if let Some(wanted) = wanted.get(name) {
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
            whole(text.trim_end_matches('%').parse().ok())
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
    use crate::server::{ConfidenceArgs, QuestionArgs, ReadArgs, SearchArgs};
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
