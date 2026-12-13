//! Main window shell: transparent macOS `TitleBar`, five-area `DockArea`,
//! `StatusBar`, system-appearance tracking, and global action dispatch
//! (`docs/03-ui-design.md` §2).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dock::{
    BasePanel, DockArea, DockLayout, DockPlacement, DockSkin, Panel, PanelEvent, panel_handle,
};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{Sizable as _, TitleBar, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, WindowBounds,
    WindowOptions, div, px, size,
};
use grove_core::model::{AppearanceMode, FocusArea, UiDensity, WorkspaceMode};

use crate::app::AppState;
use crate::keymap::{
    FocusArea1, FocusArea2, FocusArea3, FocusArea4, FocusArea5, FocusNextArea, FocusPreviousArea,
    OpenSettings, SetDensityComfortable, SetDensityCompact, SetThemeDark, SetThemeLight,
    SetThemeSystem, ShowCommandPalette, ShowShortcuts, SwitchToChanges, SwitchToHistory,
    ToggleBottomDock, ToggleLeftDock, ToggleRightDock, ToggleTranslucency, ZoomIn, ZoomOut,
    ZoomReset,
};
use crate::platform::select_window_background;
use crate::theme::to_hsla;
use crate::views::{open_command_palette, open_settings_dialog, open_shortcuts_dialog};
use crate::widgets::{render_empty_state, render_shortcut_pill};

/// Shared UI state read by dock panels during rendering.
#[derive(Clone)]
struct ShellShared {
    workspace_mode: Rc<Cell<WorkspaceMode>>,
    active_focus: Rc<Cell<FocusArea>>,
}

/// A dockable skeleton panel representing one of Grove's five numbered focus areas.
pub struct AreaPanel {
    area: FocusArea,
    panel_id_name: &'static str,
    focus_handle: FocusHandle,
    shared: ShellShared,
}

impl AreaPanel {
    fn new(
        area: FocusArea,
        panel_id_name: &'static str,
        shared: ShellShared,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            area,
            panel_id_name,
            focus_handle: cx.focus_handle(),
            shared,
        }
    }

    fn title_key(&self) -> &'static str {
        let mode = self.shared.workspace_mode.get();
        area_title_key(self.area, mode)
    }
}

impl BasePanel for AreaPanel {
    fn panel_name(&self) -> &'static str {
        self.panel_id_name
    }
}

impl Panel for AreaPanel {
    fn tab_name(&self, cx: &App) -> Option<SharedString> {
        let i18n = &AppState::global(cx).i18n;
        Some(SharedString::from(i18n.t(self.title_key()).to_string()))
    }
}

impl EventEmitter<PanelEvent> for AreaPanel {}

impl Focusable for AreaPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for AreaPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = AppState::global(cx);
        let theme = state.active_theme.clone();
        let density = state.density();
        let i18n = state.i18n.clone();
        let mode = self.shared.workspace_mode.get();
        let is_focused =
            self.focus_handle.is_focused(window) || self.shared.active_focus.get() == self.area;

        let row_h = theme.row_height(density);
        let shared_for_click = self.shared.clone();
        let area = self.area;
        let focus_handle = self.focus_handle.clone();

        let content = match self.area {
            FocusArea::Sidebar => render_sidebar_body(mode, row_h, &i18n, &theme),
            FocusArea::MainList => render_main_body(mode, &i18n, &theme),
            FocusArea::RightPane => {
                let (title_k, sub_k) = match mode {
                    WorkspaceMode::History => ("inspector.empty.title", "inspector.empty.subtitle"),
                    WorkspaceMode::Changes => ("composer.empty.title", "composer.empty.subtitle"),
                };
                render_empty_state(
                    i18n.t(title_k).to_string(),
                    i18n.t(sub_k).to_string(),
                    Some(("3", "3")),
                    &theme,
                )
            }
            FocusArea::BottomDiff => render_empty_state(
                i18n.t("diff.empty.title").to_string(),
                i18n.t("diff.empty.subtitle").to_string(),
                Some(("4", "4")),
                &theme,
            ),
            FocusArea::GitOutput => render_empty_state(
                i18n.t("git_output.empty.title").to_string(),
                i18n.t("git_output.empty.subtitle").to_string(),
                Some(("5", "5")),
                &theme,
            ),
        };

        let ring_color = if is_focused {
            to_hsla(theme.colors.focus_ring)
        } else {
            to_hsla(theme.colors.border_default)
        };

        let bg_color = if self.area == FocusArea::Sidebar {
            if state.effective_translucency() {
                to_hsla(theme.colors.bg_sidebar)
            } else {
                to_hsla(theme.colors.bg_sidebar.as_opaque())
            }
        } else {
            to_hsla(theme.colors.bg_card)
        };

        div()
            .id(self.panel_id_name)
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(bg_color)
            .border_1()
            .border_color(ring_color)
            .on_click(move |_, window, cx| {
                shared_for_click.active_focus.set(area);
                focus_handle.focus(window, cx);
            })
            .child(content)
    }
}

