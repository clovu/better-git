//! Standard filesystem locations for configuration, database, themes, and logs
//! (`docs/04-storage-model.md` §2).

use std::path::{Path, PathBuf};

use app_core::Error;
#[cfg(target_os = "macos")]
use directories::BaseDirs;
use directories::ProjectDirs;

/// Resolved application directories for Better Git.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
}

impl AppPaths {
    /// Resolve platform-standard directories for Better Git.
    pub fn discover() -> app_core::Result<Self> {
        #[cfg(target_os = "macos")]
        if let Some(base) = BaseDirs::new() {
            let home = base.home_dir();
            let library = home.join("Library");
            let support = library.join("Application Support");
            let data_dir = existing_app_path(support.join("Better Git"), support.join("Grove"))?;
            let log_dir = library.join("Logs").join("Better Git");
            return Ok(Self { data_dir, log_dir });
        }

        let proj =
            ProjectDirs::from("dev", "better-git", "Better Git").ok_or_else(|| Error::Storage {
                message: "failed to determine user home / application directories".to_string(),
            })?;
        let legacy_proj =
            ProjectDirs::from("dev", "grove", "Grove").ok_or_else(|| Error::Storage {
                message: "failed to determine previous application directories".to_string(),
            })?;
        let data_dir = existing_app_path(
            proj.config_dir().to_path_buf(),
            legacy_proj.config_dir().to_path_buf(),
        )?;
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
        let current = self.data_dir.join("better-git.db");
        let legacy = self.data_dir.join("grove.db");
        if !current.exists() && legacy.exists() {
            return legacy;
        }
        current
    }

    pub fn log_file(&self) -> PathBuf {
        self.log_dir.join("better-git.log")
    }
}

/// Keep the existing directory in place so SQLite can open its WAL alongside the database.
fn existing_app_path(current: PathBuf, legacy: PathBuf) -> app_core::Result<PathBuf> {
    let exists = |path: &Path| {
        path.try_exists().map_err(|err| Error::Storage {
            message: format!("failed to check application path {}: {err}", path.display()),
        })
    };
    if !exists(&current)? && exists(&legacy)? {
        return Ok(legacy);
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_existing_grove_data_and_prefers_better_git_if_present() {
        let root = tempfile::tempdir().unwrap();
        let current = root.path().join("Better Git");
        let legacy = root.path().join("Grove");
        assert_eq!(
            existing_app_path(current.clone(), legacy.clone()).unwrap(),
            current
        );

        std::fs::create_dir(&legacy).unwrap();
        let old_db = legacy.join("grove.db");
        std::fs::File::create(&old_db).unwrap();
        let data_dir = existing_app_path(current.clone(), legacy.clone()).unwrap();
        assert_eq!(data_dir, legacy);
        assert_eq!(AppPaths::from_root(data_dir).database_file(), old_db);

        std::fs::create_dir(&current).unwrap();
        let data_dir = existing_app_path(current.clone(), legacy).unwrap();
        assert_eq!(
            AppPaths::from_root(data_dir).database_file(),
            current.join("better-git.db")
        );
    }
}
