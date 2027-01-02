//! Search by meaning: a small model (bge-small-en-v1.5, 37 MB, MIT) run inside eru turns each
//! piece of a page into numbers, and pieces that mean the same get similar numbers. "How plants
//! make energy" then finds a page about photosynthesis. English only.

use std::path::Path;

use anyhow::Result;
use unicode_normalization::UnicodeNormalization;

use crate::config::Config;
use crate::db::{Db, SearchHit};
use crate::finding::{asking, plain};
use crate::lessons::names;

/// Stored with the numbers, so another model starts over.
pub const MODEL: &str = "bge-small-en-v1.5:q8:1";
/// Characters per piece. The model reads at most 512 tokens, and math uses many.
const PIECE: usize = 900;
/// Pieces less alike than this are about something else. The model rates even unrelated English
/// text at up to about 0.52.
const ALIKE: f32 = 0.56;
/// Softens how much the first places count when two rankings are merged.
const RANK: f32 = 60.0;
/// How far down the ranking of all notes to look for the pages of one folder.
const IN_ALL: i64 = 10_000;

/// Cut a page into pieces at line or word ends.
fn pieces(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut now = String::new();
    let mut length = 0;
    for word in text.split_inclusive(char::is_whitespace) {
        let n = word.chars().count();
        if length > 0 && length + n > PIECE {
            out.push(std::mem::take(&mut now));
            length = 0;
        }
        // A "word" without spaces can be longer than a piece, for example in other scripts.
        now.extend(word.chars().take(PIECE));
        length += n.min(PIECE);
    }
    out.push(now);
    out.retain(|p| p.chars().filter(|c| c.is_alphanumeric()).count() >= 3);
    out
}

fn to_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// How alike two pieces are. Both have length 1, so this is the cosine of their angle.
fn alike(a: &[f32], stored: &[u8]) -> f32 {
    a.iter()
        .zip(stored.as_chunks::<4>().0)
        .map(|(x, b)| x * f32::from_le_bytes(*b))
        .sum()
}

/// Prepare every page that isn't ready for search by meaning yet.
pub fn catch_up(cfg: &Config, db: &Db) -> Result<()> {
    if !is_installed(&cfg.data_dir) {
        return Ok(());
    }
    loop {
        // In small steps, so other eru processes can write in between.
        let pages = db.pages_without_meaning(MODEL, 50)?;
        if pages.is_empty() {
            return Ok(());
        }
        for (id, text) in pages {
            let parts = pieces(&text)
                .into_iter()
                .map(|p| Ok((to_bytes(&model::embed(&cfg.data_dir, &p)?), p)))
                .collect::<Result<Vec<_>>>()?;
            db.store_meaning(id, MODEL, &text, &parts)?;
        }
    }
}

/// Find pages by words, formulas and names and, when the model is there, by meaning too.
/// `notebook` can be a folder too: "BIO 110/".
pub fn search(
    data_dir: &Path,
    db: &Db,
    query: &str,
    notebook: Option<&str>,
    limit: i64,
) -> Result<Vec<SearchHit>> {
    let all = || match notebook {
        Some(folder) if folder.ends_with('/') => {
            in_folders(data_dir, db, query, None, Some(&[folder]), limit)
        }
        _ => in_folders(data_dir, db, query, notebook, None, limit),
    };
    // "Equilibrium in physics": what is in that course comes first.
    let Some((about, place)) = asking::place(query).filter(|_| notebook.is_none()) else {
        return all();
    };
    let names: Vec<String> = db.notebooks()?.into_iter().map(|n| n.notebook).collect();
    let folders = names::folders_meant(names.iter().map(String::as_str), &place);
    if folders.is_empty() {
        return all();
    }
    let mut hits = in_folders(data_dir, db, &about, None, Some(&folders), limit)?;
    for hit in all()? {
        let is_it = |h: &SearchHit| h.notebook == hit.notebook && h.page == hit.page;
        if !hits.iter().any(is_it) {
            hits.push(hit);
        }
    }
    hits.truncate(limit as usize);
    Ok(hits)
}