fn render_sidebar_body(
    mode: WorkspaceMode,
    row_height: f32,
    i18n: &grove_core::I18n,
    theme: &grove_theme::Theme,
) -> gpui_kit::Div {
    let history_btn = Button::new("sidebar-ws-history")
        .small()
        .label(SharedString::from(i18n.t("workspace.history").to_string()));
    let history_btn = if mode == WorkspaceMode::History {
        history_btn.primary()
    } else {
        history_btn
    }
    .on_click(|_, window, cx| {
        window.dispatch_action(Box::new(SwitchToHistory), cx);
    });

    let changes_btn = Button::new("sidebar-ws-changes")
        .small()
        .label(SharedString::from(i18n.t("workspace.changes").to_string()));
    let changes_btn = if mode == WorkspaceMode::Changes {
        changes_btn.primary()
    } else {
        changes_btn
    }
    .on_click(|_, window, cx| {
        window.dispatch_action(Box::new(SwitchToChanges), cx);
    });

    let mut sections = v_flex().w_full().gap(px(4.0));
    for section_key in [
        "sidebar.section.local_branches",
        "sidebar.section.remotes",
        "sidebar.section.tags",
        "sidebar.section.stashes",
    ] {
        sections = sections.child(
            h_flex()
                .h(px(row_height))
                .px(px(8.0))
                .items_center()
                .rounded(px(theme.metrics.control_radius))
                .text_size(px(theme.typography.secondary_size))
                .text_color(to_hsla(theme.colors.fg_secondary))
                .child(SharedString::from(format!("▸ {}", i18n.t(section_key)))),
        );
    }

    v_flex()
        .size_full()
        .p(px(10.0))
        .gap(px(12.0))
        .child(
            v_flex()
                .w_full()
                .gap(px(6.0))
                .child(
                    div()
                        .px(px(4.0))
                        .text_size(px(theme.typography.caption_size))
                        .text_color(to_hsla(theme.colors.fg_tertiary))
                        .child(SharedString::from(
                            i18n.t("sidebar.section.workspaces").to_string(),
                        )),
                )
                .child(h_flex().gap(px(6.0)).child(history_btn).child(changes_btn)),
        )
        .child(sections)
}

fn render_main_body(
    mode: WorkspaceMode,
    i18n: &grove_core::I18n,
    theme: &grove_theme::Theme,
) -> gpui_kit::Div {
    let heading = match mode {
        WorkspaceMode::History => i18n.t("graph.empty.title"),
        WorkspaceMode::Changes => i18n.t("area.files"),
    };

    let palette_btn = Button::new("empty-open-palette")
        .small()
        .primary()
        .label(SharedString::from(
            i18n.t("cmd.show_command_palette").to_string(),
        ))
        .on_click(|_, window, cx| {
            open_command_palette(window, cx);
        });

    let settings_btn = Button::new("empty-open-settings")
        .small()
        .label(SharedString::from(i18n.t("cmd.open_settings").to_string()))
        .on_click(|_, window, cx| {
            open_settings_dialog(window, cx);
        });

    let shortcuts_btn = Button::new("empty-open-shortcuts")
        .small()
        .label(SharedString::from(i18n.t("cmd.show_shortcuts").to_string()))
        .on_click(|_, window, cx| {
            open_shortcuts_dialog(window, cx);
        });

    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(14.0))
        .p(px(28.0))
        .child(
            div()
                .text_size(px(theme.typography.dialog_title_size))
                .text_color(to_hsla(theme.colors.fg_primary))
                .child(SharedString::from(heading.to_string())),
        )
        .child(
            div()
                .max_w(px(520.0))
                .text_size(px(theme.typography.body_size))
                .text_color(to_hsla(theme.colors.fg_secondary))
                .child(SharedString::from(
                    i18n.t("graph.empty.subtitle").to_string(),
                )),
        )
        .child(
            h_flex()
                .pt(px(4.0))
                .gap(px(8.0))
                .items_center()
                .child(palette_btn)
                .child(settings_btn)
                .child(shortcuts_btn),
        )
}

