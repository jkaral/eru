//! The pictures a typed note shows, such as a photo of the whiteboard: `![[board.jpg]]` in Obsidian,
//! `![](assets/board.jpg)` in other apps. Those that are big enough for writing are drawn as pages
//! behind the note, so that the handwriting reader reads them.

use std::path::{Component, Path, PathBuf};

use crate::detect::sheet::{Mark, Picture, Sheet};
use crate::practise::parts::marked_up;

/// Pictures with fewer dots than this are icons, or too small to read anything in.
const FEWEST_DOTS: u32 = 40_000;
/// More pictures than this in a note aren't pages of notes.
const MOST: usize = 100;
/// No photo is bigger, and all of a note's pictures are in memory at once.
const BIGGEST: u64 = 40_000_000;
const ALL: u64 = 150_000_000;
const MARGIN: f32 = 24.0;
/// The most room for a picture, in points: a sheet of paper.
const ROOM: (f32, f32) = (564.0, 744.0);

/// Is this a kind of picture that can be drawn?
pub fn is_picture(path: &Path) -> bool {
    let ending = path.extension().and_then(|e| e.to_str());
    ending.is_some_and(|e| {
        ["png", "jpg", "jpeg"]
            .iter()
            .any(|p| e.eq_ignore_ascii_case(p))
    })
}

/// Can this kind of note show pictures?
pub fn shows_pictures(note: &Path) -> bool {
    let ending = note.extension().and_then(|e| e.to_str());
    ending.is_some_and(|e| {
        ["md", "markdown", "canvas"]
            .iter()
            .any(|n| e.eq_ignore_ascii_case(n))
    })
}

/// The pictures in the text of a note that are there, in order. Only those in the folder the
/// student chose (`root`).
pub fn of_note(note: &Path, text: &str, root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    if !shows_pictures(note) {
        return out;
    }
    let mut folders = None;
    for name in names(text) {
        if out.len() >= MOST {
            break;
        }
        let folders = folders.get_or_insert_with(|| places(note, root));
        let found = folders
            .iter()
            .filter_map(|folder| tidy(&folder.join(name.trim_start_matches('/'))))
            .find(|p| p.starts_with(root) && !crate::ingest::is_hidden(p, root) && p.is_file());
        if let Some(path) = found.filter(|p| !out.contains(p)) {
            out.push(path);
        }
    }
    out
}

/// How big they are together. When one is added later or changed, the note is read again.
pub fn size(pictures: &[PathBuf]) -> i64 {
    let sizes = pictures.iter().filter_map(|p| p.metadata().ok());
    sizes.map(|m| m.len() as i64 + 1).sum()
}

/// A sheet for every picture that can have writing on it.
pub fn sheets(pictures: &[PathBuf]) -> Vec<Sheet> {
    let mut left = ALL;
    let mut out = vec![];
    for path in pictures {
        let size = path.metadata().map_or(0, |m| m.len());
        if size == 0 || size > BIGGEST.min(left) {
            continue;
        }
        if let Some(sheet) = std::fs::read(path).ok().and_then(sheet) {
            left -= size;
            out.push(sheet);
        }
    }
    out
}

fn sheet(file: Vec<u8>) -> Option<Sheet> {
    let turn = turn(&file).unwrap_or(0.0);
    let picture = Picture::load(file)?;
    if picture.width.checked_mul(picture.height)? < FEWEST_DOTS {
        return None;
    }
    let (width, height) = (picture.width as f32 * 0.75, picture.height as f32 * 0.75);
    // A photo that was taken with the phone held upright is stored lying on its side.
    let lies = turn == 90.0 || turn == 270.0;
    let (across, down) = if lies {
        (height, width)
    } else {
        (width, height)
    };
    let scale = (ROOM.0 / across).min(ROOM.1 / down).min(1.0);
    let (across, down) = (across * scale, down * scale);
    let (width, height) = (width * scale, height * scale);
    let mark = Mark::Picture {
        x: MARGIN + (across - width) / 2.0,
        y: MARGIN + (down - height) / 2.0,
        width,
        height,
        picture,
        turn,
        crop: [0.0; 4],
        says: String::new(),
    };
    Some(Sheet {
        width: across + 2.0 * MARGIN,
        height: down + 2.0 * MARGIN,
        marks: vec![mark],
    })
}

