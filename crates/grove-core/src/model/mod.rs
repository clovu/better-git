//! Domain models shared across services and UI.

pub mod command;
pub mod prefs;
pub mod repo;

pub use command::{CommandCategory, CommandDescriptor, FocusArea, WorkspaceMode};
pub use prefs::{
    AdvancedPreferences, AppearanceMode, AppearancePreferences, DiffLayoutPreference,
    DiffPreferences, DiffScopePreference, GeneralPreferences, GitPreferences, IgnoreWhitespace,
    Preferences, PullStrategy, UiDensity,
};
pub use repo::{GitVersion, RepoHandle};
