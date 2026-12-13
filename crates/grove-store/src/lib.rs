//! Storage adapter implementing `grove-core` ports (`docs/04-storage-model.md`).

pub mod db;
pub mod paths;
pub mod prefs;

pub use db::{MAX_WRITE_BATCH_ROWS, SqliteStore};
pub use paths::AppPaths;
pub use prefs::TomlPreferencesStore;
