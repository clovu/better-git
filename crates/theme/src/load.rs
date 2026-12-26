//! JSON theme parsing, validation, and `extends` inheritance.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::theme::{Appearance, Theme, ThemeSet};
use crate::tokens::{Colors, Metrics, Rgba, Typography};

#[derive(Debug, Error)]
pub enum ThemeError {
    #[error("invalid JSON in theme file: {0}")]
    Json(#[from] serde_json::Error),

    #[error("failed to read theme file `{path}`: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid hex color `{value}` (expected `#RRGGBB` or `#RRGGBBAA`)")]
    InvalidColor { value: String },

    #[error("unknown color token `{token}`")]
    UnknownToken { token: String },

    #[error("missing required color token `{token}`")]
    MissingToken { token: String },

    #[error("missing `appearance` field on root theme `{name}`")]
    MissingAppearance { name: String },

    #[error("theme `{name}` extends unknown base theme `{base}`")]
    UnknownBaseTheme { name: String, base: String },

    #[error("cyclic `extends` chain detected involving theme `{name}`")]
    CyclicInheritance { name: String },
}

/// Serialized JSON representation of a theme file (`themes/*.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawThemeFile {
    pub name: String,
    #[serde(default)]
    pub appearance: Option<Appearance>,
    #[serde(default)]
    pub extends: Option<String>,
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    #[serde(default)]
    pub metrics: Option<Metrics>,
    #[serde(default)]
    pub typography: Option<Typography>,
}

/// Parse and validate a theme JSON string, optionally inheriting from `base_set`.
pub fn load_theme_from_str(
    content: &str,
    base_set: Option<&ThemeSet>,
) -> Result<Theme, ThemeError> {
    let raw: RawThemeFile = serde_json::from_str(content)?;
    resolve_raw_theme(&raw, base_set)
}

/// Resolve a `RawThemeFile` against an already-loaded `ThemeSet`.
pub fn resolve_raw_theme(
    raw: &RawThemeFile,
    base_set: Option<&ThemeSet>,
) -> Result<Theme, ThemeError> {
    let known_keys: BTreeSet<&str> = Colors::REQUIRED_KEYS.iter().copied().collect();

    let (mut merged_colors, appearance, default_metrics, default_typography) =
        if let Some(base_name) = &raw.extends {
            let base = base_set.and_then(|set| set.get(base_name)).ok_or_else(|| {
                ThemeError::UnknownBaseTheme {
                    name: raw.name.clone(),
                    base: base_name.clone(),
                }
            })?;
            (
                base.colors.to_map(),
                raw.appearance.unwrap_or(base.appearance),
                base.metrics,
                base.typography.clone(),
            )
        } else {
            let appearance = raw
                .appearance
                .ok_or_else(|| ThemeError::MissingAppearance {
                    name: raw.name.clone(),
                })?;
            (
                BTreeMap::new(),
                appearance,
                Metrics::default(),
                Typography::default(),
            )
        };

    for (token, value) in &raw.colors {
        if !known_keys.contains(token.as_str()) {
            return Err(ThemeError::UnknownToken {
                token: token.clone(),
            });
        }
        let parsed: Rgba = value.parse()?;
        merged_colors.insert(token.clone(), parsed);
    }

    let colors = Colors::from_map(&merged_colors)?;
    Ok(Theme {
        name: raw.name.clone(),
        appearance,
        colors,
        metrics: raw.metrics.unwrap_or(default_metrics),
        typography: raw.typography.clone().unwrap_or(default_typography),
    })
}

/// Resolve a batch of raw theme files (including chained `extends`) into `target_set`.
pub fn load_raw_themes_into(
    files: Vec<RawThemeFile>,
    target_set: &mut ThemeSet,
) -> Result<(), ThemeError> {
    let pending: BTreeMap<String, RawThemeFile> =
        files.into_iter().map(|f| (f.name.clone(), f)).collect();
    let mut visiting = BTreeSet::new();

    fn resolve_one(
        name: &str,
        pending: &BTreeMap<String, RawThemeFile>,
        target_set: &mut ThemeSet,
        visiting: &mut BTreeSet<String>,
    ) -> Result<(), ThemeError> {
        if target_set.get(name).is_some() {
            return Ok(());
        }
        if !visiting.insert(name.to_string()) {
            return Err(ThemeError::CyclicInheritance {
                name: name.to_string(),
            });
        }
        let raw = pending
            .get(name)
            .ok_or_else(|| ThemeError::UnknownBaseTheme {
                name: name.to_string(),
                base: name.to_string(),
            })?;
        if let Some(base_name) = &raw.extends
            && target_set.get(base_name).is_none()
        {
            if pending.contains_key(base_name) {
                resolve_one(base_name, pending, target_set, visiting)?;
            } else {
                return Err(ThemeError::UnknownBaseTheme {
                    name: raw.name.clone(),
                    base: base_name.clone(),
                });
            }
        }
        let theme = resolve_raw_theme(raw, Some(target_set))?;
        target_set.insert(theme);
        visiting.remove(name);
        Ok(())
    }

    for name in pending.keys() {
        resolve_one(name, &pending, target_set, &mut visiting)?;
    }
    Ok(())
}

/// Load all `*.json` theme files from `dir` into `target_set`.
/// Returns non-fatal per-file errors so one broken user theme does not block startup.
pub fn load_user_themes_dir(dir: &Path, target_set: &mut ThemeSet) -> Vec<ThemeError> {
    let mut errors = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return errors;
    };

    let mut raw_files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        match fs::read_to_string(&path) {
            Ok(content) => match serde_json::from_str::<RawThemeFile>(&content) {
                Ok(raw) => raw_files.push(raw),
                Err(err) => errors.push(ThemeError::Json(err)),
            },
            Err(source) => errors.push(ThemeError::Io {
                path: path.display().to_string(),
                source,
            }),
        }
    }

    for raw in raw_files {
        if let Err(err) = resolve_raw_theme(&raw, Some(target_set)).map(|t| target_set.insert(t)) {
            errors.push(err);
        }
    }
    errors
}
