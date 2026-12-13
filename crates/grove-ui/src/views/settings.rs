//! Appearance Settings dialog (`⌘,`, `docs/03-ui-design.md` §3.12).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div, px,
};
use grove_core::model::{AppearanceMode, UiDensity};
use grove_core::service::{MAX_CODE_FONT_SIZE, MIN_CODE_FONT_SIZE};

use crate::app::AppState;
use crate::theme::to_hsla;

pub struct AppearanceSettingsView;

impl AppearanceSettingsView {
    pub fn new() -> Self {
        Self
    }
}

impl Default for AppearanceSettingsView {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for AppearanceSettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = AppState::global(cx);
        let i18n = state.i18n.clone();
        let theme = state.active_theme.clone();
        let prefs = state.prefs.appearance.clone();

        let view_weak = cx.weak_entity();
        let mode_row = {
            let current = prefs.mode;
            let v_sys = view_weak.clone();
            let v_light = view_weak.clone();
            let v_dark = view_weak.clone();

            let btn_sys = mode_button(
                "mode-system",
                i18n.t("settings.appearance.mode.system"),
                current == AppearanceMode::System,
            )
            .on_click(move |_, window, cx| {
                AppState::set_appearance_mode(AppearanceMode::System, Some(window), cx);
                let _ = v_sys.update(cx, |_, cx| cx.notify());
            });

            let btn_light = mode_button(
                "mode-light",
                i18n.t("settings.appearance.mode.light"),
                current == AppearanceMode::Light,
            )
            .on_click(move |_, window, cx| {
                AppState::set_appearance_mode(AppearanceMode::Light, Some(window), cx);
                let _ = v_light.update(cx, |_, cx| cx.notify());
            });

            let btn_dark = mode_button(
                "mode-dark",
                i18n.t("settings.appearance.mode.dark"),
                current == AppearanceMode::Dark,
            )
            .on_click(move |_, window, cx| {
                AppState::set_appearance_mode(AppearanceMode::Dark, Some(window), cx);
                let _ = v_dark.update(cx, |_, cx| cx.notify());
            });

            setting_row(
                i18n.t("settings.appearance.mode"),
                &theme,
                h_flex()
                    .gap(px(6.0))
                    .child(btn_sys)
                    .child(btn_light)
                    .child(btn_dark),
            )
        };

        let density_row = {
            let current = prefs.density;
            let v_comf = view_weak.clone();
            let v_comp = view_weak.clone();

            let btn_comf = mode_button(
                "density-comfortable",
                i18n.t("settings.appearance.density.comfortable"),
                current == UiDensity::Comfortable,
            )
            .on_click(move |_, window, cx| {
                AppState::set_density(UiDensity::Comfortable, Some(window), cx);
                let _ = v_comf.update(cx, |_, cx| cx.notify());
            });

            let btn_comp = mode_button(
                "density-compact",
                i18n.t("settings.appearance.density.compact"),
                current == UiDensity::Compact,
            )
            .on_click(move |_, window, cx| {
                AppState::set_density(UiDensity::Compact, Some(window), cx);
                let _ = v_comp.update(cx, |_, cx| cx.notify());
            });

            setting_row(
                i18n.t("settings.appearance.density"),
                &theme,
                h_flex().gap(px(6.0)).child(btn_comf).child(btn_comp),
            )
        };

        let font_size_row = {
            let size_val = prefs.code_font_size;
            let v_dec = view_weak.clone();
            let v_inc = view_weak.clone();

            let dec = Button::new("font-dec")
                .small()
                .label("-")
                .on_click(move |_, window, cx| {
                    AppState::update_preferences(Some(window), cx, |p| {
                        p.appearance.code_font_size = p
                            .appearance
                            .code_font_size
                            .saturating_sub(1)
                            .max(MIN_CODE_FONT_SIZE);
                    });
                    let _ = v_dec.update(cx, |_, cx| cx.notify());
                });

            let inc = Button::new("font-inc")
                .small()
                .label("+")
                .on_click(move |_, window, cx| {
                    AppState::update_preferences(Some(window), cx, |p| {
                        p.appearance.code_font_size =
                            (p.appearance.code_font_size + 1).min(MAX_CODE_FONT_SIZE);
                    });
                    let _ = v_inc.update(cx, |_, cx| cx.notify());
                });

            setting_row(
                i18n.t("settings.appearance.code_font_size"),
                &theme,
                h_flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(dec)
                    .child(
                        div()
                            .min_w(px(40.0))
                            .text_size(px(theme.typography.body_size))
                            .text_color(to_hsla(theme.colors.fg_primary))
                            .child(SharedString::from(format!("{size_val} px"))),
                    )
                    .child(inc),
            )
        };

        let translucency_row = {
            let v_trans = view_weak;
            let sw = Switch::new("translucency-switch")
                .checked(prefs.translucency)
                .on_click(move |checked, window, cx| {
                    let next = *checked;
                    AppState::update_preferences(Some(window), cx, |p| {
                        p.appearance.translucency = next;
                    });
                    let _ = v_trans.update(cx, |_, cx| cx.notify());
                });

            setting_row(i18n.t("settings.appearance.translucency"), &theme, sw)
        };

        v_flex()
            .w_full()
            .gap(px(14.0))
            .child(
                div()
                    .text_size(px(theme.typography.secondary_size))
                    .text_color(to_hsla(theme.colors.fg_secondary))
                    .child(SharedString::from(
                        i18n.t("settings.appearance.description").to_string(),
                    )),
            )
            .child(mode_row)
            .child(density_row)
            .child(font_size_row)
            .child(translucency_row)
    }
}

fn mode_button(id: &'static str, label: &str, active: bool) -> Button {
    let btn = Button::new(id)
        .small()
        .label(SharedString::from(label.to_string()));
    if active { btn.primary() } else { btn }
}

fn setting_row(
    label: &str,
    theme: &grove_theme::Theme,
    control: impl IntoElement,
) -> impl IntoElement {
    h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(theme.metrics.control_radius))
        .bg(to_hsla(theme.colors.bg_muted))
        .child(
            div()
                .text_size(px(theme.typography.body_size))
                .text_color(to_hsla(theme.colors.fg_primary))
                .child(SharedString::from(label.to_string())),
        )
        .child(control)
}

/// Open the Appearance Settings dialog (`⌘,`).
pub fn open_settings_dialog(window: &mut Window, cx: &mut App) {
    let view = cx.new(|_| AppearanceSettingsView::new());
    let title = SharedString::from(
        AppState::global(cx)
            .i18n
            .t("settings.appearance.title")
            .to_string(),
    );
    window.open_dialog(cx, move |dialog: Dialog, _window, _cx| {
        dialog.title(title.clone()).w(px(540.0)).child(view.clone())
    });
}
