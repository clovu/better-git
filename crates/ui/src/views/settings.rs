//! Settings window (`⌘,`, `docs/03-ui-design.md` §3.12).

use app_core::model::{AppearanceMode, UiDensity};
use app_core::service::{MAX_CODE_FONT_SIZE, MIN_CODE_FONT_SIZE};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div, px,
};
use gpui_kit::{InteractiveElement as _, StatefulInteractiveElement as _, WindowOptions, size};

use crate::app::AppState;
use crate::theme::to_hsla;
use crate::widgets::{button, segment, segments};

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
                &theme,
                "mode-system",
                i18n.t("settings.appearance.mode.system"),
                current == AppearanceMode::System,
            )
            .on_click(move |_, window, cx| {
                AppState::set_appearance_mode(AppearanceMode::System, Some(window), cx);
                let _ = v_sys.update(cx, |_, cx| cx.notify());
            });

            let btn_light = mode_button(
                &theme,
                "mode-light",
                i18n.t("settings.appearance.mode.light"),
                current == AppearanceMode::Light,
            )
            .on_click(move |_, window, cx| {
                AppState::set_appearance_mode(AppearanceMode::Light, Some(window), cx);
                let _ = v_light.update(cx, |_, cx| cx.notify());
            });

            let btn_dark = mode_button(
                &theme,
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
                segments(&theme)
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
                &theme,
                "density-comfortable",
                i18n.t("settings.appearance.density.comfortable"),
                current == UiDensity::Comfortable,
            )
            .on_click(move |_, window, cx| {
                AppState::set_density(UiDensity::Comfortable, Some(window), cx);
                let _ = v_comf.update(cx, |_, cx| cx.notify());
            });

            let btn_comp = mode_button(
                &theme,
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
                segments(&theme).child(btn_comf).child(btn_comp),
            )
        };

        let font_size_row = {
            let size_val = prefs.code_font_size;
            let v_dec = view_weak.clone();
            let v_inc = view_weak.clone();

            let dec = button("font-dec")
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

            let inc = button("font-inc")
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

fn mode_button(theme: &app_theme::Theme, id: &'static str, label: &str, active: bool) -> Button {
    segment(id, label.to_owned(), active, theme)
}

fn setting_row(
    label: &str,
    theme: &app_theme::Theme,
    control: impl IntoElement,
) -> impl IntoElement {
    h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .px(px(10.0))
        .py(px(8.0))
        .border_b_1()
        .border_color(to_hsla(theme.colors.border_default))
        .child(
            div()
                .text_size(px(theme.typography.body_size))
                .text_color(to_hsla(theme.colors.fg_primary))
                .child(SharedString::from(label.to_string())),
        )
        .child(control)
}

/// Window with a persistent category rail.
struct Settings {
    focus: gpui_kit::FocusHandle,
    owner: gpui_kit::AnyWindowHandle,
    page: usize,
    appearance: gpui_kit::Entity<AppearanceSettingsView>,
    error: Option<String>,
}
use app_core::model::{DiffLayoutPreference, IgnoreWhitespace, Preferences, PullStrategy};
impl Settings {
    fn close(
        &mut self,
        _: &crate::keymap::CloseRepositoryTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // AppKit reports the change of key window asynchronously. Let GPUI
        // process it before removing the settings window from its registry.
        if !window.is_window_active()
            || self
                .owner
                .update(cx, |_, owner, _| owner.activate_window())
                .is_err()
        {
            window.remove_window();
            return;
        }
        cx.observe_window_activation(window, |_, window, _| {
            if !window.is_window_active() {
                window.remove_window();
            }
        })
        .detach();
    }

    fn choice(
        cx: &Context<Self>,
        id: &'static str,
        label: &str,
        current: String,
        change: fn(&mut Preferences),
    ) -> impl IntoElement {
        let weak = cx.weak_entity();
        setting_row(
            label,
            &AppState::global(cx).active_theme,
            button(id).label(current).on_click(move |_, w, cx| {
                AppState::update_preferences(Some(w), cx, change);
                let _ = weak.update(cx, |_, cx| cx.notify());
            }),
        )
    }
    fn open_file(&mut self, keymap: bool, cx: &mut Context<Self>) {
        let path = AppState::global(cx).keymap_path.clone();
        self.error = launch_settings_file(&path, keymap)
            .err()
            .map(|e| e.to_string());
        cx.notify();
    }
}
fn launch_settings_file(path: &std::path::Path, keymap: bool) -> std::io::Result<()> {
    use std::io::Write;
    if keymap {
        match std::fs::File::create_new(path) {
            Ok(mut file) => file.write_all(b"{\n  \"bindings\": []\n}\n")?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
    }
    let mut cmd = std::process::Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    });
    if keymap && cfg!(target_os = "macos") {
        cmd.arg("-t");
    }
    cmd.arg(if keymap {
        path
    } else {
        path.parent().unwrap_or(path)
    })
    .spawn()?;
    Ok(())
}
impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = AppState::global(cx);
        let prefs = &app.prefs;
        let theme = &app.active_theme;
        let mut rail = v_flex()
            .h_full()
            .w(px(170.))
            .p(px(12.))
            .gap(px(4.))
            .bg(to_hsla(theme.colors.bg_sidebar.as_opaque()));
        for (ix, label) in ["Appearance", "Git", "Diff", "Key Bindings", "Advanced"]
            .into_iter()
            .enumerate()
        {
            let b = button(("settings-category", ix))
                .ghost()
                .toggled(ix == self.page)
                .w_full()
                .h(px(32.))
                .justify_start()
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.page == ix {
                        return;
                    }
                    this.page = ix;
                    this.error = None;
                    cx.notify();
                }));
            rail = rail.child(if ix == self.page {
                b.bg(to_hsla(theme.colors.accent_subtle))
                    .text_color(to_hsla(theme.colors.accent_default))
            } else {
                b
            });
        }
        let mut panel = v_flex()
            .id("settings-panel")
            .p(px(22.))
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .gap(px(12.));
        let choice = Self::choice;
        panel = match self.page {
            0 => panel.child(self.appearance.clone()),
            1 => {
                let version = app.git_version.as_ref().map_or_else(
                    || "Git not detected".to_string(),
                    |v| format!("Git {v} · uses repository hooks and signing settings"),
                );
                let tools = "Custom app names can be set under [git] in settings.toml.";
                panel
                    .child(version)
                    .child(choice(
                        cx,
                        "terminal",
                        "Terminal (macOS)",
                        prefs.git.terminal.clone(),
                        |p| {
                            p.git.terminal = if p.git.terminal == "Terminal" {
                                "iTerm"
                            } else {
                                "Terminal"
                            }
                            .into();
                        },
                    ))
                    .child(choice(
                        cx,
                        "editor",
                        "Editor (macOS)",
                        prefs.git.editor.clone(),
                        |p| {
                            p.git.editor = match p.git.editor.as_str() {
                                "Visual Studio Code" => "Zed",
                                "Zed" => "Cursor",
                                _ => "Visual Studio Code",
                            }
                            .into();
                        },
                    ))
                    .child(tools)
                    .child(choice(
                        cx,
                        "history-avatars",
                        "GitHub avatars in History",
                        if prefs.git.history_avatars { "On" } else { "Off" }.into(),
                        |p| p.git.history_avatars = !p.git.history_avatars,
                    ))
                    .child("For GitHub and local repositories, send visible participants’ commit emails to GitHub to load avatars.")
                    .child(choice(
                        cx,
                        "pull",
                        "Default pull strategy",
                        format!("{:?}", prefs.git.default_pull),
                        |p| {
                            p.git.default_pull = match p.git.default_pull {
                                PullStrategy::Merge => PullStrategy::Rebase,
                                PullStrategy::Rebase => PullStrategy::FfOnly,
                                _ => PullStrategy::Merge,
                            };
                        },
                    ))
                    .child(choice(
                        cx, "auto-fetch", "Fetch when opening a repository",
                        if prefs.git.fetch_on_open { "On" } else { "Off" }.into(),
                        |p| p.git.fetch_on_open = !p.git.fetch_on_open,
                    ))
                    .child(choice(
                        cx, "prune", "Prune stale tracking refs on fetch",
                        if prefs.git.prune_on_fetch { "On" } else { "Off" }.into(),
                        |p| p.git.prune_on_fetch = !p.git.prune_on_fetch,
                    ))
            }
            2 => {
                let diff = &prefs.diff;
                panel
                    .child("Defaults for new tabs")
                    .child(choice(
                        cx,
                        "layout",
                        "Layout",
                        format!("{:?}", diff.layout),
                        |p| {
                            p.diff.layout = match p.diff.layout {
                                DiffLayoutPreference::Unified => DiffLayoutPreference::SideBySide,
                                _ => DiffLayoutPreference::Unified,
                            };
                        },
                    ))
                    .child(choice(
                        cx,
                        "whitespace",
                        "Ignore whitespace",
                        format!("{:?}", diff.ignore_whitespace),
                        |p| {
                            p.diff.ignore_whitespace = match p.diff.ignore_whitespace {
                                IgnoreWhitespace::None => IgnoreWhitespace::Changes,
                                IgnoreWhitespace::Changes => IgnoreWhitespace::Eol,
                                IgnoreWhitespace::Eol => IgnoreWhitespace::All,
                                _ => IgnoreWhitespace::None,
                            };
                        },
                    ))
                    .child(choice(
                        cx,
                        "context",
                        "Context lines",
                        diff.context_lines.to_string(),
                        |p| {
                            p.diff.context_lines = match p.diff.context_lines {
                                3 => 5,
                                5 => 10,
                                10 => 20,
                                _ => 3,
                            };
                        },
                    ))
            }
            3 => {
                if let Some(e) = &app.keymap_error {
                    panel = panel.child(e.clone());
                }
                let example = r#"{ "bindings": [{ "key": "cmd-g t", "action": "better_git::OpenTerminal", "context": "BetterGitShell && !Input" }] }"#;
                let edit = button("edit-keymap")
                    .label("Open keymap.json")
                    .on_click(cx.listener(|this, _, _, cx| this.open_file(true, cx)));
                let names = app
                    .commands
                    .commands()
                    .iter()
                    .map(|entry| div().child(entry.instantiate_action().name()));
                panel
                    .child("Edit keymap.json, then restart Better Git.")
                    .child("Later entries override defaults. Use null to unbind a shortcut.")
                    .child(app.keymap_path.display().to_string())
                    .child(edit)
                    .child(example)
                    .children(names)
            }
            _ => {
                let level = prefs.advanced.log_level.clone();
                let restore = if prefs.general.reopen_tabs {
                    "On"
                } else {
                    "Off"
                };
                let open = button("data-dir")
                    .label("Show data directory")
                    .on_click(cx.listener(|this, _, _, cx| this.open_file(false, cx)));
                panel
                    .child(choice(
                        cx,
                        "level",
                        "Log level (restart required)",
                        level,
                        |p| {
                            p.advanced.log_level = match p.advanced.log_level.as_str() {
                                "info" => "debug",
                                "debug" => "warn",
                                _ => "info",
                            }
                            .into();
                        },
                    ))
                    .child(choice(
                        cx,
                        "reopen",
                        "Restore tabs on startup",
                        restore.into(),
                        |p| {
                            p.general.reopen_tabs = !p.general.reopen_tabs;
                        },
                    ))
                    .child(open)
            }
        };
        if let Some(err) = &self.error {
            panel = panel.child(err.clone());
        }
        v_flex()
            .id("settings-window")
            .track_focus(&self.focus)
            .role(gpui_kit::Role::Group)
            .aria_label("Better Git Settings")
            .on_action(cx.listener(Self::close))
            .size_full()
            .child(
                gpui_kit::component::TitleBar::new()
                    .bg(to_hsla(theme.colors.bg_muted))
                    .child(crate::widgets::heading(theme).child("Better Git Settings")),
            )
            .child(
                h_flex()
                    .w_full()
                    .min_h_0()
                    .flex_1()
                    .items_start()
                    .bg(to_hsla(theme.colors.bg_card))
                    .text_color(to_hsla(theme.colors.fg_primary))
                    .child(rail)
                    .child(panel),
            )
    }
}
pub fn open_settings_dialog(window: &mut Window, cx: &mut App) {
    let owner = window.window_handle();
    crate::windows::open_or_activate(
        cx,
        |cx| WindowOptions {
            window_min_size: Some(size(px(650.), px(410.))),
            ..crate::platform::centered_window(Some(window), size(px(740.), px(480.)), cx)
        },
        move |window, cx| {
            window.set_window_title("Better Git Settings");
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            cx.new(|cx| Settings {
                owner,
                focus,
                page: 0,
                appearance: cx.new(|_| AppearanceSettingsView::new()),
                error: None,
            })
        },
    );
}