fn in_folders(
    data_dir: &Path,
    db: &Db,
    query: &str,
    notebook: Option<&str>,
    folders: Option<&[&str]>,
    limit: i64,
) -> Result<Vec<SearchHit>> {
    // A Mac can write "é" as an "e" and its accent, where notes have one letter.
    let typed = query.nfc().collect::<String>();
    let query = &*asking::topic(&typed);
    // Of a folder, the pages in the ranking of all notes.
    let many = limit.max(if folders.is_some() { IN_ALL } else { 20 }) as usize;
    let here = |mut hits: Vec<SearchHit>| {
        hits.retain(|h| folders.is_none_or(|all| all.iter().any(|f| h.notebook.starts_with(f))));
        hits.truncate(limit.max(20) as usize);
        hits
    };
    let mut found = vec![
        here(db.written_inside(query, notebook, many)?),
        here(db.search(&db.with_close_words(query)?, notebook, many as i64)?),
    ];
    if notebook.is_none() {
        let named = here(db.named(query)?);
        // "Chapter 6 thermo" is one notebook, whatever the others have on their pages, and a note
        // called "Citric acid cycle" is more about citric acid than one with a link to it.
        let is_title = |h: &SearchHit| {
            let name = plain(h.notebook.rsplit('/').next().unwrap_or(""));
            query.trim().contains(' ') && format!(" {name}").contains(&format!(" {}", plain(query)))
        };
        let first = if Db::asks_for_place(query) || named.first().is_some_and(is_title) {
            0
        } else {
            found.len()
        };
        found.insert(first, named);
    }
    // Last, so that a page with the word itself comes before one with only the sign. A page with some
    // of the words of "second derivative" doesn't.
    let signs = here(db.with_signs(query, notebook, many)?);
    let is_there = |h: &SearchHit| plain(&h.snippet.replace("**", "")).contains(&plain(query));
    if Db::asks_for_sign(query) && !found.iter().flatten().any(is_there) {
        found.insert(0, signs);
    } else {
        found.push(signs);
    }
    // "Evolve" also finds the pages about evolution, below all others.
    let related = match db.with_families(query)? {
        Some(words) => here(db.search(&words, notebook, many as i64)?),
        None => vec![],
    };
    let finish = |found| -> Result<Vec<SearchHit>> {
        let mut all = merge(found);
        for hit in related {
            let is_it = |h: &SearchHit| h.notebook == hit.notebook && h.page == hit.page;
            if !all.iter().any(is_it) {
                all.push(hit);
            }
        }
        each_slide_once(db, each_copy_once(db, all)?, limit as usize)
    };
    if !is_installed(data_dir) || query.trim().is_empty() {
        return finish(found);
    }
    // The question goes in with the words the model was trained to expect.
    let question: String = typed.chars().take(PIECE).collect();
    let wanted = match model::embed(
        data_dir,
        &format!("Represent this sentence for searching relevant passages: {question}"),
    ) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "searching by words only");
            return finish(found);
        }
    };
    let closest = db.closest(MODEL, notebook, many, ALIKE, &|stored| {
        alike(&wanted, stored)
    })?;
    found.push(here(closest));
    finish(found)
}

