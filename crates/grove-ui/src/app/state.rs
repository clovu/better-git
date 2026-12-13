//! Global UI state (`AppState`) holding core services, preferences, theme set,
//! recent repositories, session tabs, and command registry (`docs/02-architecture.md` §4.5).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::{App, AppContext as _, Global, Window};
use grove_core::I18n;
use grove_core::model::{
    AppearanceMode, CommandUsage, GitVersion, Preferences, RecentRepo, SessionTabsState, UiDensity,
};
use grove_core::service::{ChangesService, HistoryService, PreferencesService, RepoService};
use grove_theme::{Appearance, Density, Theme, ThemeSet, grove_light, resolve_theme};

use crate::app::commands::CommandRegistry;
use crate::platform::system_reduce_transparency;
use crate::theme::{apply_grove_theme, from_window_appearance, to_theme_mode_pref};

/// Initial startup payload loaded before the GPUI event loop begins.
pub struct AppInit {
    pub keymap_path: PathBuf,
    pub preferences_service: PreferencesService,
    pub repo_service: RepoService,
    pub history_service: HistoryService,
    pub changes_service: ChangesService,
    pub prefs: Preferences,
    pub theme_set: ThemeSet,
    pub system_appearance: Appearance,
    pub git_version: Option<GitVersion>,
    pub recent_repos: Vec<RecentRepo>,
    pub command_usage: Vec<CommandUsage>,
    pub initial_session_tabs: SessionTabsState,
    pub cli_repo_path: Option<PathBuf>,
}

/// Global application state stored in GPUI's `App` context.
pub struct AppState {
    pub keymap_path: PathBuf,
    pub keymap_error: Option<String>,
    saves: Arc<std::sync::Mutex<u64>>,
    revision: u64,
    pub preferences_service: PreferencesService,
    pub repo_service: RepoService,
    pub history_service: HistoryService,
    pub changes_service: ChangesService,
    pub prefs: Preferences,
    pub theme_set: ThemeSet,
    pub active_theme: Theme,
    pub system_appearance: Appearance,
    pub i18n: I18n,
    pub commands: Arc<CommandRegistry>,
    pub git_version: Option<GitVersion>,
    pub recent_repos: Vec<RecentRepo>,
    pub command_usage: Vec<CommandUsage>,
    pub initial_session_tabs: SessionTabsState,
    pub cli_repo_path: Option<PathBuf>,
    pub zoom_percent: u16,
}

impl Global for AppState {}

impl AppState {
    pub fn new(init: AppInit) -> Self {
        let active_theme = resolve_active(&init.theme_set, &init.prefs, init.system_appearance);
        Self {
            keymap_path: init.keymap_path,
            keymap_error: None,
            saves: Default::default(),
            revision: 0,
            preferences_service: init.preferences_service,
            repo_service: init.repo_service,
            history_service: init.history_service,
            changes_service: init.changes_service,
            prefs: init.prefs,
            theme_set: init.theme_set,
            active_theme,
            system_appearance: init.system_appearance,
            i18n: I18n::default(),
            commands: Arc::new(CommandRegistry::new()),
            git_version: init.git_version,
            recent_repos: init.recent_repos,
            command_usage: init.command_usage,
            initial_session_tabs: init.initial_session_tabs,
            cli_repo_path: init.cli_repo_path,
            zoom_percent: 100,
        }
    }

    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn density(&self) -> Density {
        match self.prefs.appearance.density {
            UiDensity::Comfortable => Density::Comfortable,
            UiDensity::Compact => Density::Compact,
        }
    }

    pub fn effective_translucency(&self) -> bool {
        self.prefs.appearance.translucency && !system_reduce_transparency()
    }

    /// Optimistically record a command execution in memory and persist asynchronously
    /// on GPUI's background executor (`FR-SEARCH-01`).
    pub fn record_command_execution(command_id: &'static str, cx: &mut App) {
        let now_ms = unix_millis_now();
        let repo_service = {
            let state = cx.global_mut::<Self>();
            if let Some(existing) = state
                .command_usage
                .iter_mut()
                .find(|u| u.command_id == command_id)
            {
                existing.use_count = existing.use_count.saturating_add(1);
                existing.last_used_at = now_ms;
            } else {
                state.command_usage.push(CommandUsage {
                    command_id: command_id.to_string(),
                    use_count: 1,
                    last_used_at: now_ms,
                });
            }
            state.repo_service.clone()
        };

        cx.background_spawn(async move {
            if let Err(err) = repo_service.record_command_usage(command_id) {
                tracing::debug!(error = %err, command_id, "failed to persist command usage");
            }
        })
        .detach();
    }

    /// Re-resolve and apply the Grove theme to `gpui-kit`.
    pub fn sync_theme(window: Option<&mut Window>, cx: &mut App) {
        let system_appearance = window
            .as_deref()
            .map(|w| from_window_appearance(w.appearance()))
            .unwrap_or_else(|| cx.global::<Self>().system_appearance);

        let (resolved, translucency, code_font_size) = {
            let state = cx.global_mut::<Self>();
            state.system_appearance = system_appearance;
            state.active_theme =
                resolve_active(&state.theme_set, &state.prefs, state.system_appearance);
            (
                state.active_theme.clone(),
                state.effective_translucency(),
                state.prefs.appearance.code_font_size,
            )
        };

        apply_grove_theme(&resolved, translucency, code_font_size, window, cx);
    }

    /// Mutate preferences in memory, re-apply theme, and persist asynchronously
    /// on GPUI's background executor (`docs/02-architecture.md` §4.5 rule #2).
    pub fn update_preferences(
        window: Option<&mut Window>,
        cx: &mut App,
        mutate: impl FnOnce(&mut Preferences),
    ) {
        let (service, snapshot, saves, revision) = {
            let state = cx.global_mut::<Self>();
            mutate(&mut state.prefs);
            state.revision += 1;
            (
                state.preferences_service.clone(),
                state.prefs.clone(),
                state.saves.clone(),
                state.revision,
            )
        };

        Self::sync_theme(window, cx);

        cx.background_spawn(async move {
            let mut written = saves.lock().unwrap_or_else(|e| e.into_inner());
            if *written >= revision {
                return;
            }
            *written = revision;
            if let Err(err) = service.save(&snapshot) {
                tracing::warn!(error = %err, "failed to persist settings.toml");
            }
        })
        .detach();
    }

    pub fn set_appearance_mode(mode: AppearanceMode, window: Option<&mut Window>, cx: &mut App) {
        Self::update_preferences(window, cx, |prefs| {
            prefs.appearance.mode = mode;
        });
    }

    pub fn set_density(density: UiDensity, window: Option<&mut Window>, cx: &mut App) {
        Self::update_preferences(window, cx, |prefs| {
            prefs.appearance.density = density;
        });
    }
}

pub(crate) fn unix_millis_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn resolve_active(theme_set: &ThemeSet, prefs: &Preferences, system: Appearance) -> Theme {
    resolve_theme(
        theme_set,
        to_theme_mode_pref(prefs.appearance.mode),
        system,
        &prefs.appearance.theme_light,
        &prefs.appearance.theme_dark,
    )
    .cloned()
    .unwrap_or_else(grove_light)
}
