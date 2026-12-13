//! Bridge from `grove_theme::Theme` tokens to `gpui-kit`'s global `Theme`
//! (`docs/02-architecture.md` §4.5).
//!
//! Crucial invariant verified in M0 spike (S0-2):
//! `gpui_kit::component::Theme::change(mode, ..)` reloads the default registered
//! palette for `mode` and overwrites `ThemeColor`. Grove therefore calls
//! `Theme::change(mode, ..)` FIRST and immediately applies Grove's token
//! overrides inside `Theme::update(cx, ..)`.

use gpui_kit::component::{Theme as KitTheme, ThemeMode as KitThemeMode};
use gpui_kit::{App, Hsla, Pixels, Rgba as GpuiRgba, SharedString, Window, WindowAppearance, px};
use grove_core::model::AppearanceMode;
use grove_theme::{Appearance, Rgba, Theme as GroveTheme, ThemeModePreference};

/// Convert `grove_core::model::AppearanceMode` to `grove_theme::ThemeModePreference`.
pub const fn to_theme_mode_pref(mode: AppearanceMode) -> ThemeModePreference {
    match mode {
        AppearanceMode::System => ThemeModePreference::System,
        AppearanceMode::Light => ThemeModePreference::Light,
        AppearanceMode::Dark => ThemeModePreference::Dark,
    }
}

/// Convert GPUI's `WindowAppearance` into Grove's `Appearance`.
pub const fn from_window_appearance(appearance: WindowAppearance) -> Appearance {
    match appearance {
        WindowAppearance::Light | WindowAppearance::VibrantLight => Appearance::Light,
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Appearance::Dark,
    }
}

/// Convert a `grove_theme::Rgba` color into GPUI `Hsla`.
pub fn to_hsla(c: Rgba) -> Hsla {
    let (r, g, b, a) = c.to_f32_rgba();
    Hsla::from(GpuiRgba { r, g, b, a })
}

/// Apply a resolved `grove_theme::Theme` onto `gpui-kit`'s global theme.
///
/// When `translucency` is `false`, translucent surface tokens (`bg.sidebar`)
/// fall back to their opaque equivalents (`docs/03-ui-design.md` §5.2).
pub fn apply_grove_theme(
    grove_theme: &GroveTheme,
    translucency: bool,
    code_font_size: u16,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    let kit_mode = match grove_theme.appearance {
        Appearance::Light => KitThemeMode::Light,
        Appearance::Dark => KitThemeMode::Dark,
    };

    // Step 1: Switch gpui-kit's base mode first (resets base tokens for light/dark).
    KitTheme::change(kit_mode, window, cx);

    // Step 2: Override semantic tokens, typography, and radii with Grove's palette.
    let c = &grove_theme.colors;
    let sidebar_bg = if translucency {
        c.bg_sidebar
    } else {
        c.bg_sidebar.as_opaque()
    };
    let titlebar_bg = sidebar_bg;

    let body_font_px: Pixels = px(grove_theme.typography.body_size);
    let mono_font_px: Pixels = px(f32::from(code_font_size));
    let control_radius: Pixels = px(grove_theme.metrics.control_radius);
    let overlay_radius: Pixels = px(grove_theme.metrics.overlay_radius);
    let mono_family = SharedString::from(grove_theme.typography.mono_font_family.clone());

    KitTheme::update(cx, |kit| {
        kit.font_size = body_font_px;
        kit.mono_font_size = mono_font_px;
        kit.mono_font_family = mono_family;
        kit.radius = control_radius;
        kit.radius_lg = overlay_radius;

        kit.colors.background = to_hsla(c.bg_card);
        kit.colors.foreground = to_hsla(c.fg_primary);
        kit.colors.muted = to_hsla(c.bg_muted);
        kit.colors.muted_foreground = to_hsla(c.fg_secondary);
        kit.colors.border = to_hsla(c.border_default);
        kit.colors.input = to_hsla(c.border_strong);
        kit.colors.ring = to_hsla(c.focus_ring);

        kit.colors.primary = to_hsla(c.accent_default);
        kit.colors.primary_hover = to_hsla(c.accent_hover);
        kit.colors.primary_active = to_hsla(c.accent_active);
        kit.colors.primary_foreground = to_hsla(c.fg_on_accent);
        // GPUI Kit resolves primary buttons separately from the base accent.
        kit.colors.button_primary = to_hsla(c.accent_default);
        kit.colors.button_primary_hover = to_hsla(c.accent_hover);
        kit.colors.button_primary_active = to_hsla(c.accent_active);
        kit.colors.button_primary_foreground = to_hsla(c.fg_on_accent);

        kit.colors.secondary = to_hsla(c.bg_control);
        kit.colors.secondary_hover = to_hsla(c.bg_hover);
        kit.colors.secondary_active = to_hsla(c.bg_active);
        kit.colors.secondary_foreground = to_hsla(c.fg_primary);

        kit.colors.accent = to_hsla(c.accent_subtle);
        kit.colors.accent_foreground = to_hsla(c.fg_primary);

        kit.colors.popover = to_hsla(c.bg_elevated);
        kit.colors.popover_foreground = to_hsla(c.fg_primary);
        kit.colors.overlay = to_hsla(c.bg_overlay);

        kit.colors.sidebar = to_hsla(sidebar_bg);
        kit.colors.sidebar_foreground = to_hsla(c.fg_primary);
        kit.colors.sidebar_border = to_hsla(c.border_default);
        kit.colors.sidebar_accent = to_hsla(c.accent_subtle);
        kit.colors.sidebar_accent_foreground = to_hsla(c.fg_primary);

        kit.colors.title_bar = to_hsla(titlebar_bg);
        kit.colors.title_bar_border = to_hsla(c.border_default);

        kit.colors.tab_bar = to_hsla(c.bg_muted);
        kit.colors.tab = to_hsla(c.bg_muted);
        kit.colors.tab_active = to_hsla(c.bg_card);
        kit.colors.tab_active_foreground = to_hsla(c.fg_primary);
        kit.colors.tab_foreground = to_hsla(c.fg_secondary);

        kit.colors.list = to_hsla(c.bg_card);
        kit.colors.list_hover = to_hsla(c.bg_hover);
        kit.colors.list_active = to_hsla(c.accent_subtle);
        kit.colors.list_active_border = to_hsla(c.accent_default);

        kit.colors.success = to_hsla(c.status_success);
        kit.colors.warning = to_hsla(c.status_warning);
        kit.colors.danger = to_hsla(c.status_danger);
    });
}