fn area_title_key(area: FocusArea, mode: WorkspaceMode) -> &'static str {
    match (area, mode) {
        (FocusArea::Sidebar, _) => "area.sidebar",
        (FocusArea::MainList, WorkspaceMode::History) => "area.graph",
        (FocusArea::MainList, WorkspaceMode::Changes) => "area.files",
        (FocusArea::RightPane, WorkspaceMode::History) => "area.inspector",
        (FocusArea::RightPane, WorkspaceMode::Changes) => "area.composer",
        (FocusArea::BottomDiff, _) => "area.diff",
        (FocusArea::GitOutput, _) => "area.git_output",
    }
}

/// Top-level window shell hosting the TitleBar, five-area DockArea, and StatusBar.
pub struct GroveShell {
    focus_handle: FocusHandle,
    dock_area: Entity<DockArea>,
    _dock_skin: Rc<DockSkin>,
    panels: [Entity<AreaPanel>; 5],
    shared: ShellShared,
    _subscriptions: Vec<Subscription>,
}

impl GroveShell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, startup_instant: Instant) -> Self {
        AppState::sync_theme(Some(window), cx);

        let shared = ShellShared {
            workspace_mode: Rc::new(Cell::new(WorkspaceMode::History)),
            active_focus: Rc::new(Cell::new(FocusArea::MainList)),
        };

        let sidebar =
            cx.new(|cx| AreaPanel::new(FocusArea::Sidebar, "grove.sidebar", shared.clone(), cx));
        let main_list =
            cx.new(|cx| AreaPanel::new(FocusArea::MainList, "grove.main_list", shared.clone(), cx));
        let right_pane = cx
            .new(|cx| AreaPanel::new(FocusArea::RightPane, "grove.right_pane", shared.clone(), cx));
        let bottom_diff = cx.new(|cx| {
            AreaPanel::new(
                FocusArea::BottomDiff,
                "grove.bottom_diff",
                shared.clone(),
                cx,
            )
        });
        let git_output = cx
            .new(|cx| AreaPanel::new(FocusArea::GitOutput, "grove.git_output", shared.clone(), cx));

        let (dock_area, dock_skin) = DockSkin::dock_area("grove-main-dock", Some(1), window, cx);
        dock_area.update(cx, |area, cx| {
            area.set_dock(
                DockPlacement::Left,
                DockLayout::tabs().panel_view(panel_handle(sidebar.clone()), cx),
                window,
                cx,
            );
            area.set_dock_size(DockPlacement::Left, px(240.0), window, cx);

            area.set_center(
                DockLayout::tabs().panel_view(panel_handle(main_list.clone()), cx),
                window,
                cx,
            );

            area.set_dock(
                DockPlacement::Right,
                DockLayout::tabs().panel_view(panel_handle(right_pane.clone()), cx),
                window,
                cx,
            );
            area.set_dock_size(DockPlacement::Right, px(320.0), window, cx);

            area.set_dock(
                DockPlacement::Bottom,
                DockLayout::tabs()
                    .panel_view(panel_handle(bottom_diff.clone()), cx)
                    .panel_view(panel_handle(git_output.clone()), cx),
                window,
                cx,
            );
            area.set_dock_size(DockPlacement::Bottom, px(250.0), window, cx);
        });

        let appearance_sub = window.observe_window_appearance(|window, cx| {
            AppState::sync_theme(Some(window), cx);
        });

        let focus_handle = cx.focus_handle();
        main_list.read(cx).focus_handle(cx).focus(window, cx);

        tracing::info!(
            startup_ms = startup_instant.elapsed().as_millis(),
            "Grove main window initialized"
        );