/// Merge rankings: what is high in one of them, or in more than one, comes first.
fn merge(rankings: Vec<Vec<SearchHit>>) -> Vec<SearchHit> {
    let mut out: Vec<(f32, SearchHit)> = vec![];
    for list in rankings {
        for (i, hit) in list.into_iter().enumerate() {
            let points = 1.0 / (RANK + i as f32);
            match out
                .iter_mut()
                .find(|(_, h)| h.notebook == hit.notebook && h.page == hit.page)
            {
                Some((p, _)) => *p += points,
                None => out.push((points, hit)),
            }
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|(_, h)| h).collect()
}

/// The same lecture is often in two folders, or there as "Lecture 5 (1)" too, or in one file with all the others. Of pages that are
/// the same, only one stays, in the place of the best one: from the notebook with the shortest name.
fn each_copy_once(db: &Db, hits: Vec<SearchHit>) -> Result<Vec<SearchHit>> {
    let mut out: Vec<(Option<String>, SearchHit)> = vec![];
    for hit in hits {
        let content = db.content_id(&hit.notebook, hit.page)?;
        let copy = out
            .iter_mut()
            .find(|(id, h)| id.is_some() && *id == content && h.notebook != hit.notebook);
        match copy {
            Some((_, h)) if hit.notebook.len() < h.notebook.len() => *h = hit,
            Some(_) => {}
            None => out.push((content, hit)),
        }
    }
    Ok(out.into_iter().map(|(_, hit)| hit).collect())
}

/// More steps than this for one slide aren't looked for.
const STEPS: i64 = 12;

/// Lecture slides that appear line by line are a page for every line. Of those that were found,
/// only the last one stays, in the place of the best one: it has everything the others have.
fn each_slide_once(db: &Db, mut hits: Vec<SearchHit>, limit: usize) -> Result<Vec<SearchHit>> {
    let mut at = 0;
    while at < hits.len().min(limit) {
        let mut others: Vec<usize> = (at + 1..hits.len())
            .filter(|&i| hits[i].notebook == hits[at].notebook && !hits[i].handwritten)
            .filter(|&i| (hits[i].page - hits[at].page).abs() <= STEPS)
            .collect();
        if hits[at].handwritten || others.is_empty() {
            at += 1;
            continue;
        }
        let page = hits[at].page;
        let pages = db.read_pages(&hits[at].notebook, page - STEPS, page + STEPS)?;
        let is_step = |of: i64| {
            let text = |n| pages.iter().find(|p| p.page == n).map(|p| p.text.as_str());
            let (from, to) = (page.min(of), page.max(of));
            (from..to).all(|n| {
                text(n)
                    .zip(text(n + 1))
                    .is_some_and(|(a, b)| shows_more(a, b))
            })
        };
        others.retain(|&i| is_step(hits[i].page));
        let last = others.iter().copied().max_by_key(|&i| hits[i].page);
        if let Some(last) = last.filter(|&i| hits[i].page > page) {
            hits.swap(at, last);
        }
        // From the end, so that the places of the rest stay right.
        for &i in others.iter().rev() {
            hits.remove(i);
        }
        at += 1;
    }
    hits.truncate(limit);
    Ok(hits)
}

/// Does the next page have everything on this one? The number of the page, in the first or the last
/// line, can differ.
fn shows_more(page: &str, next: &str) -> bool {
    let lines = |text: &str| -> Vec<String> {
        text.lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|l| !l.is_empty())
            .collect()
    };
    let (page, next) = (lines(page), lines(next));
    let ends = |lines: &[String], i: usize| i == 0 || i + 1 == lines.len();
    let no_digits = |l: &str| l.replace(|c: char| c.is_ascii_digit(), "");
    let mut rest = next.iter().enumerate();
    // Two with the same words can have different pictures.
    next.len() > page.len()
        && page.iter().any(|l| l.chars().any(char::is_alphabetic))
        && page.iter().enumerate().all(|(i, line)| {
            rest.any(|(j, l)| {
                l == line || ends(&page, i) && ends(&next, j) && no_digits(l) == no_digits(line)
            })
        })
}

pub use model::{download, is_installed};

#[cfg(feature = "builtin-reader")]
mod model {
    use std::path::Path;
    use std::sync::OnceLock;

    use anyhow::{Result, anyhow};
    use llama_cpp_2::context::params::{LlamaContextParams, LlamaPoolingType};
    use llama_cpp_2::llama_batch::LlamaBatch;
    use llama_cpp_2::model::LlamaModel;
    use llama_cpp_2::model::params::LlamaModelParams;

    use crate::llama;

