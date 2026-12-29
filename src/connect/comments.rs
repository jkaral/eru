//! Settings files with comments, and with a comma behind the last entry. VS Code, Gemini and
//! OpenClaw take those, JSON itself doesn't. eru changes only its own entry in them and leaves
//! every other letter where it is.

use serde_json::{Map, Value};

/// The same text as plain JSON: comments and such commas are spaces, so all the rest keeps its place.
pub fn blanked(text: &str) -> String {
    let mut out = text.as_bytes().to_vec();
    let mut comma = None;
    let mut at = 0;
    while at < out.len() {
        let rest = &text.as_bytes()[at..];
        let end = match rest[0] {
            b'"' => at + string(rest),
            b'/' if rest.starts_with(b"//") => {
                let end = at + rest.iter().position(|c| *c == b'\n').unwrap_or(rest.len());
                out[at..end].fill(b' ');
                at = end;
                continue;
            }
            b'/' if rest.starts_with(b"/*") => {
                let close = rest[2..].windows(2).position(|w| w == b"*/");
                let end = at + close.map_or(rest.len(), |c| c + 4);
                out[at..end].fill(b' ');
                at = end;
                continue;
            }
            _ => at + 1,
        };
        match rest[0] {
            c if c.is_ascii_whitespace() => {}
            b',' => comma = Some(at),
            b'}' | b']' => {
                if let Some(comma) = comma.take() {
                    out[comma] = b' ';
                }
            }
            _ => comma = None,
        }
        at = end;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// How long the text between quotes at the start of `rest` is, with its quotes.
fn string(rest: &[u8]) -> usize {
    let mut at = 1;
    while at < rest.len() {
        match rest[at] {
            b'\\' => at += 2,
            b'"' => return at + 1,
            _ => at += 1,
        }
    }
    rest.len()
}

/// One entry of an object: its name, and where the name starts and the value starts and ends.
struct Entry {
    name: String,
    from: usize,
    value: usize,
    end: usize,
}

/// The entries of the object that starts at `open`, in plain JSON.
fn entries(plain: &str, open: usize) -> Vec<Entry> {
    let bytes = plain.as_bytes();
    let (mut out, mut depth, mut at) = (vec![], 0, open);
    let mut name: Option<(usize, String)> = None;
    let mut value = None;
    let mut last = open;
    while at < bytes.len() {
        let c = bytes[at];
        let end = if c == b'"' {
            at + string(&bytes[at..])
        } else {
            at + 1
        };
        let closes = matches!(c, b'}' | b']');
        if depth == 1 && (c == b',' || closes) {
            if let (Some((from, name)), Some(value)) = (name.take(), value.take()) {
                let end = last;
                out.push(Entry {
                    name,
                    from,
                    value,
                    end,
                });
            }
        } else if depth == 1 && c == b'"' && name.is_none() {
            let said = serde_json::from_str(&plain[at..end]).unwrap_or_default();
            name = Some((at, said));
        } else if depth == 1 && !c.is_ascii_whitespace() && c != b':' && value.is_none() {
            value = Some(at);
        }
        depth += i32::from(matches!(c, b'{' | b'['));
        depth -= i32::from(closes);
        if depth == 0 {
            break;
        }
        if !c.is_ascii_whitespace() {
            last = end;
        }
        at = end;
    }
    out
}

/// `text` with `new` as the entry `name` of the object at `keys`, or without it. `None` when that
/// can't be done here.
pub fn change(text: &str, keys: &[&str], name: &str, new: Option<&Value>) -> Option<String> {
    let plain = blanked(text);
    let mut open = plain.find('{')?;
    for (depth, key) in keys.iter().enumerate() {
        let found = entries(&plain, open).into_iter().find(|e| e.name == *key);
        let Some(found) = found else {
            // Nothing to take out, or the whole path is new.
            let Some(new) = new else {
                return Some(text.into());
            };
            let inside = Map::from_iter([(name.to_string(), new.clone())]);
            let deeper = keys[depth + 1..].iter().rev();
            let value = deeper.fold(Value::Object(inside), |value, key| {
                Value::Object(Map::from_iter([(key.to_string(), value)]))
            });
            return Some(added(text, &plain, open, depth + 1, key, &value));
        };
        if plain.as_bytes()[found.value] != b'{' {
            return None;
        }
        open = found.value;
    }
    let depth = keys.len() + 1;
    let all = entries(&plain, open);
    let old = all.iter().position(|e| e.name == name);
    Some(match (old, new) {
        (None, None) => text.into(),
        (None, Some(new)) => added(text, &plain, open, depth, name, new),
        (Some(i), Some(new)) => {
            let old = &all[i];
            let new = written(new, depth);
            [&text[..old.value], &new, &text[old.end..]].concat()
        }
        (Some(i), None) => {
            // With the comma after it, or else the one before it.
            let after = &plain[all[i].end..];
            let comma = after.find(|c: char| !c.is_whitespace());
            let comma = comma.filter(|c| after[*c..].starts_with(','));
            let before = plain[..all[i].from].trim_end();
            let last = before.strip_suffix(',').filter(|_| comma.is_none());
            let mut out = text.as_bytes().to_vec();
            out.drain(all[i].from..all[i].end + comma.map_or(0, |c| c + 1));
            if let Some(last) = last {
                out.remove(last.len());
            }
            String::from_utf8(out).ok()?
        }
    })
}

/// `text` with a new first entry in the object that starts at `open`.
fn added(text: &str, plain: &str, open: usize, depth: usize, name: &str, value: &Value) -> String {
    let comma = if entries(plain, open).is_empty() {
        ""
    } else {
        ","
    };
    let name = Value::from(name);
    let new = format!(
        "\n{}{name}: {}{comma}",
        "  ".repeat(depth),
        written(value, depth)
    );
    [&text[..=open], &new, &text[open + 1..]].concat()
}

/// JSON over several lines, for a place this deep in a file.
fn written(value: &Value, depth: usize) -> String {
    let text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.replace('\n', &format!("\n{}", "  ".repeat(depth)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FILE: &str = r#"{
  // My servers, "all" of them
  "servers": {
    "git": { "command": "git", "args": ["a//b", "c, }"], }, /* mine, */
  },
  "inputs": [1, 2,],
}
"#;

    fn value(text: &str) -> Value {
        serde_json::from_str(&blanked(text)).unwrap()
    }

    #[test]
    fn comments_are_not_part_of_the_settings() {
        let plain = json!({
            "servers": { "git": { "command": "git", "args": ["a//b", "c, }"] } },
            "inputs": [1, 2]
        });
        assert_eq!(value(FILE), plain);
        assert_eq!(blanked(FILE).len(), FILE.len());
        // Not closed, and signs that aren't English.
        for text in ["{ /* é", "{ \"é", "// é", "/", "\"\\"] {
            assert_eq!(blanked(text).len(), text.len());
        }
    }

    #[test]
    fn eru_comes_and_goes_and_the_rest_stays() {
        let (first, second) = (json!({ "command": "/eru" }), json!({ "command": "/new" }));
        let on = change(FILE, &["servers"], "eru", Some(&first)).unwrap();
        assert_eq!(value(&on)["servers"]["eru"], first);
        assert_eq!(value(&on)["servers"]["git"], value(FILE)["servers"]["git"]);
        for comment in ["// My servers, \"all\" of them", "/* mine, */", "[1, 2,]"] {
            assert!(on.contains(comment), "{on}");
        }
        let again = change(&on, &["servers"], "eru", Some(&second)).unwrap();
        assert_eq!(again, on.replace("/eru", "/new"));
        let off = change(&again, &["servers"], "eru", None).unwrap();
        assert_eq!(value(&off), value(FILE));
        assert!(off.contains("/* mine, */"));
        assert_eq!(change(FILE, &["servers"], "eru", None).unwrap(), FILE);
    }

    #[test]
    fn eru_can_be_first_last_or_alone() {
        for file in [
            "{ // x\n}",
            "{ \"servers\": {} // x\n}",
            "{ \"servers\": { \"eru\": 1 } // x\n}",
            "{ \"servers\": { \"a\": {}, \"eru\": 1 } // x\n}",
            "{ \"servers\": { \"eru\": 1, \"a\": {} } // x\n}",
            "{ \"other\": 3 // x\n}",
        ] {
            let new = json!({ "command": "C:\\eru.exe" });
            let on = change(file, &["servers"], "eru", Some(&new)).unwrap();
            assert_eq!(value(&on)["servers"]["eru"], new, "{on}");
            let off = change(&on, &["servers"], "eru", None).unwrap();
            assert!(value(&off)["servers"]["eru"].is_null(), "{off}");
            assert!(off.contains("// x"), "{off}");
        }
        let deep = change("{ // x\n}", &["mcp", "servers"], "eru", Some(&json!(1)));
        assert_eq!(value(&deep.unwrap())["mcp"]["servers"]["eru"], 1);
        assert!(change("{ \"servers\": 3 }", &["servers"], "eru", Some(&json!(1))).is_none());
    }
}
