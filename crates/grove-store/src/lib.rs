//! Storage adapter implementing `grove-core` ports (`docs/04-storage-model.md`).

pub mod paths;
pub mod prefs;

pub use paths::AppPaths;
pub use prefs::TomlPreferencesStore;