    const REPO: &str = "https://huggingface.co/CompendiumLabs/bge-small-en-v1.5-gguf/resolve/main";
    const FILE: &str = "bge-small-en-v1.5-q8_0.gguf";
    /// The most the model reads at once.
    const MAX_TOKENS: usize = 512;

    pub fn is_installed(data_dir: &Path) -> bool {
        llama::models_dir(data_dir).join(FILE).is_file()
    }

    pub fn download(data_dir: &Path, progress: &dyn Fn(u64, u64)) -> Result<()> {
        llama::download(data_dir, REPO, &[FILE], progress)
    }

    pub fn embed(data_dir: &Path, text: &str) -> Result<Vec<f32>> {
        static MODEL: OnceLock<std::result::Result<LlamaModel, String>> = OnceLock::new();
        let model = MODEL
            .get_or_init(|| {
                let path = llama::models_dir(data_dir).join(FILE);
                let backend = llama::backend().map_err(|e| e.to_string())?;
                LlamaModel::load_from_file(backend, path, &LlamaModelParams::default())
                    .map_err(|e| format!("could not load the search model: {e}"))
            })
            .as_ref()
            .map_err(|e| anyhow!("{e}"))?;
        let mut tokens = model.vocab().tokenize(text.as_bytes(), true, false);
        if tokens.len() > MAX_TOKENS
            && let Some(&end) = tokens.last()
        {
            tokens.truncate(MAX_TOKENS - 1);
            tokens.push(end);
        }
        let threads = num_cpus::get_physical().min(4) as i32;
        let params = LlamaContextParams::default()
            .with_n_ctx(std::num::NonZeroU32::new(MAX_TOKENS as u32))
            .with_n_batch(MAX_TOKENS as u32)
            .with_n_ubatch(MAX_TOKENS as u32)
            .with_n_threads(threads)
            .with_n_threads_batch(threads)
            .with_pooling_type(LlamaPoolingType::Cls)
            .with_embeddings(true);
        let mut ctx = model
            .new_context(llama::backend()?, params)
            .map_err(|e| anyhow!("{e}"))?;
        let mut batch = LlamaBatch::new(MAX_TOKENS, 1);
        batch.add_sequence(&tokens, 0, true)?;
        ctx.encode(&mut batch).map_err(|e| anyhow!("{e}"))?;
        let v = ctx.embeddings_seq_ith(0).map_err(|e| anyhow!("{e}"))?;
        let length = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
        Ok(v.iter().map(|x| x / length).collect())
    }
}

#[cfg(not(feature = "builtin-reader"))]
mod model {
    use std::path::Path;

    use anyhow::{Result, bail};

    pub fn is_installed(_: &Path) -> bool {
        false
    }
    pub fn download(_: &Path, _: &dyn Fn(u64, u64)) -> Result<()> {
        bail!("this copy of eru was built without search by meaning")
    }
    pub fn embed(_: &Path, _: &str) -> Result<Vec<f32>> {
        bail!("this copy of eru was built without search by meaning")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_family_of_a_word_below_the_word() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (notebook, text) in [
            ("Darwin", "Evolution by natural selection"),
            ("Finches", "How beaks evolve on islands"),
            ("Letters", "Envelopes and stamps"),
            ("Democracy", "Democracy in Athens"),
            ("Stripes", "Zebras divided into herds pay dividends"),
            ("Cells", "Division of a cell"),
            ("Hand", "Xrays pass through skin"),
        ] {
            let page = crate::db::PageInput {
                notebook,
                source_path: &format!("/n/{notebook}.md"),
                page: 1,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, chrono::Utc::now())?;
        }
        let found = |query: &str| -> Result<Vec<String>> {
            let hits = search(Path::new("/none"), &db, query, None, 10)?;
            Ok(hits.into_iter().map(|h| h.notebook).collect())
        };
        assert_eq!(found("evolve")?, ["Finches", "Darwin"]);
        assert_eq!(found("evolution")?, ["Darwin", "Finches"]);
        // Not a word that only looks like it.
        assert_eq!(found("democratic")?, ["Democracy"]);
        assert_eq!(found("divide")?, ["Stripes", "Cells"]);
        assert_eq!(found("x ray")?, ["Hand"]);
        Ok(())
    }

