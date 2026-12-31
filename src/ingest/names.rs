//! What notebooks are called. Usually that is the path of the file inside the folder the student
//! chose. When two files would have the same name, their pages would be mixed up as one notebook,
//! so those get longer ones.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

use super::{notebook_name, office};
use crate::config::Config;

/// The names of all files eru knows.
pub struct Names<'a> {
    cfg: &'a Config,
    /// Only the ones that another file would have too.
    longer: HashMap<PathBuf, String>,
}

impl<'a> Names<'a> {
    pub fn new(cfg: &'a Config, files: impl IntoIterator<Item = PathBuf>) -> Self {
        // A set, so that a file that is there twice isn't its own namesake.
        let files: BTreeSet<PathBuf> = files.into_iter().collect();
        let mut same: BTreeMap<String, BTreeMap<&Path, Vec<&PathBuf>>> = BTreeMap::new();
        for file in &files {
            if let Some(root) = cfg.root_for(file) {
                let in_folder = same.entry(notebook_name(cfg, file)).or_default();
                in_folder.entry(root).or_default().push(file);
            }
        }
        let mut longer = HashMap::new();
        for (name, folders) in same {
            let folders: Vec<_> = folders.into_iter().collect();
            let roots: Vec<&Path> = folders.iter().map(|(root, _)| *root).collect();
            let before = in_front(&roots);
            for ((_, mut files), before) in folders.into_iter().zip(before) {
                files.sort_by_key(|f| (rank(f), f.as_path()));
                for (i, file) in files.into_iter().enumerate() {
                    let mut new = format!("{before}{name}");
                    // "Lecture 1.md" next to "Lecture 1.pdf". Slides have theirs already.
                    if i > 0
                        && !office::is_office(file)
                        && let Some(ending) = file.extension()
                    {
                        new = format!("{new}.{}", ending.to_string_lossy());
                    }
                    if new != name {
                        longer.insert(file.clone(), new);
                    }
                }
            }
        }
        Self { cfg, longer }
    }

    pub fn of(&self, file: &Path) -> String {
        let longer = self.longer.get(file).cloned();
        longer.unwrap_or_else(|| notebook_name(self.cfg, file))
    }
}

/// Which of the files with one name keeps it.
fn rank(file: &Path) -> usize {
    let ending = file.extension().unwrap_or_default().to_ascii_lowercase();
    let known = ["pdf", "md", "markdown"];
    let place = known.iter().position(|e| ending == *e);
    place.unwrap_or(known.len())
}

/// What tells these folders apart: "Biology/" and "Chemistry/", or "Biology/Notes/" and
/// "Chemistry/Notes/". Nothing when there is only one.
fn in_front(roots: &[&Path]) -> Vec<String> {
    if roots.len() < 2 {
        return vec![String::new(); roots.len()];
    }
    let parts: Vec<Vec<String>> = roots
        .iter()
        .map(|root| {
            let names = root.components().filter_map(|c| match c {
                Component::Normal(name) => Some(name.to_string_lossy().to_string()),
                _ => None,
            });
            names.collect()
        })
        .collect();
    let last = |count: usize| -> Vec<String> {
        let end = |p: &Vec<String>| p[p.len().saturating_sub(count)..].join("/") + "/";
        parts.iter().map(end).collect()
    };
    let most = parts.iter().map(Vec::len).max().unwrap_or(1);
    (1..most)
        .map(last)
        .find(|names| names.iter().collect::<BTreeSet<_>>().len() == names.len())
        .unwrap_or_else(|| last(most))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(folders: &[&str], files: &[&str]) -> Vec<String> {
        let folders = folders.iter().map(PathBuf::from).collect();
        let cfg = Config::new(folders).unwrap();
        let names = Names::new(&cfg, files.iter().map(PathBuf::from));
        files.iter().map(|f| names.of(Path::new(f))).collect()
    }

    #[test]
    fn two_files_never_have_one_name() {
        assert_eq!(
            names(
                &["/n/Biology", "/n/Chemistry"],
                &[
                    "/n/Biology/Lecture 1.pdf",
                    "/n/Chemistry/Lecture 1.pdf",
                    "/n/Chemistry/Lecture 2.pdf",
                    "/n/Biology/Lecture 1.pptx",
                ]
            ),
            [
                "Biology/Lecture 1",
                "Chemistry/Lecture 1",
                "Lecture 2",
                "Lecture 1.pptx"
            ]
        );
        assert_eq!(
            names(
                &["/n/Biology/Notes", "/n/Chemistry/Notes"],
                &["/n/Biology/Notes/Week 1.md", "/n/Chemistry/Notes/Week 1.md"]
            ),
            ["Biology/Notes/Week 1", "Chemistry/Notes/Week 1"]
        );
        assert_eq!(
            names(
                &["/n"],
                &[
                    "/n/A/Cells.md",
                    "/n/A/Cells.pdf",
                    "/n/A/Cells.txt",
                    "/n/B/Cells.md"
                ]
            ),
            ["A/Cells.md", "A/Cells", "A/Cells.txt", "B/Cells"]
        );
        // Both have the file, but only once.
        assert_eq!(
            names(&["/n", "/n/B"], &["/n/B/Cells.md", "/n/B/Cells.md"]),
            ["B/Cells"; 2]
        );
    }
}
