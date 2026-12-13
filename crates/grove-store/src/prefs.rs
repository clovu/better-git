//! Comment-preserving `settings.toml` persistence (`docs/04-storage-model.md` §4).
//!
//! Rules enforced:
//! - Missing file returns `Preferences::default()`.
//! - Corrupt TOML is never overwritten on load; defaults are returned along with
//!   a diagnostic note so the user can fix their file.
//! - Saving edits an existing document via `toml_edit`, preserving user comments,
//!   blank lines, and unknown keys.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use grove_core::model::Preferences;
use grove_core::port::{LoadedPreferences, PreferencesStore};
use grove_core::{Error, Result};
use toml_edit::{DocumentMut, Item, Table, value};

/// `PreferencesStore` backed by a `settings.toml` file.
#[derive(Debug, Clone)]
pub struct TomlPreferencesStore {
    path: PathBuf,
}

impl TomlPreferencesStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl PreferencesStore for TomlPreferencesStore {
    fn load(&self) -> Result<LoadedPreferences> {
        if !self.path.exists() {
            return Ok(LoadedPreferences {
                preferences: Preferences::default(),
                unknown_keys: Vec::new(),
                recovered_from_corrupt_file: None,
            });
        }

        let raw = fs::read_to_string(&self.path).map_err(|err| Error::Storage {
            message: format!("failed to read `{}`: {err}", self.path.display()),
        })?;

        let parsed_value: toml::Value = match toml::from_str(&raw) {
            Ok(val) => val,
            Err(err) => {
                tracing::warn!(
                    path = %self.path.display(),
                    error = %err,
                    "settings.toml is corrupt; starting with defaults without overwriting"
                );
                return Ok(LoadedPreferences {
                    preferences: Preferences::default(),
                    unknown_keys: Vec::new(),
                    recovered_from_corrupt_file: Some(err.to_string()),
                });
            }
        };

        let unknown_keys = collect_unknown_keys(&parsed_value);
        if !unknown_keys.is_empty() {
            tracing::info!(
                unknown_keys = ?unknown_keys,
                "ignoring unknown keys in settings.toml"
            );
        }

        match toml::from_str::<Preferences>(&raw) {
            Ok(preferences) => Ok(LoadedPreferences {
                preferences,
                unknown_keys,
                recovered_from_corrupt_file: None,
            }),
            Err(err) => {
                tracing::warn!(
                    path = %self.path.display(),
                    error = %err,
                    "settings.toml has invalid value types; starting with defaults without overwriting"
                );
                Ok(LoadedPreferences {
                    preferences: Preferences::default(),
                    unknown_keys,
                    recovered_from_corrupt_file: Some(err.to_string()),
                })
            }
        }
    }

    fn save(&self, prefs: &Preferences) -> Result<()> {
        let mut doc = if self.path.exists() {
            let existing = fs::read_to_string(&self.path).map_err(|err| Error::Storage {
                message: format!("failed to read `{}`: {err}", self.path.display()),
            })?;
            match existing.parse::<DocumentMut>() {
                Ok(doc) => doc,
                Err(err) => {
                    return Err(Error::Config {
                        message: format!(
                            "refusing to overwrite corrupt `{}`: {err}",
                            self.path.display()
                        ),
                    });
                }
            }
        } else {
            DocumentMut::new()
        };

        write_preferences_into_doc(&mut doc, prefs);

        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|err| Error::Storage {
                message: format!("failed to create directory `{}`: {err}", parent.display()),
            })?;
        }

        fs::write(&self.path, doc.to_string()).map_err(|err| Error::Storage {
            message: format!("failed to write `{}`: {err}", self.path.display()),
        })?;

        Ok(())
    }
}

fn ensure_table<'a>(doc: &'a mut DocumentMut, section: &str) -> &'a mut Table {
    if !doc.contains_table(section) {
        let mut table = Table::new();
        table.set_implicit(false);
        doc.insert(section, Item::Table(table));
    }
    doc[section]
        .as_table_mut()
        .expect("section ensured as table above")
}

fn serialize_enum_str<T: serde::Serialize>(val: &T) -> String {
    let json = serde_json::to_value(val).expect("preference enum serializes to JSON string");
    json.as_str()
        .expect("preference enum must serialize as string")
        .to_string()
}

