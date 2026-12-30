//! Where eru keeps its settings and data, and which folders it reads.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::NaiveDate;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::drive::DriveConfig;
use crate::reader::ReaderConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// What eru calls the user in its window (optional).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Folders that hold notes: a Goodnotes/Notability backup folder, an Obsidian vault, etc.
    pub folders: Vec<PathBuf>,
    /// Where the database and page images live.
    pub data_dir: PathBuf,
    /// Changes to a notebook less than this many minutes apart are counted as one.
    #[serde(default = "default_session_gap")]
    pub session_gap_minutes: i64,
    /// A weekly goal set in version 0.8 or older. Nothing uses it: eru can't tell how long someone
    /// studied. It is kept so that saving the settings doesn't throw away what the user wrote.
    #[serde(default)]
    pub weekly_goal_minutes: i64,
    /// Should the desktop app start with the computer and keep running when its window closes?
    /// Nothing until the user has answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub always_on: Option<bool>,
    /// What the user studies and how they want to learn, from the first-run questions.
    #[serde(default)]
    pub plan: Plan,
    /// How handwriting is read.
    #[serde(default)]
    pub reader: ReaderConfig,
    /// Google Drive folders to download directly (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<DriveConfig>,
}

/// How the user wants to learn. It decides what comes up for review, and when.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// The first-run questions were answered or skipped.
    #[serde(default)]
    pub onboarded: bool,
    /// The first steps on the dashboard were finished or hidden, so they don't come back.
    #[serde(default)]
    pub settled: bool,
    #[serde(default)]
    pub style: Style,
    /// What they are studying now. Empty means everything.
    #[serde(default)]
    pub areas: Vec<Area>,
    /// What they said about the areas they don't study now, such as the date of an exam. It is
    /// there again when they choose one of them again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aside: Vec<Area>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// A little often: reviews spread out as things stick.
    #[default]
    Steady,
    /// One catch-up a week.
    Weekly,
    /// Exams are close: everything comes back sooner.
    Exam,
}

/// A course the user is studying.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub name: String,
    #[serde(default)]
    pub emphasis: Emphasis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exam: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd, Eq, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Emphasis {
    Light,
    #[default]
    Normal,
    Most,
}

fn default_session_gap() -> i64 {
    30
}

/// Windows writes full paths as `\\?\C:\...`, which many apps don't understand. Everywhere else,
/// and for ordinary paths, this changes nothing.
pub fn plain_path(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{share}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

/// The full, real path of a file or folder that exists.
pub fn full_path(path: &Path) -> std::io::Result<PathBuf> {
    Ok(plain_path(path.canonicalize()?))
}

fn project_dirs() -> Result<ProjectDirs> {
    ProjectDirs::from("", "", "eru").context("could not find a home folder for eru's settings")
}

impl Config {
    pub fn path() -> Result<PathBuf> {
        let dir = crate::store::data_dir().map_or_else(
            || project_dirs().map(|d| d.config_dir().to_path_buf()),
            |d| Ok(d.join("config")),
        )?;
        Ok(dir.join("config.toml"))
    }

    pub fn default_data_dir() -> Result<PathBuf> {
        match crate::store::data_dir() {
            Some(dir) => Ok(dir.join("data")),
            None => Ok(project_dirs()?.data_dir().to_path_buf()),
        }
    }

    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        let text = std::fs::read_to_string(&path).with_context(|| {
            format!(
                "no config at {} - run `eru init <notes folder>` first",
                path.display()
            )
        })?;
        let mut cfg: Config = toml::from_str(&text)
            .with_context(|| format!("the settings file {} has a mistake in it", path.display()))?;
        for f in &mut cfg.folders {
            *f = plain_path(std::mem::take(f));
        }
        cfg.folders.dedup();
        Ok(cfg)
    }

    /// The saved settings, or fresh ones when eru was never set up. A settings file that can't be
    /// read is an error: starting over would forget the user's folders.
    pub fn load_or_new() -> Result<Self> {
        if Self::path()?.exists() {
            Self::load()
        } else {
            Self::new(vec![])
        }
    }

    pub fn save(&self) -> Result<PathBuf> {
        let path = Self::path()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Moved into place whole: another thread or eru process may be reading it right now.
        let new = path.with_extension(format!("{}.new", std::process::id()));
        std::fs::write(&new, toml::to_string_pretty(self)?)?;
        if std::fs::rename(&new, &path).is_err() {
            // Windows refuses while another program, such as a virus scanner, holds the old file.
            std::fs::copy(&new, &path)?;
            let _ = std::fs::remove_file(&new);
        }
        Ok(path)
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("eru.db")
    }

    /// A config with default settings for these folders.
    pub fn new(folders: Vec<PathBuf>) -> Result<Self> {
        Ok(Config {
            name: String::new(),
            folders,
            data_dir: Self::default_data_dir()?,
            session_gap_minutes: default_session_gap(),
            weekly_goal_minutes: 0,
            always_on: None,
            plan: Plan::default(),
            reader: Default::default(),
            drive: None,
        })
    }

    pub fn images_dir(&self) -> PathBuf {
        self.data_dir.join("pages")
    }

    /// Which configured folder a file belongs to, if any.
    pub fn root_for(&self, file: &Path) -> Option<&Path> {
        self.folders
            .iter()
            .map(|p| p.as_path())
            .find(|root| file.starts_with(root))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_plan_and_reads_older_settings() {
        let old: Config = toml::from_str("folders = []\ndata_dir = \"/d\"").unwrap();
        assert_eq!(old.plan, Plan::default());
        let mut cfg = Config::new(vec![]).unwrap();
        cfg.drive = Some(DriveConfig::default());
        cfg.plan = Plan {
            onboarded: true,
            settled: false,
            style: Style::Exam,
            areas: vec![Area {
                name: "CS 101".into(),
                emphasis: Emphasis::Most,
                exam: NaiveDate::from_ymd_opt(2027, 4, 21),
            }],
            aside: vec![Area {
                name: "BIO 110".into(),
                emphasis: Emphasis::Normal,
                exam: NaiveDate::from_ymd_opt(2027, 4, 23),
            }],
        };
        let text = toml::to_string_pretty(&cfg).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap().plan, cfg.plan);
    }

    #[test]
    fn makes_windows_paths_plain() {
        let plain = |p: &str| plain_path(p.into()).to_string_lossy().to_string();
        assert_eq!(
            plain(r"\\?\G:\My Drive\GoodNotes"),
            r"G:\My Drive\GoodNotes"
        );
        assert_eq!(plain(r"\\?\UNC\nas\notes"), r"\\nas\notes");
        assert_eq!(plain("/home/me/notes"), "/home/me/notes");
    }
}