    #[test]
    fn cuts_pages_into_pieces() {
        assert_eq!(pieces("a heap\nis a tree"), ["a heap\nis a tree"]);
        assert!(pieces(" \n . ").is_empty());
        let long = "word ".repeat(500);
        let p = pieces(&long);
        assert_eq!(p.len(), 3);
        assert!(p.iter().all(|p| p.chars().count() <= PIECE));
        assert_eq!(p.concat(), long);
        assert_eq!(pieces(&"字".repeat(2000)).len(), 1);
    }

    #[test]
    fn found_both_ways_comes_first() {
        let hit = |n: &str| SearchHit {
            notebook: n.into(),
            page: 1,
            snippet: String::new(),
            image_path: None,
            handwritten: false,
        };
        let out = merge(vec![vec![hit("a"), hit("b")], vec![hit("c"), hit("b")]]);
        let names: Vec<_> = out.iter().map(|h| h.notebook.as_str()).collect();
        assert_eq!(names, ["b", "a", "c"]);
    }

    /// Unless a page has the name itself.
    #[test]
    fn a_page_with_the_sign_comes_before_one_with_some_of_its_words() -> Result<()> {
        let db = Db::open_in_memory()?;
        let add = |notebook: &str, text: &str| {
            db.upsert_page(
                &crate::db::PageInput {
                    notebook,
                    source_path: &format!("/n/{notebook}.md"),
                    page: 1,
                    text,
                    image_path: None,
                    flagged: false,
                    handwritten: false,
                    fingerprint: "",
                },
                chrono::Utc::now(),
            )
        };
        let first = |query: &str| -> Result<String> {
            let hits = search(Path::new("/none"), &db, query, None, 5)?;
            Ok(hits[0].notebook.clone())
        };
        add("art", "A second look at derivative art")?;
        add("sign", "f″(x) > 0 means it bends up")?;
        assert_eq!(first("second derivative")?, "sign");
        assert_eq!(first("derivative art")?, "art");
        add("name", "The second derivative says how it bends")?;
        assert_eq!(first("Second derivative")?, "name");
        Ok(())
    }

    #[test]
    fn a_slide_that_appears_line_by_line_is_found_once() {
        let db = Db::open(Path::new(":memory:")).unwrap();
        let add = |notebook: &str, page: i64, text: &str| {
            let new = crate::db::PageInput {
                notebook,
                source_path: notebook,
                page,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&new, chrono::Utc::now()).unwrap();
        };
        for (page, text) in [
            (1, "Dijkstra\nshortest paths\nLecture 5, 1 / 6"),
            (
                2,
                "Dijkstra\nshortest paths\nweights over 0\nLecture 5, 2 / 6",
            ),
            (
                3,
                "Dijkstra\nshortest paths\nweights over 0\na heap\nLecture 5, 3 / 6",
            ),
            // Another slide, and one where something changed.
            (4, "Dijkstra or A*\nshortest paths\nLecture 5, 4 / 6"),
            (5, "Dijkstra, step 1\nshortest paths\nd = 1\n5"),
            (6, "Dijkstra, step 2\nshortest paths\nd = 2\n6"),
        ] {
            add("slides", page, text);
        }
        add("mine", 1, "Dijkstra by hand, shortest paths");
        let found = |limit| {
            let hits = search(
                Path::new("/no"),
                &db,
                "dijkstra shortest paths",
                None,
                limit,
            );
            let mut pages: Vec<_> = hits
                .unwrap()
                .into_iter()
                .map(|h| (h.notebook, h.page))
                .collect();
            pages.sort();
            pages
        };
        let slides = [3, 4, 5, 6].map(|n| ("slides".to_string(), n));
        assert_eq!(found(8), [&[("mine".to_string(), 1)][..], &slides].concat());
        assert_eq!(found(3).len(), 3);
    }

