//! Standard filesystem locations for configuration, database, themes, and logs
//! (`docs/04-storage-model.md` §2).

use std::path::{Path, PathBuf};

use directories::{BaseDirs, ProjectDirs};
use grove_core::Error;

/// Resolved application directories for Grove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
}

impl AppPaths {
    /// Resolve platform-standard directories for Grove.
    pub fn discover() -> grove_core::Result<Self> {
        #[cfg(target_os = "macos")]
        if let Some(base) = BaseDirs::new() {
            let home = base.home_dir();
            let data_dir = home
                .join("Library")
                .join("Application Support")
                .join("Grove");
            let log_dir = home.join("Library").join("Logs").join("Grove");
            return Ok(Self { data_dir, log_dir });
        }

        let proj = ProjectDirs::from("dev", "grove", "Grove").ok_or_else(|| Error::Storage {
            message: "failed to determine user home / application directories".to_string(),
        })?;
        let data_dir = proj.config_dir().to_path_buf();
        let log_dir = proj.data_local_dir().join("logs");
        Ok(Self { data_dir, log_dir })
    }

    /// Construct paths rooted inside an explicit directory (for tests or portable runs).
    pub fn from_root(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref();
        Self {
            data_dir: root.to_path_buf(),
            log_dir: root.join("logs"),
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.data_dir.join("settings.toml")
    }

    pub fn keymap_file(&self) -> PathBuf {
        self.data_dir.join("keymap.json")
    }

    pub fn themes_dir(&self) -> PathBuf {
        self.data_dir.join("themes")
    }

    pub fn database_file(&self) -> PathBuf {
        self.data_dir.join("grove.db")
    }

    pub fn log_file(&self) -> PathBuf {
        self.log_dir.join("grove.log")
    }
}
