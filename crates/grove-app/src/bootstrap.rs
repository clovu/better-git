//! Application bootstrap wiring concrete `grove-store` and `grove-git` adapters
//! into `grove-core` services and `grove-ui` state (`docs/02-architecture.md` §4.6).

use std::sync::Arc;

use grove_core::model::{GitVersion, Preferences};
use grove_core::port::GitEnvironment as _;
use grove_core::service::PreferencesService;
use grove_git::SystemGitEnvironment;
use grove_store::{AppPaths, TomlPreferencesStore};
use grove_theme::load::load_user_themes_dir;
use grove_theme::{Appearance, ThemeSet, audit_theme_contrast, builtin_theme_set};
use grove_ui::AppState;

use crate::logging::init_logging;

/// Prepared application context prior to launching the GPUI event loop.
pub struct BootstrappedContext {
    pub paths: AppPaths,
    pub preferences_service: PreferencesService,
    pub preferences: Preferences,
    pub theme_set: ThemeSet,
    pub git_version: Option<GitVersion>,
    pub corrupt_settings_notice: Option<String>,
}

impl BootstrappedContext {
    /// Convert into `grove_ui::AppState` once the initial OS appearance is known.
    pub fn into_app_state(self, initial_appearance: Appearance) -> AppState {
        AppState::new(
            self.preferences_service,
            self.preferences,
            self.theme_set,
            initial_appearance,
            self.git_version,
        )
    }
}

/// Discover paths, load preferences, initialize logging, load built-in + user
/// themes, and probe the system `git` binary (`NFR-REL-03`).
pub fn bootstrap() -> anyhow::Result<BootstrappedContext> {
    let paths = AppPaths::discover()?;
    let store = Arc::new(TomlPreferencesStore::new(paths.settings_file()));
    let preferences_service = PreferencesService::new(store);
    let loaded = preferences_service.load()?;

    init_logging(&paths, &loaded.preferences.advanced.log_level);

    if let Some(reason) = &loaded.recovered_from_corrupt_file {
        tracing::warn!(
            reason = %reason,
            "recovered from corrupt settings.toml using default preferences"
        );
    }

    let mut theme_set = builtin_theme_set();
    for err in load_user_themes_dir(&paths.themes_dir(), &mut theme_set) {
        tracing::warn!(error = %err, "skipping invalid user theme file");
    }
    for theme in theme_set.iter() {
        let issues = audit_theme_contrast(theme);
        if !issues.is_empty() {
            tracing::warn!(
                theme = %theme.name,
                issue_count = issues.len(),
                "theme has contrast pairs below WCAG AA thresholds"
            );
        }
    }

    let git_env = SystemGitEnvironment::new();
    let git_version = match git_env.detect_git_version() {
        Ok(ver) => {
            if !ver.meets_recommended() {
                tracing::warn!(
                    detected = %ver,
                    recommended = %GitVersion::MINIMUM_RECOMMENDED,
                    "detected git version is older than recommended; conflict previews will degrade gracefully"
                );
            } else {
                tracing::info!(git_version = %ver, "detected host git installation");
            }
            Some(ver)
        }
        Err(err) => {
            tracing::warn!(error = %err, "git executable not detected; write operations unavailable");
            None
        }
    };

    Ok(BootstrappedContext {
        paths,
        preferences_service,
        preferences: loaded.preferences,
        theme_set,
        git_version,
        corrupt_settings_notice: loaded.recovered_from_corrupt_file,
    })
}
