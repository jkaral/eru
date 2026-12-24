//! Where eru keeps its settings and data, and which folders it reads.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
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
    /// Minutes of inactivity that end a study session.
    #[serde(default = "default_session_gap")]
    pub session_gap_minutes: i64,
    /// How handwriting is read.
    #[serde(default)]
    pub reader: ReaderConfig,
    /// Google Drive folders to download directly (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<DriveConfig>,
}

fn default_session_gap() -> i64 {
    30
}

fn project_dirs() -> Result<ProjectDirs> {
    ProjectDirs::from("", "", "eru").context("could not find a home folder for eru's settings")
}

impl Config {
    pub fn path() -> Result<PathBuf> {
        Ok(project_dirs()?.config_dir().join("config.toml"))
    }

    pub fn default_data_dir() -> Result<PathBuf> {
        Ok(project_dirs()?.data_dir().to_path_buf())
    }

    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        let text = std::fs::read_to_string(&path).with_context(|| {
            format!(
                "no config at {} - run `eru init <notes folder>` first",
                path.display()
            )
        })?;
        Ok(toml::from_str(&text)?)
    }

    pub fn save(&self) -> Result<PathBuf> {
        let path = Self::path()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, toml::to_string_pretty(self)?)?;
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
