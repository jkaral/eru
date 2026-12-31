//! What a template says in every note made from it: "Summary: write two sentences in your own
//! words". It stays there until the student fills it in, and is nothing to know by heart.

use std::collections::HashSet;

use anyhow::Result;

use super::letters;
use super::parts::{Part, filled};
use crate::db::Db;
use crate::typed::without_properties;

/// Prompts are short. The same long text in three notes is something the student kept.
const LONGEST: usize = 300;
/// In how many other notes it stands.
const NOTES: usize = 2;

/// The names of the parts of a note that say the same in others, which are about something else.
pub fn prompts(db: &Db, notebook: &str, parts: &[Part]) -> Result<HashSet<String>> {
    let mut found = HashSet::new();
    for part in parts.iter().filter(|p| !p.marked) {
        if part.name.is_empty() || letters(&part.text, char::is_alphanumeric) > LONGEST {
            continue;
        }
        let others = db.notes_with(notebook, &part.text)?;
        let others = others.iter().filter(|other| {
            let theirs = filled(without_properties(other));
            let says = |parts: &[Part], p: &Part| parts.iter().any(|o| same(o, p));
            // Two versions of one note have most of their parts in common.
            says(&theirs, part)
                && is_little(parts, |p| says(&theirs, p))
                && is_little(&theirs, |p| says(parts, p))
        });
        if others.take(NOTES).count() == NOTES {
            found.insert(part.name.clone());
        }
    }
    Ok(found)
}

fn same(a: &Part, b: &Part) -> bool {
    let last = |p: &Part| p.name.rsplit(": ").next().unwrap_or("").to_string();
    a.text.trim() == b.text.trim() && last(a) == last(b)
}

/// Are the parts that are shared less than half of a note?
fn is_little(parts: &[Part], is_shared: impl Fn(&Part) -> bool) -> bool {
    let long = |p: &Part| letters(&p.text, char::is_alphanumeric);
    let shared: usize = parts.iter().filter(|p| is_shared(p)).map(long).sum();
    shared * 2 < parts.iter().map(long).sum()
}
