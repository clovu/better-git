//! Theme model, appearance modes, density, and registered theme sets.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::builtin::{BUILTIN_DARK_NAME, BUILTIN_LIGHT_NAME};
use crate::tokens::{Colors, Metrics, Typography};

/// Resolved light or dark appearance of a theme or the host OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    Light,
    Dark,
}

impl Appearance {
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

/// User-configured appearance mode (`settings.toml` `[appearance].mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeModePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeModePreference {
    /// Resolve the effective `Appearance` given the current system appearance.
    pub const fn resolve(self, system: Appearance) -> Appearance {
        match self {
            Self::System => system,
            Self::Light => Appearance::Light,
            Self::Dark => Appearance::Dark,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// UI spacing density (`docs/03-ui-design.md` §5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

impl Density {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }
}

/// A complete, validated Better Git theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub name: String,
    pub appearance: Appearance,
    pub colors: Colors,
    pub metrics: Metrics,
    pub typography: Typography,
}

impl Theme {
    pub fn row_height(&self, density: Density) -> f32 {
        match density {
            Density::Comfortable => self.metrics.row_height_comfortable,
            Density::Compact => self.metrics.row_height_compact,
        }
    }
}

/// Registry of available themes (built-in defaults plus optional user themes).
#[derive(Debug, Clone, Default)]
pub struct ThemeSet {
    themes: BTreeMap<String, Theme>,
}

impl ThemeSet {
    pub fn new() -> Self {
        Self {
            themes: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, theme: Theme) {
        self.themes.insert(theme.name.clone(), theme);
    }

    pub fn get(&self, name: &str) -> Option<&Theme> {
        self.themes.get(name).or_else(|| match name {
            "Grove Light" => self.themes.get(BUILTIN_LIGHT_NAME),
            "Grove Dark" => self.themes.get(BUILTIN_DARK_NAME),
            _ => None,
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = &Theme> {
        self.themes.values()
    }

    pub fn names_for(&self, appearance: Appearance) -> Vec<&str> {
        self.themes
            .values()
            .filter(|t| t.appearance == appearance)
            .map(|t| t.name.as_str())
            .collect()
    }

    pub fn len(&self) -> usize {
        self.themes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.themes.is_empty()
    }
}
