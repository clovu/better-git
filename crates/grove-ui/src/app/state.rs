//! Global UI state (`AppState`) holding core services, preferences, theme set,
//! and command registry (`docs/02-architecture.md` §4.5).

use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Global, Window};
use grove_core::I18n;
use grove_core::model::{AppearanceMode, GitVersion, Preferences, UiDensity};
use grove_core::service::PreferencesService;
use grove_theme::{Appearance, Density, Theme, ThemeSet, grove_light, resolve_theme};

use crate::app::commands::CommandRegistry;
use crate::platform::system_reduce_transparency;
use crate::theme::{apply_grove_theme, from_window_appearance, to_theme_mode_pref};

/// Global application state stored in GPUI's `App` context.
pub struct AppState {
    pub preferences_service: PreferencesService,
    pub prefs: Preferences,
    pub theme_set: ThemeSet,
    pub active_theme: Theme,
    pub system_appearance: Appearance,
    pub i18n: I18n,
    pub commands: Arc<CommandRegistry>,
    pub git_version: Option<GitVersion>,
    pub zoom_percent: u16,
}

impl Global for AppState {}

impl AppState {
    pub fn new(
        preferences_service: PreferencesService,
        prefs: Preferences,
        theme_set: ThemeSet,
        system_appearance: Appearance,
        git_version: Option<GitVersion>,
    ) -> Self {
        let active_theme = resolve_active(&theme_set, &prefs, system_appearance);
        Self {
            preferences_service,
            prefs,
            theme_set,
            active_theme,
            system_appearance,
            i18n: I18n::default(),
            commands: Arc::new(CommandRegistry::new()),
            git_version,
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
        let (service, snapshot) = {
            let state = cx.global_mut::<Self>();
            mutate(&mut state.prefs);
            (state.preferences_service.clone(), state.prefs.clone())
        };

        Self::sync_theme(window, cx);

        cx.background_spawn(async move {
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
