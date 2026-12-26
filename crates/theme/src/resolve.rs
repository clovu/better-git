//! Theme selection logic combining user preference and OS appearance.

use crate::builtin::{BUILTIN_DARK_NAME, BUILTIN_LIGHT_NAME};
use crate::theme::{Appearance, Theme, ThemeModePreference, ThemeSet};

/// Pick the active `Theme` from `set` based on user mode preference, host OS
/// appearance, and configured light/dark theme names.
///
/// Falls back to the built-in theme for that appearance if a configured name
/// does not exist in `set`.
pub fn resolve_theme<'a>(
    set: &'a ThemeSet,
    mode: ThemeModePreference,
    system_appearance: Appearance,
    preferred_light: &str,
    preferred_dark: &str,
) -> Option<&'a Theme> {
    let target = mode.resolve(system_appearance);
    let (preferred, fallback) = match target {
        Appearance::Light => (preferred_light, BUILTIN_LIGHT_NAME),
        Appearance::Dark => (preferred_dark, BUILTIN_DARK_NAME),
    };

    set.get(preferred)
        .or_else(|| set.get(fallback))
        .or_else(|| set.iter().find(|t| t.appearance == target))
}
