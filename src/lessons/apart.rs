//! Notebooks with the same name, such as "Biology/Year 12/Cells" and "Biology/Year 13/Cells". In a
//! list they need a folder behind the name to tell them apart.

use std::collections::HashMap;

use super::{same, without_id};

/// What tells each of these apart from the others with its name: "Year 12". Only for names that
/// more than one has.
pub fn apart(notebooks: &[String]) -> HashMap<&str, String> {
    let mut by_name: HashMap<String, Vec<(&str, Vec<&str>)>> = HashMap::new();
    for notebook in notebooks {
        let mut folders: Vec<&str> = notebook.split('/').map(without_id).collect();
        let name = folders.pop().unwrap_or("").to_lowercase();
        by_name.entry(name).or_default().push((notebook, folders));
    }
    let mut out = HashMap::new();
    for all in by_name.values().filter(|all| all.len() > 1) {
        // In how many of them each folder is.
        let mut times: HashMap<String, usize> = HashMap::new();
        for (_, folders) in all {
            let mut seen: Vec<String> = folders.iter().map(|f| f.to_lowercase()).collect();
            seen.sort_unstable();
            seen.dedup();
            for folder in seen {
                *times.entry(folder).or_default() += 1;
            }
        }
        for (notebook, folders) in all {
            let times = |folder: &&&str| times[&folder.to_lowercase()];
            // Where one folder isn't enough, all that not every one of them has.
            let place = match folders.iter().rfind(|f| times(f) == 1) {
                Some(folder) => folder.to_string(),
                None => {
                    let some = folders.iter().filter(|f| times(f) < all.len());
                    some.copied().collect::<Vec<_>>().join(", ")
                }
            };
            if !place.is_empty() {
                out.insert(*notebook, place);
            }
        }
    }
    out
}

/// The name of a notebook without its folders, and in brackets what tells more about it.
pub fn name_with(notebook: &str, more: &[Option<&str>]) -> String {
    let name = without_id(notebook.rsplit('/').next().unwrap_or(notebook));
    let more: Vec<&str> = more.iter().flatten().copied().collect();
    let more: Vec<&str> = more.into_iter().filter(|m| !same(m, name)).collect();
    if more.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({})", more.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notebooks_with_one_name_get_the_folder_that_differs() {
        let places = |names: &[&str]| -> Vec<String> {
            let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            let apart = apart(&names);
            let place = |n: &String| apart.get(n.as_str()).cloned().unwrap_or_default();
            names.iter().map(place).collect()
        };
        assert_eq!(
            places(&[
                "Biology/Year 12/Cells",
                "Biology/Year 13/cells",
                "Biology/Genes"
            ]),
            ["Year 12", "Year 13", ""]
        );
        assert_eq!(
            places(&["Biology/Textbook", "Chemistry/Textbook", "Textbook"]),
            ["Biology", "Chemistry", ""]
        );
        // One folder isn't enough here.
        assert_eq!(
            places(&["S/Bio/1/A", "S/Bio/2/A", "S/Law/1/A", "S/Law/2/A"]),
            ["Bio, 1", "Bio, 2", "Law, 1", "Law, 2"]
        );
        let id = "0123456789abcdef".repeat(2);
        let notion = [format!("Bio {id}/Notes {id}"), "Law/Notes".into()];
        assert_eq!(apart(&notion)[notion[0].as_str()], "Bio");
        assert_eq!(name_with(&notion[0], &[Some("Bio"), None]), "Notes (Bio)");
        assert_eq!(name_with("Bio/Cells", &[None, None]), "Cells");
    }
}
