//! Application use cases exposed to the UI layer.

pub mod changes;
pub mod history;
pub mod repo;

use std::sync::Arc;

use crate::error::{Error, Result};
use crate::model::Preferences;
use crate::port::{LoadedPreferences, PreferencesStore};

pub use changes::ChangesService;
pub use history::{HistoryService, InitialHistoryState};
pub use repo::{OpenedRepository, RepoService, command_frecency_bonus};

pub const MIN_CODE_FONT_SIZE: u16 = 9;
pub const MAX_CODE_FONT_SIZE: u16 = 24;

/// Use case validating and persisting user preferences.
#[derive(Clone)]
pub struct PreferencesService {
    store: Arc<dyn PreferencesStore>,
}

impl PreferencesService {
    pub fn new(store: Arc<dyn PreferencesStore>) -> Self {
        Self { store }
    }

    pub fn load(&self) -> Result<LoadedPreferences> {
        let mut loaded = self.store.load()?;
        loaded.preferences.appearance.code_font_size = loaded
            .preferences
            .appearance
            .code_font_size
            .clamp(MIN_CODE_FONT_SIZE, MAX_CODE_FONT_SIZE);
        Ok(loaded)
    }

    pub fn save(&self, prefs: &Preferences) -> Result<()> {
        let size = prefs.appearance.code_font_size;
        if !(MIN_CODE_FONT_SIZE..=MAX_CODE_FONT_SIZE).contains(&size) {
            return Err(Error::Config {
                message: format!(
                    "code_font_size {size} out of bounds ({MIN_CODE_FONT_SIZE}..={MAX_CODE_FONT_SIZE})"
                ),
            });
        }
        self.store.save(prefs)
    }
}