    #[test]
    fn a_lecture_that_is_there_twice_is_found_once() {
        let db = Db::open(Path::new(":memory:")).unwrap();
        let text = "Osmosis: water moves to where the salt is";
        for (notebook, page, text) in [
            ("Bio/Lecture 5 (1)", 1, text),
            ("Bio/Lecture 5", 1, text),
            ("Downloads/Lecture 5", 1, text),
            // The student wrote something on this one.
            (
                "Bio/Lecture 5 mine",
                1,
                "Osmosis: water moves to where the salt is. Exam!",
            ),
            // The same words under another picture.
            ("Bio/Figures", 1, "Osmosis figure"),
            ("Bio/Figures", 2, "Osmosis figure"),
        ] {
            let new = crate::db::PageInput {
                notebook,
                source_path: notebook,
                page,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&new, chrono::Utc::now()).unwrap();
        }
        // The whole course in one file has the lecture further on.
        let long = "Diffusion moves particles down their gradient. ".repeat(5);
        for (notebook, page) in [("Bio/All lectures", 41), ("Bio/Week 6", 2)] {
            let new = crate::db::PageInput {
                notebook,
                source_path: notebook,
                page,
                text: &long,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&new, chrono::Utc::now()).unwrap();
        }
        let hits = search(Path::new("/no"), &db, "diffusion", None, 8).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!((&*hits[0].notebook, hits[0].page), ("Bio/Week 6", 2));
        let found = |notebook| {
            let hits = search(Path::new("/no"), &db, "osmosis", notebook, 8).unwrap();
            let mut all: Vec<_> = hits.into_iter().map(|h| (h.notebook, h.page)).collect();
            all.sort();
            all
        };
        let page = |notebook: &str, page| (notebook.to_string(), page);
        assert_eq!(
            found(None),
            [
                page("Bio/Figures", 1),
                page("Bio/Figures", 2),
                page("Bio/Lecture 5", 1),
                page("Bio/Lecture 5 mine", 1),
            ]
        );
        assert_eq!(
            found(Some("Downloads/Lecture 5")),
            [page("Downloads/Lecture 5", 1)]
        );
    }

    #[test]
    fn stored_numbers_compare_the_same() {
        let v = [0.6f32, 0.8];
        assert!((alike(&v, &to_bytes(&v)) - 1.0).abs() < 1e-6);
    }

    /// Made-up notebooks between printed worksheets, exam papers and articles on the same things.
    fn a_students_notes() -> Db {
        let db = Db::open(Path::new(":memory:")).unwrap();
        for page in include_str!("../tests/finding/notes.txt")
            .split("@ ")
            .skip(1)
        {
            let (head, text) = page.split_once('\n').unwrap();
            // Git on Windows ends lines with \r\n.
            let head = head.trim_end();
            let [notebook, number, kind] = head.split(" | ").collect::<Vec<_>>()[..] else {
                panic!("{head}");
            };
            let ending = if kind == "typed" { "md" } else { "pdf" };
            let input = crate::db::PageInput {
                notebook,
                source_path: &format!("/notes/{notebook}.{ending}"),
                page: number.parse().unwrap(),
                text,
                image_path: None,
                flagged: false,
                handwritten: kind == "hand",
                fingerprint: "",
            };
            db.upsert_page(&input, chrono::Utc::now()).unwrap();
        }
        db
    }

    /// How many of the questions, in percent, have the right page first, and in the first three.
    fn score(db: &Db, data_dir: &Path, questions: &str) -> (usize, usize) {
        let (mut first, mut three, mut all) = (0, 0, 0);
        for line in questions.lines() {
            let (question, page) = line.split_once(" => ").unwrap();
            let hits = search(data_dir, db, question, None, 8).unwrap();
            let names: Vec<_> = hits
                .iter()
                .map(|h| format!("{} {}", h.notebook, h.page))
                .collect();
            let place = names.iter().position(|n| n == page);
            if place != Some(0) {
                println!(
                    "{question}: {place:?} {:?}",
                    names.iter().take(3).collect::<Vec<_>>()
                );
            }
            all += 1;
            first += usize::from(place == Some(0));
            three += usize::from(place.is_some_and(|p| p < 3));
        }
        (first * 100 / all, three * 100 / all)
    }

