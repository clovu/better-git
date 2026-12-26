//! User preferences schema matching `docs/04-storage-model.md` §4.2.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub appearance: AppearancePreferences,
    pub general: GeneralPreferences,
    pub git: GitPreferences,
    pub diff: DiffPreferences,
    pub advanced: AdvancedPreferences,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppearanceMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiDensity {
    #[default]
    Comfortable,
    Compact,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearancePreferences {
    pub mode: AppearanceMode,
    pub theme_light: String,
    pub theme_dark: String,
    pub density: UiDensity,
    pub code_font_size: u16,
    pub translucency: bool,
}

impl Default for AppearancePreferences {
    fn default() -> Self {
        Self {
            mode: AppearanceMode::System,
            theme_light: "Better Git Light".to_string(),
            theme_dark: "Better Git Dark".to_string(),
            density: UiDensity::Comfortable,
            code_font_size: 12,
            translucency: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralPreferences {
    pub language: String,
    pub reopen_tabs: bool,
    pub confirm_discard: bool,
}

impl Default for GeneralPreferences {
    fn default() -> Self {
        Self {
            language: "system".to_string(),
            reopen_tabs: true,
            confirm_discard: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullStrategy {
    #[default]
    Merge,
    Rebase,
    FfOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GitPreferences {
    pub editor: String,
    pub terminal: String,
    pub history_avatars: bool,
    pub fetch_on_open: bool,
    pub prune_on_fetch: bool,
    pub default_pull: PullStrategy,
    pub force_with_lease: bool,
}

impl Default for GitPreferences {
    fn default() -> Self {
        Self {
            editor: "Visual Studio Code".into(),
            terminal: "Terminal".into(),
            history_avatars: false,
            fetch_on_open: true,
            prune_on_fetch: false,
            default_pull: PullStrategy::Merge,
            force_with_lease: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffLayoutPreference {
    #[default]
    SideBySide,
    Unified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffScopePreference {
    #[default]
    All,
    Unstaged,
    Staged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IgnoreWhitespace {
    #[default]
    None,
    Changes,
    Eol,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiffPreferences {
    pub layout: DiffLayoutPreference,
    pub scope: DiffScopePreference,
    pub ignore_whitespace: IgnoreWhitespace,
    pub context_lines: u16,
    pub tab_width: u8,
    pub word_wrap: bool,
    pub syntax_highlight: bool,
}

impl Default for DiffPreferences {
    fn default() -> Self {
        Self {
            layout: DiffLayoutPreference::SideBySide,
            scope: DiffScopePreference::All,
            ignore_whitespace: IgnoreWhitespace::None,
            context_lines: 3,
            tab_width: 4,
            word_wrap: false,
            syntax_highlight: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancedPreferences {
    pub log_level: String,
}

impl Default for AdvancedPreferences {
    fn default() -> Self {
        Self {
            log_level: "info".to_string(),
        }
    }
}