        Self {
            focus_handle,
            dock_area,
            _dock_skin: dock_skin,
            panels: [sidebar, main_list, right_pane, bottom_diff, git_output],
            shared,
            _subscriptions: vec![appearance_sub],
        }
    }

    fn focus_area(&mut self, area: FocusArea, window: &mut Window, cx: &mut Context<Self>) {
        self.shared.active_focus.set(area);

        let placement = match area {
            FocusArea::Sidebar => Some(DockPlacement::Left),
            FocusArea::MainList => None,
            FocusArea::RightPane => Some(DockPlacement::Right),
            FocusArea::BottomDiff | FocusArea::GitOutput => Some(DockPlacement::Bottom),
        };

        if let Some(p) = placement {
            self.dock_area.update(cx, |dock, cx| {
                if !dock.is_dock_open(p) {
                    dock.toggle_dock(p, window, cx);
                }
            });
        }

        let idx = usize::from(area.number() - 1);
        let handle = self.panels[idx].read(cx).focus_handle(cx);
        handle.focus(window, cx);
        cx.notify();
    }

    fn set_workspace_mode(
        &mut self,
        mode: WorkspaceMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shared.workspace_mode.get() != mode {
            self.shared.workspace_mode.set(mode);
            for panel in &self.panels {
                panel.update(cx, |_, cx| cx.notify());
            }
        }
        match mode {
            WorkspaceMode::History => self.focus_area(FocusArea::MainList, window, cx),
            WorkspaceMode::Changes => self.focus_area(FocusArea::RightPane, window, cx),
        }
    }

    fn adjust_zoom(
        &mut self,
        delta: i16,
        reset: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = {
            let state = cx.global_mut::<AppState>();
            if reset {
                state.zoom_percent = 100;
            } else {
                let raw = i32::from(state.zoom_percent) + i32::from(delta);
                state.zoom_percent = raw.clamp(80, 200) as u16;
            }
            state.zoom_percent
        };
        window.set_rem_size(px(16.0 * f32::from(next) / 100.0));
        cx.notify();
    }
}

impl Focusable for GroveShell {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for GroveShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = AppState::global(cx);
        let theme = state.active_theme.clone();
        let i18n = state.i18n.clone();
        let prefs_mode = state.prefs.appearance.mode;
        let git_version = state.git_version;
        let zoom_percent = state.zoom_percent;
        let ws_mode = self.shared.workspace_mode.get();
        let active_focus = self.shared.active_focus.get();