    #[test]
    fn a_search_can_say_in_which_course_or_note() -> Result<()> {
        let db = Db::open_in_memory()?;
        for (notebook, text) in [
            ("Biology/Osmosis", "# Osmosis\n\nWater moves to the salt."),
            ("Chemistry/Solutions", "# Solutions\n\nOsmosis in a beaker."),
            (
                "Physics/Heat",
                "# Entropy\n\nEvery change makes more of it.",
            ),
            ("Loose", "# My notes\n\nNotes from my chemistry class."),
            ("Biology/Citric acid cycle", "It makes NADH in the matrix."),
            ("Biology/Sugar", "Then comes the [[citric acid cycle]]."),
        ] {
            let page = crate::db::PageInput {
                notebook,
                source_path: notebook,
                page: 1,
                text,
                image_path: None,
                flagged: false,
                handwritten: false,
                fingerprint: "",
            };
            db.upsert_page(&page, chrono::Utc::now())?;
        }
        for (query, first) in [
            ("osmosis in chemistry", "Chemistry/Solutions"),
            ("osmosis from my chem notes", "Chemistry/Solutions"),
            ("chemistry notes on osmosis", "Chemistry/Solutions"),
            ("osmosis", "Biology/Osmosis"),
            // Its name says it, and the other only links to it.
            ("citric acid", "Biology/Citric acid cycle"),
            // No course.
            ("change in entropy", "Physics/Heat"),
        ] {
            let hits = search(Path::new("/nowhere"), &db, query, None, 5)?;
            assert_eq!(hits[0].notebook, first, "{query}");
        }
        // The others still come behind.
        let hits = search(Path::new("/nowhere"), &db, "osmosis in chem", None, 5)?;
        assert!(hits.iter().any(|h| h.notebook == "Biology/Osmosis"));
        Ok(())
    }

    const OWN: &str = include_str!("../tests/finding/questions.txt");
    const PRINTED: &str = include_str!("../tests/finding/printed.txt");
    const MISSPELLED: &str = include_str!("../tests/finding/misspelled.txt");
    const COURSE: &str = include_str!("../tests/finding/course.txt");

    #[test]
    fn finds_your_own_page_first() {
        let db = a_students_notes();
        let nothing = Path::new("/no/search/model");
        let own = score(&db, nothing, OWN);
        let printed = score(&db, nothing, PRINTED);
        let misspelled = score(&db, nothing, MISSPELLED);
        let course = score(&db, nothing, COURSE);
        println!(
            "own {own:?} printed {printed:?} misspelled {misspelled:?} with a course {course:?}"
        );
        assert!(own.0 >= 90 && own.1 == 100, "own {own:?}");
        assert_eq!(printed.0, 100);
        assert!(
            misspelled.0 >= 75 && misspelled.1 >= 95,
            "misspelled {misspelled:?}"
        );
        assert!(course.0 >= 85 && course.1 == 100, "course {course:?}");
    }

    /// The same with search by meaning. ERU_TEST_DATA is a data folder that has its model:
    /// `cargo test by_meaning -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the search model"]
    fn finds_your_own_page_first_by_meaning() {
        let db = a_students_notes();
        let data_dir = std::env::var("ERU_TEST_DATA").unwrap();
        let cfg: Config =
            toml::from_str(&format!("folders = []\ndata_dir = '{data_dir}'")).unwrap();
        catch_up(&cfg, &db).unwrap();
        let own = score(&db, &cfg.data_dir, OWN);
        let printed = score(&db, &cfg.data_dir, PRINTED);
        println!("own {own:?} printed {printed:?}");
        assert!(own.0 >= 90 && own.1 == 100, "own {own:?}");
        assert!(printed.0 >= 90, "printed {printed:?}");
    }
}