/// The files that the note names as pictures, without those on the internet.
fn names(text: &str) -> Vec<String> {
    let mut out = vec![];
    for (line, code) in marked_up(text) {
        if code || !line.contains(['!', '<']) {
            continue;
        }
        let mut found: Vec<(usize, String)> = vec![];
        for (at, _) in line.match_indices("![") {
            let rest = &line[at + 2..];
            if let Some(name) = rest.strip_prefix('[') {
                // "![[board.jpg|300]]"
                let name = name.split_once("]]").map(|(name, _)| name);
                let name = name.map(|n| n.split(['|', '#']).next().unwrap_or(n));
                found.extend(name.map(|n| (at, n.trim().to_string())));
            } else if let Some((_, after)) = rest.split_once("](") {
                // "![The board](assets/the%20board.jpg "On Monday")"
                let after = after.trim_start();
                let name = match after.strip_prefix('<') {
                    Some(inside) => inside.split_once('>').map(|(name, _)| name),
                    None => address(after),
                };
                found.extend(name.map(|n| (at, decoded(n))));
            }
        }
        for (at, _) in line.match_indices("<img ") {
            let tag = line[at..]
                .split_once('>')
                .map_or(&line[at..], |(tag, _)| tag);
            let name = tag.split_once("src=").and_then(|(_, after)| {
                let quote = after.chars().next().filter(|c| "\"'".contains(*c))?;
                after[1..].split_once(quote).map(|(name, _)| name)
            });
            found.extend(name.map(|n| (at, decoded(n))));
        }
        found.sort_by_key(|(at, _)| *at);
        let names = found.into_iter().map(|(_, name)| name.replace('\\', "/"));
        out.extend(names.filter(|n| !n.contains(':') && is_picture(Path::new(n))));
    }
    out
}

/// What is inside the brackets, which can have brackets in it: "board (1).jpg".
fn address(after: &str) -> Option<&str> {
    let mut open = 0;
    let end = after.find(|c| {
        open += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        open < 0
    })?;
    let inside = &after[..end];
    let title = inside.find([' ', '\t']).filter(|at| {
        let title = inside[*at..].trim_start();
        title.starts_with(['"', '\'', '='])
    });
    Some(inside[..title.unwrap_or(end)].trim())
}

/// "the%20board.jpg" is "the board.jpg".
fn decoded(name: &str) -> String {
    let mut out = Vec::with_capacity(name.len());
    let mut rest = name.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let digits = after.get(..2).and_then(|d| std::str::from_utf8(d).ok());
        let byte = digits.and_then(|d| u8::from_str_radix(d, 16).ok());
        if let Some(byte) = byte.filter(|_| first == b'%') {
            out.push(byte);
            rest = &after[2..];
        } else {
            out.push(first);
            rest = after;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| name.to_string())
}

/// Names that apps and students give the folder with the pictures of their notes.
const USUAL: [&str; 5] = ["attachments", "Attachments", "assets", "images", "media"];

/// The folders in which a picture of this note can be, the most likely one first.
fn places(note: &Path, root: &Path) -> Vec<PathBuf> {
    let own = note.parent().unwrap_or(root).to_path_buf();
    let mut out = vec![own.clone()];
    let above: Vec<&Path> = own
        .ancestors()
        .take_while(|f| f.starts_with(root))
        .collect();
    // Obsidian writes only the name of the picture, and keeps in its settings where it puts them.
    let vaults = own.ancestors().map(|f| (f, f.join(".obsidian/app.json")));
    if let Some((vault, settings)) = vaults
        .into_iter()
        .find(|(f, _)| f.join(".obsidian").is_dir())
    {
        let chosen = std::fs::read(settings).ok();
        let chosen: Option<serde_json::Value> =
            chosen.and_then(|json| serde_json::from_slice(&json).ok());
        let folder = chosen
            .as_ref()
            .and_then(|s| s["attachmentFolderPath"].as_str());
        if let Some(folder) = folder {
            out.push(match folder.strip_prefix("./") {
                Some(below) => own.join(below),
                None => vault.join(folder.trim_start_matches('/')),
            });
        }
        out.push(vault.to_path_buf());
    }
    for folder in above {
        out.push(folder.to_path_buf());
        out.extend(USUAL.iter().map(|name| folder.join(name)));
    }
    out
}

/// A path without "." and "..". `None` when it leads out of everything.
fn tidy(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            part => out.push(part),
        }
    }
    Some(out)
}