fn write_preferences_into_doc(doc: &mut DocumentMut, prefs: &Preferences) {
    {
        let t = ensure_table(doc, "appearance");
        t["mode"] = value(serialize_enum_str(&prefs.appearance.mode));
        t["theme_light"] = value(prefs.appearance.theme_light.as_str());
        t["theme_dark"] = value(prefs.appearance.theme_dark.as_str());
        t["density"] = value(serialize_enum_str(&prefs.appearance.density));
        t["code_font_size"] = value(i64::from(prefs.appearance.code_font_size));
        t["translucency"] = value(prefs.appearance.translucency);
    }
    {
        let t = ensure_table(doc, "general");
        t["language"] = value(prefs.general.language.as_str());
        t["reopen_tabs"] = value(prefs.general.reopen_tabs);
        t["confirm_discard"] = value(prefs.general.confirm_discard);
    }
    {
        let t = ensure_table(doc, "git");
        t["editor"] = value(prefs.git.editor.as_str());
        t["terminal"] = value(prefs.git.terminal.as_str());
        t["history_avatars"] = value(prefs.git.history_avatars);
        t["fetch_on_open"] = value(prefs.git.fetch_on_open);
        t["prune_on_fetch"] = value(prefs.git.prune_on_fetch);
        t["default_pull"] = value(serialize_enum_str(&prefs.git.default_pull));
        t["force_with_lease"] = value(prefs.git.force_with_lease);
    }
    {
        let t = ensure_table(doc, "diff");
        t["layout"] = value(serialize_enum_str(&prefs.diff.layout));
        t["scope"] = value(serialize_enum_str(&prefs.diff.scope));
        t["ignore_whitespace"] = value(serialize_enum_str(&prefs.diff.ignore_whitespace));
        t["context_lines"] = value(i64::from(prefs.diff.context_lines));
        t["tab_width"] = value(i64::from(prefs.diff.tab_width));
        t["word_wrap"] = value(prefs.diff.word_wrap);
        t["syntax_highlight"] = value(prefs.diff.syntax_highlight);
    }
    {
        let t = ensure_table(doc, "advanced");
        t["log_level"] = value(prefs.advanced.log_level.as_str());
    }
}

fn collect_unknown_keys(parsed: &toml::Value) -> Vec<String> {
    let canonical = toml::Value::try_from(Preferences::default())
        .expect("default Preferences serializes to TOML value");
    let mut unknown = BTreeSet::new();
    diff_keys("", parsed, &canonical, &mut unknown);
    unknown.into_iter().collect()
}

fn diff_keys(
    prefix: &str,
    actual: &toml::Value,
    expected: &toml::Value,
    out: &mut BTreeSet<String>,
) {
    let Some(actual_table) = actual.as_table() else {
        return;
    };
    let expected_table = expected.as_table();
    for (k, v) in actual_table {
        let path = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        match expected_table.and_then(|t| t.get(k)) {
            Some(exp_val) => diff_keys(&path, v, exp_val, out),
            None => {
                out.insert(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grove_core::model::{AppearanceMode, UiDensity};
    use tempfile::TempDir;

    #[test]
    fn round_trip_preserves_comments_and_unknown_keys() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.toml");
        let initial = "# User header comment\n\
[appearance]\n\
# Keep my custom comment\n\
mode = \"system\"\n\
future_flag = true\n\n\
[experimental]\n\
some_toggle = 42\n";
        fs::write(&path, initial).unwrap();

        let store = TomlPreferencesStore::new(&path);
        let loaded = store.load().unwrap();
        assert_eq!(loaded.preferences.appearance.mode, AppearanceMode::System);
        assert!(
            loaded
                .unknown_keys
                .contains(&"appearance.future_flag".to_string())
        );
        assert!(loaded.unknown_keys.contains(&"experimental".to_string()));

        let mut updated = loaded.preferences;
        updated.appearance.mode = AppearanceMode::Dark;
        updated.appearance.density = UiDensity::Compact;
        updated.git.editor = "Zed".into();
        updated.git.terminal = "iTerm".into();
        updated.git.history_avatars = true;
        updated.diff.context_lines = 10;
        updated.advanced.log_level = "warn".into();
        updated.general.reopen_tabs = false;
        store.save(&updated).unwrap();
        assert_eq!(store.load().unwrap().preferences, updated);

        let saved_text = fs::read_to_string(&path).unwrap();
        assert!(saved_text.contains("# User header comment"));
        assert!(saved_text.contains("# Keep my custom comment"));
        assert!(saved_text.contains("future_flag = true"));
        assert!(saved_text.contains("some_toggle = 42"));
        assert!(saved_text.contains("mode = \"dark\""));
        assert!(saved_text.contains("density = \"compact\""));
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults_and_is_never_overwritten() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.toml");
        let broken = "[appearance\nmode = ???";
        fs::write(&path, broken).unwrap();

        let store = TomlPreferencesStore::new(&path);
        let loaded = store.load().unwrap();
        assert!(loaded.recovered_from_corrupt_file.is_some());
        assert_eq!(loaded.preferences, Preferences::default());

        assert!(store.save(&loaded.preferences).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
    }
}