        let title_bar = TitleBar::new().child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .pr(px(10.0))
                .child(
                    h_flex().items_center().gap(px(8.0)).child(
                        div()
                            .text_size(px(theme.typography.body_size))
                            .text_color(to_hsla(theme.colors.fg_primary))
                            .child(SharedString::from(i18n.t("app.name").to_string())),
                    ),
                )
                .child(
                    Button::new("titlebar-palette-trigger")
                        .small()
                        .label(SharedString::from(format!(
                            "{}  ⌘⇧P",
                            i18n.t("titlebar.quick_open")
                        )))
                        .on_click(|_, window, cx| {
                            open_command_palette(window, cx);
                        }),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            Button::new("titlebar-settings")
                                .small()
                                .label(SharedString::from(i18n.t("settings.title").to_string()))
                                .on_click(|_, window, cx| {
                                    open_settings_dialog(window, cx);
                                }),
                        )
                        .child(
                            div()
                                .id("titlebar-shortcuts-pill")
                                .cursor_pointer()
                                .on_click(|_, window, cx| {
                                    open_shortcuts_dialog(window, cx);
                                })
                                .child(render_shortcut_pill("?", "?", &theme)),
                        ),
                ),
        );

        let mode_status_key = match prefs_mode {
            AppearanceMode::System => "statusbar.mode.system",
            AppearanceMode::Light => "statusbar.mode.light",
            AppearanceMode::Dark => "statusbar.mode.dark",
        };
        let git_badge = match git_version {
            Some(ver) => format!("git {ver}"),
            None => "git unavailable".to_string(),
        };
        let focus_label = format!(
            "{} {}",
            i18n.t("statusbar.focus_prefix"),
            i18n.t(area_title_key(active_focus, ws_mode))
        );
        let theme_label = format!("{} ({})", i18n.t(mode_status_key), theme.name);

        let mut status_bar = StatusBar::new()
            .left(
                div()
                    .text_size(px(theme.typography.caption_size))
                    .text_color(to_hsla(theme.colors.fg_secondary))
                    .child(SharedString::from(i18n.t("statusbar.no_repo").to_string())),
            )
            .left(
                div()
                    .text_size(px(theme.typography.caption_size))
                    .text_color(to_hsla(theme.colors.fg_tertiary))
                    .child(SharedString::from(git_badge)),
            )
            .right(
                div()
                    .text_size(px(theme.typography.caption_size))
                    .text_color(to_hsla(theme.colors.fg_secondary))
                    .child(SharedString::from(focus_label)),
            )
            .right(
                div()
                    .text_size(px(theme.typography.caption_size))
                    .text_color(to_hsla(theme.colors.fg_secondary))
                    .child(SharedString::from(theme_label)),
            );

        if zoom_percent != 100 {
            status_bar = status_bar.right(
                div()
                    .text_size(px(theme.typography.caption_size))
                    .text_color(to_hsla(theme.colors.fg_secondary))
                    .child(SharedString::from(format!("{zoom_percent}%"))),
            );
        }

        status_bar = status_bar.right(
            div()
                .id("statusbar-toggle-output")
                .cursor_pointer()
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_secondary))
                .on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(FocusArea5), cx);
                })
                .child(SharedString::from(
                    i18n.t("statusbar.git_output").to_string(),
                )),
        );

        v_flex()
            .id("grove-shell")
            .key_context("GroveShell")
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(to_hsla(theme.colors.bg_app))
            .text_color(to_hsla(theme.colors.fg_primary))
            .on_action(cx.listener(|_, _: &ShowCommandPalette, window, cx| {
                open_command_palette(window, cx);
            }))
            .on_action(cx.listener(|_, _: &ShowShortcuts, window, cx| {
                open_shortcuts_dialog(window, cx);
            }))
            .on_action(cx.listener(|_, _: &OpenSettings, window, cx| {
                open_settings_dialog(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchToHistory, window, cx| {
                this.set_workspace_mode(WorkspaceMode::History, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchToChanges, window, cx| {
                this.set_workspace_mode(WorkspaceMode::Changes, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusArea1, window, cx| {
                this.focus_area(FocusArea::Sidebar, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusArea2, window, cx| {
                this.focus_area(FocusArea::MainList, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusArea3, window, cx| {
                this.focus_area(FocusArea::RightPane, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusArea4, window, cx| {
                this.focus_area(FocusArea::BottomDiff, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusArea5, window, cx| {
                this.focus_area(FocusArea::GitOutput, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusNextArea, window, cx| {
                let next = this.shared.active_focus.get().next();
                this.focus_area(next, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusPreviousArea, window, cx| {
                let prev = this.shared.active_focus.get().previous();
                this.focus_area(prev, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleLeftDock, window, cx| {
                this.dock_area.update(cx, |dock, cx| {
                    dock.toggle_dock(DockPlacement::Left, window, cx);
                });
            }))
            .on_action(cx.listener(|this, _: &ToggleRightDock, window, cx| {
                this.dock_area.update(cx, |dock, cx| {
                    dock.toggle_dock(DockPlacement::Right, window, cx);
                });
            }))
            .on_action(cx.listener(|this, _: &ToggleBottomDock, window, cx| {
                this.dock_area.update(cx, |dock, cx| {
                    dock.toggle_dock(DockPlacement::Bottom, window, cx);
                });
            }))
            .on_action(cx.listener(|_, _: &SetThemeSystem, window, cx| {
                AppState::set_appearance_mode(AppearanceMode::System, Some(window), cx);
            }))
            .on_action(cx.listener(|_, _: &SetThemeLight, window, cx| {
                AppState::set_appearance_mode(AppearanceMode::Light, Some(window), cx);
            }))
            .on_action(cx.listener(|_, _: &SetThemeDark, window, cx| {
                AppState::set_appearance_mode(AppearanceMode::Dark, Some(window), cx);
            }))
            .on_action(cx.listener(|_, _: &SetDensityComfortable, window, cx| {
                AppState::set_density(UiDensity::Comfortable, Some(window), cx);
            }))
            .on_action(cx.listener(|_, _: &SetDensityCompact, window, cx| {
                AppState::set_density(UiDensity::Compact, Some(window), cx);
            }))
            .on_action(cx.listener(|_, _: &ToggleTranslucency, window, cx| {
                AppState::update_preferences(Some(window), cx, |p| {
                    p.appearance.translucency = !p.appearance.translucency;
                });
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| {
                this.adjust_zoom(10, false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                this.adjust_zoom(-10, false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| {
                this.adjust_zoom(0, true, window, cx);
            }))
            .child(title_bar)
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .p(px(theme.metrics.card_gap))
                    .child(self.dock_area.clone()),
            )
            .child(status_bar)
    }
}

/// Build `WindowOptions` for Grove's main window (`docs/03-ui-design.md` §2.2).
pub fn main_window_options(cx: &App) -> WindowOptions {
    let translucency = AppState::global(cx).effective_translucency();
    let bounds = Bounds::centered(None, size(px(1280.0), px(820.0)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(960.0), px(600.0))),
        window_background: select_window_background(translucency),
        ..TitleBar::window_options()
    }
}

/// Open Grove's main window wrapped in `gpui-kit`'s `Root` overlay host.
pub fn open_main_window(cx: &mut App, startup_instant: Instant) -> Result<(), String> {
    let options = main_window_options(cx);
    let open_task = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| GroveShell::new(window, cx, startup_instant))
    });

    cx.spawn(async move |_| {
        if let Err(err) = open_task.await {
            tracing::error!(error = ?err, "failed to open Grove main window");
        }
    })
    .detach();

    Ok(())
}
