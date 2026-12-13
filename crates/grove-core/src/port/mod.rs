//! Hexagonal ports implemented by `grove-git` and `grove-store`.

use std::path::Path;

use crate::error::Result;
use crate::model::{GitVersion, Preferences, RepoHandle};

/// Load outcome when reading `settings.toml`.
#[derive(Debug, Clone)]
pub struct LoadedPreferences {
    pub preferences: Preferences,
    pub unknown_keys: Vec<String>,
    pub recovered_from_corrupt_file: Option<String>,
}

/// Port for reading and writing user preferences (`settings.toml`).
pub trait PreferencesStore: Send + Sync {
    fn load(&self) -> Result<LoadedPreferences>;
    fn save(&self, prefs: &Preferences) -> Result<()>;
}

/// Port for inspecting host Git availability and opening repositories.
pub trait GitEnvironment: Send + Sync {
    fn detect_git_version(&self) -> Result<GitVersion>;
    fn discover_repo(&self, path: &Path) -> Result<RepoHandle>;
}