/// How far a photo has to be turned to the right to stand upright, as the camera noted it (Exif).
fn turn(jpeg: &[u8]) -> Option<f32> {
    let mut at = 2;
    let exif = loop {
        let (&mark, &kind) = (jpeg.get(at)?, jpeg.get(at + 1)?);
        // From here on it is the picture itself.
        if mark != 0xff || kind == 0xda {
            return None;
        }
        let length = u16::from_be_bytes([*jpeg.get(at + 2)?, *jpeg.get(at + 3)?]) as usize;
        let part = jpeg.get(at + 4..at + 2 + length)?;
        if let Some(exif) = part.strip_prefix(b"Exif\0\0").filter(|_| kind == 0xe1) {
            break exif;
        }
        at += 2 + length;
    };
    let little = exif.starts_with(b"II");
    let number = |at: usize, long: usize| -> Option<usize> {
        let bytes = exif.get(at..at.checked_add(long)?)?;
        let add = |sum: usize, b: &u8| sum << 8 | *b as usize;
        Some(if little {
            bytes.iter().rev().fold(0, add)
        } else {
            bytes.iter().fold(0, add)
        })
    };
    let list = number(4, 4)?;
    let entries = (0..number(list, 2)?).map(|i| list + 2 + i * 12);
    let orientation = entries
        .into_iter()
        .take_while(|at| at + 12 <= exif.len())
        .find(|at| number(*at, 2) == Some(0x0112))?;
    match number(orientation + 8, 2)? {
        3 => Some(180.0),
        6 => Some(90.0),
        8 => Some(270.0),
        _ => None,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A picture of one colour.
    pub fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = vec![];
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().unwrap();
        let dots = vec![200; (width * height) as usize];
        writer.write_image_data(&dots).unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn finds_the_names_of_pictures() {
        let text = "![[board.jpg|300]] and ![](assets/the%20board%20(1).PNG \"On Monday\")\n\
            <img src='a.jpeg' width=3> ![x](<b c.png>) ![[Note]] ![[clip.mp4]] [[link.png]]\n\
            ![](https://example.org/web.png) ![](data:image/png;base64,AAAA)\n\
            ```\n![[code.png]]\n```\n![](..\\up.png) ![[cut.png";
        let all = [
            "board.jpg",
            "assets/the board (1).PNG",
            "a.jpeg",
            "b c.png",
            "../up.png",
        ];
        assert_eq!(names(text), all);
    }

    #[test]
    fn finds_pictures_where_apps_put_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Vault");
        let put = |name: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        };
        for name in [
            "outside.png",
            "Vault/root.png",
            "Vault/Bio/near.png",
            "Vault/Files/pasted.png",
            "Vault/assets/logseq.png",
            "Vault/.trash/thrown.png",
        ] {
            put(name);
        }
        std::fs::create_dir_all(root.join(".obsidian")).unwrap();
        let settings = r#"{"attachmentFolderPath":"Files"}"#;
        std::fs::write(root.join(".obsidian/app.json"), settings).unwrap();
        let text = "![[root.png]] ![[near.png]] ![[pasted.png]] ![](../assets/logseq.png)\n\
            ![](../../outside.png) ![[.trash/thrown.png]] ![[gone.png]] ![[near.png]]";
        let found = of_note(&root.join("Bio/Cells.md"), text, &root);
        let all = [
            "root.png",
            "Bio/near.png",
            "Files/pasted.png",
            "assets/logseq.png",
        ];
        assert_eq!(found, all.map(|n| root.join(n)));
        assert_eq!(size(&found), 8);
        assert!(of_note(&root.join("Bio/Cells.txt"), text, &root).is_empty());
    }

    #[test]
    fn icons_are_left_out_and_photos_stand_upright() {
        assert!(sheet(png(100, 100)).is_none());
        assert!(sheet(b"no picture".to_vec()).is_none());
        let wide = sheet(png(2000, 1000)).unwrap();
        assert_eq!((wide.width, wide.height), (612.0, 330.0));

        for (order, exif) in [
            (
                "little",
                &b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0"[..],
            ),
            (
                "big",
                &b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0"[..],
            ),
        ] {
            let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe1, 0, (8 + exif.len()) as u8];
            jpeg.extend(b"Exif\0\0");
            jpeg.extend(exif);
            assert_eq!(turn(&jpeg), Some(90.0), "{order}");
            // The size of the picture: 1000 high, 2000 wide.
            jpeg.extend([0xff, 0xc0, 0, 11, 8, 0x03, 0xe8, 0x07, 0xd0, 1, 1, 0x11, 0]);
            let photo = sheet(jpeg[..].to_vec()).unwrap();
            assert!(photo.height > photo.width, "{order}");
            assert_eq!(turn(&jpeg[..20]), None);
        }
    }
}
