//! Application bootstrap wiring concrete `grove-store` and `grove-git` adapters
//! into `grove-core` services and `grove-ui` state (`docs/02-architecture.md` §4.6).

use std::path::PathBuf;
use std::sync::Arc;

use grove_core::model::{CommandUsage, GitVersion, Preferences, RecentRepo, SessionTabsState};
use grove_core::port::GitEnvironment as _;
use grove_core::service::{ChangesService, HistoryService, PreferencesService, RepoService};
use grove_git::{CliWriter, Git2Reader, NotifyWatcher, SystemGitEnvironment};
use grove_store::{AppPaths, SqliteStore, TomlPreferencesStore};
use grove_theme::load::load_user_themes_dir;
use grove_theme::{Appearance, ThemeSet, audit_theme_contrast, builtin_theme_set};
use grove_ui::{AppInit, AppState};

use crate::logging::init_logging;

/// Prepared application context prior to launching the GPUI event loop.
pub struct BootstrappedContext {
    pub paths: AppPaths,
    pub preferences_service: PreferencesService,
    pub repo_service: RepoService,
    pub history_service: HistoryService,
    pub changes_service: ChangesService,
    pub preferences: Preferences,
    pub theme_set: ThemeSet,
    pub git_version: Option<GitVersion>,
    pub recent_repos: Vec<RecentRepo>,
    pub command_usage: Vec<CommandUsage>,
    pub initial_session_tabs: SessionTabsState,
    pub corrupt_settings_notice: Option<String>,
}

impl BootstrappedContext {
    /// Convert into `grove_ui::AppState` once the initial OS appearance is known.
    pub fn into_app_state(
        self,
        initial_appearance: Appearance,
        cli_repo_path: Option<PathBuf>,
    ) -> AppState {
        AppState::new(AppInit {
            keymap_path: self.paths.keymap_file(),
            preferences_service: self.preferences_service,
            repo_service: self.repo_service,
            history_service: self.history_service,
            changes_service: self.changes_service,
            prefs: self.preferences,
            theme_set: self.theme_set,
            system_appearance: initial_appearance,
            git_version: self.git_version,
            recent_repos: self.recent_repos,
            command_usage: self.command_usage,
            initial_session_tabs: self.initial_session_tabs,
            cli_repo_path,
        })
    }
}

/// Discover paths, load preferences, initialize logging, open SQLite state/cache
/// pools, load built-in + user themes, and probe the system `git` binary (`NFR-REL-03`).
pub fn bootstrap() -> anyhow::Result<BootstrappedContext> {
    let paths = AppPaths::discover()?;
    let prefs_store = Arc::new(TomlPreferencesStore::new(paths.settings_file()));
    let preferences_service = PreferencesService::new(prefs_store);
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

    let git_env = Arc::new(SystemGitEnvironment::new());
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

    let sqlite_store = Arc::new(SqliteStore::open(paths.database_file())?);
    let git_reader = Arc::new(Git2Reader::new());
    let repo_service = RepoService::new(
        git_env,
        Arc::new(NotifyWatcher),
        sqlite_store.clone(),
        sqlite_store.clone(),
    );
    let history_service = HistoryService::new(git_reader.clone(), sqlite_store);
    let changes_service = ChangesService::new(git_reader, Arc::new(CliWriter::default()));

    let recent_repos = repo_service.list_recent_repos().unwrap_or_else(|err| {
        tracing::warn!(error = %err, "failed to load recent repositories on startup");
        Vec::new()
    });
    let command_usage = repo_service.list_command_usage().unwrap_or_else(|err| {
        tracing::warn!(error = %err, "failed to load command usage on startup");
        Vec::new()
    });
    let initial_session_tabs = repo_service.load_session_tabs().unwrap_or_else(|err| {
        tracing::warn!(error = %err, "failed to load session tabs on startup");
        SessionTabsState::default()
    });

    Ok(BootstrappedContext {
        paths,
        preferences_service,
        repo_service,
        history_service,
        changes_service,
        preferences: loaded.preferences,
        theme_set,
        git_version,
        recent_repos,
        command_usage,
        initial_session_tabs,
        corrupt_settings_notice: loaded.recovered_from_corrupt_file,
    })
}
