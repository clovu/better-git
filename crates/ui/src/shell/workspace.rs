//! The same five focus targets have different spatial relationships in each task.
use super::*;
use crate::widgets::{icon_button, segment, segments};
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};

#[derive(Default)]
pub(super) struct Layout {
    // None follows the available width until the user explicitly toggles the rail.
    history_rail: Option<bool>,
    changes_rail: bool,
    hide_details: bool,
    hide_composer: bool,
    hide_diff: bool,
    pub(super) output: bool,
}

impl Layout {
    pub(super) fn diff_visible(&self) -> bool {
        !self.output && !self.hide_diff
    }

    fn rail(&self, mode: WorkspaceMode, w: &Window) -> bool {
        match mode {
            WorkspaceMode::History => self
                .history_rail
                .unwrap_or(w.viewport_size().width >= px(1120.)),
            WorkspaceMode::Changes => self.changes_rail,
        }
    }
    fn set_rail(&mut self, mode: WorkspaceMode, on: bool) {
        match mode {
            WorkspaceMode::History => self.history_rail = Some(on),
            WorkspaceMode::Changes => self.changes_rail = on,
        }
    }
    fn details(&mut self, mode: WorkspaceMode) -> &mut bool {
        match mode {
            WorkspaceMode::History => &mut self.hide_details,
            WorkspaceMode::Changes => &mut self.hide_composer,
        }
    }
    pub(super) fn reveal(&mut self, area: FocusArea, mode: WorkspaceMode) {
        match area {
            FocusArea::Sidebar => self.set_rail(mode, true),
            FocusArea::RightPane => *self.details(mode) = false,
            FocusArea::BottomDiff => {
                self.output = false;
                self.hide_diff = false;
            }
            FocusArea::GitOutput => self.output = true,
            FocusArea::MainList => (),
        }
    }
}

impl BetterGitShell {
    pub(super) fn show_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.layout.diff_visible() {
            return;
        }
        // F7 can come from the output view. Never leave focus attached to a removed panel.
        if self.shared.active_focus.get() == FocusArea::GitOutput {
            self.focus_area(FocusArea::BottomDiff, window, cx);
            return;
        }
        self.layout
            .reveal(FocusArea::BottomDiff, self.shared.workspace_mode.get());
        cx.notify();
    }

    pub(super) fn toggle_panel(&mut self, area: FocusArea, w: &mut Window, cx: &mut Context<Self>) {
        let mode = self.shared.workspace_mode.get();
        match area {
            FocusArea::Sidebar => self.layout.set_rail(mode, !self.layout.rail(mode, w)),
            FocusArea::RightPane => {
                let hidden = self.layout.details(mode);
                *hidden = !*hidden;
            }
            FocusArea::BottomDiff => self.layout.hide_diff = !self.layout.hide_diff,
            FocusArea::GitOutput => {
                self.layout.output = false;
                self.layout.hide_diff = true;
            }
            FocusArea::MainList => return,
        }
        if self.shared.active_focus.get() == area {
            self.focus_area(FocusArea::MainList, w, cx);
        }
        cx.notify();
    }

    pub(super) fn workspace(&self, w: &Window) -> Div {
        let mode = self.shared.workspace_mode.get();
        let history = mode == WorkspaceMode::History;
        let rail = self.layout.rail(mode, w);
        let height = f32::from(w.viewport_size().height);
        let width = f32::from(w.viewport_size().width);
        let preview = self.layout.output || !self.layout.hide_diff;
        // Panels own their invalidation. Let GPUI reuse an unchanged subtree on
        // unrelated toolbar/hover updates; new bounds and refreshes still relayout.
        let panel = |ix: usize| {
            self.panels[ix]
                .clone()
                .cached(gpui_kit::StyleRefinement::default().size_full())
        };
        let viewer = panel(if self.layout.output { 4 } else { 3 });
        let list = panel(1);
        let details = panel(2);
        let mut columns = h_resizable(if history {
            "history-columns"
        } else {
            "changes-columns"
        })
        .child(
            resizable_panel()
                .size(px((width * 0.18).clamp(184., 252.)))
                .size_range(px(164.)..px(320.))
                .visible(rail)
                .child(panel(0)),
        );
        if history {
            let review = h_resizable("commit-review")
                .child(
                    resizable_panel()
                        .size_range(px(340.)..px(10000.))
                        .child(list),
                )
                .child(
                    resizable_panel()
                        .size(px((width * 0.27).clamp(300., 420.)))
                        .size_range(px(270.)..px(580.))
                        .visible(!self.layout.hide_details)
                        .child(details),
                );
            columns = columns.child(
                v_resizable("history-rows")
                    .child(
                        resizable_panel()
                            .size_range(px(190.)..px(10000.))
                            .child(review),
                    )
                    .child(
                        resizable_panel()
                            .visible(preview)
                            .size(px(height * 0.40))
                            .size_range(px(152.)..px(10000.))
                            .child(viewer),
                    ),
            );
        } else {
            let editing = v_resizable("changes-rows")
                .child(
                    resizable_panel()
                        .size_range(px(150.)..px(10000.))
                        .child(list),
                )
                .child(
                    resizable_panel()
                        // Keep the complete ordinary draft, reason and undo action above the footer.
                        .size(px((height * 0.44).clamp(306., 360.)))
                        .size_range(px(164.)..px(10000.))
                        .visible(!self.layout.hide_composer)
                        .child(details),
                );
            let files = resizable_panel().child(editing);
            columns = columns
                .child(if preview {
                    files
                        .size(px((width * 0.30).clamp(342., 450.)))
                        .size_range(px(312.)..px(560.))
                } else {
                    files
                })
                .child(
                    resizable_panel()
                        .size_range(px(360.)..px(10000.))
                        .visible(preview)
                        .child(viewer),
                );
        }
        div().size_full().child(columns)
    }

    pub(super) fn window_toolbar(&self, w: &mut Window, cx: &mut Context<Self>) -> TitleBar {
        let app = AppState::global(cx);
        let t = &app.active_theme;
        let i = &app.i18n;
        let mode = self.shared.workspace_mode.get();
        let history = mode == WorkspaceMode::History;
        let active = self.active_session();
        let mut repos = h_flex()
            .id("repo-tabs")
            .track_scroll(&self.tab_scroll)
            .overflow_x_scroll()
            .min_w_0()
            .gap(px(4.));
        for (ix, tab) in self.tabs.iter().enumerate() {
            let s = tab.read(cx);
            let selected = !self.showing_welcome && self.active_tab_ix == Some(ix);
            let bg = if selected && self.tabs.len() > 1 {
                to_hsla(t.colors.bg_elevated)
            } else {
                gpui_kit::Hsla::transparent_black()
            };
            repos = repos.child(
                h_flex()
                    .id(("repo-tab", ix))
                    .test_support()
                    .role(gpui_kit::Role::Button)
                    .aria_label(s.record.name.clone())
                    .tooltip({
                        let path = s.handle.workdir.display().to_string();
                        move |w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(path.clone()).build(w, cx)
                        }
                    })
                    .aria_selected(selected)
                    .h(px(32.))
                    .flex_initial()
                    .min_w(px(78.))
                    .gap(px(3.))
                    .px(px(5.))
                    .rounded(px(7.))
                    .bg(bg)
                    .hover(|s| s.bg(to_hsla(t.colors.bg_hover)))
                    .on_click(cx.listener(move |this, _, w, cx| this.activate_tab(ix, w, cx)))
                    .child(
                        heading(t)
                            .max_w(px(142.))
                            .text_color(to_hsla(if selected {
                                t.colors.fg_primary
                            } else {
                                t.colors.fg_secondary
                            }))
                            .child(s.record.name.clone()),
                    )
                    .child(
                        icon_button(
                            ("repo-tab-close", ix),
                            IconName::X,
                            i.t("tabs.close").to_owned(),
                        )
                        .text_color(to_hsla(t.colors.fg_secondary))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            this.close_tab(ix, w, cx);
                        })),
                    ),
            );
        }
        let left = h_flex()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .child(
                icon_button(
                    "titlebar-welcome-tab",
                    IconName::House,
                    i.t("tabs.welcome").to_owned(),
                )
                .on_click(|_, w, cx| w.dispatch_action(Box::new(ShowWelcome), cx)),
            )
            .child(repos)
            .child(
                icon_button(
                    "titlebar-open-repo",
                    IconName::FolderOpen,
                    "Open Repository…  ⌘O",
                )
                .on_click(|_, w, cx| w.dispatch_action(Box::new(OpenRepository), cx)),
            );
        let mut right = h_flex().flex_1().min_w_0().justify_end().gap(px(6.));
        let mut center = h_flex();
        if let Some(tab) = active {
            let s = tab.read(cx);
            let branch = s.current_branch_label();
            let title = format!("{} — {branch}", s.record.name);
            if w.window_title() != title {
                w.set_window_title(&title);
            }
            center = segments(t)
                .child(
                    segment(
                        "sidebar-ws-history",
                        i.t("workspace.history").to_owned(),
                        history,
                        t,
                    )
                    .icon(glyph(IconName::GitCommitHorizontal))
                    .on_click(move |_, w, cx| {
                        if !history {
                            w.dispatch_action(Box::new(SwitchToHistory), cx);
                        }
                    }),
                )
                .child(
                    segment(
                        "sidebar-ws-changes",
                        i.t("workspace.changes").to_owned(),
                        !history,
                        t,
                    )
                    .icon(glyph(IconName::FileDiff))
                    .on_click(move |_, w, cx| {
                        if history {
                            w.dispatch_action(Box::new(SwitchToChanges), cx);
                        }
                    }),
                );
            right = right
                .child(
                    icon_button("quick-open", IconName::Search, "Quick Open  ⌘P")
                        .on_click(cx.listener(|shell, _, w, cx| shell.quick_open(w, cx))),
                )
                .child(
                    icon_button(
                        "open-sync",
                        IconName::CloudSync,
                        i.t("sync.tooltip").to_owned(),
                    )
                    .disabled(s.changes.writing)
                    .on_click(
                        cx.listener(|shell, _, w, cx| shell.open_sync(sync::Entry::Toolbar, w, cx)),
                    ),
                )
                .child(
                    icon_button("refresh", IconName::RefreshCw, "Refresh  ⌘R")
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(RefreshRepository), cx)),
                )
                .child(
                    icon_button("toggle-sidebar", IconName::PanelLeft, "Branches  ⌥⌘1")
                        .toggled(self.layout.rail(mode, w))
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleLeftDock), cx)),
                )
                .child(
                    icon_button(
                        "toggle-details",
                        if history {
                            IconName::PanelRight
                        } else {
                            IconName::PanelBottom
                        },
                        if history {
                            "Commit details  ⌥⌘3"
                        } else {
                            "Commit message  ⌥⌘3"
                        },
                    )
                    .toggled(if history {
                        !self.layout.hide_details
                    } else {
                        !self.layout.hide_composer
                    })
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleRightDock), cx)),
                )
                .child(
                    icon_button(
                        "toggle-preview",
                        if history {
                            IconName::PanelBottom
                        } else {
                            IconName::PanelRight
                        },
                        "Toggle preview  ⌥⌘4",
                    )
                    .toggled(self.layout.output || !self.layout.hide_diff)
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleBottomDock), cx)),
                );
        } else if w.window_title() != "Better Git" {
            w.set_window_title("Better Git");
        }
        right = right
            .child(
                div()
                    .mx(px(4.))
                    .w(px(1.))
                    .h(px(16.))
                    .bg(to_hsla(t.colors.border_strong)),
            )
            .child(
                icon_button(
                    "titlebar-quick-open",
                    IconName::Command,
                    "Command Palette  ⌘⇧P",
                )
                .on_click(|_, w, cx| open_command_palette(w, cx)),
            )
            .child(
                icon_button("titlebar-settings", IconName::Settings, "Settings  ⌘,")
                    .on_click(|_, w, cx| open_settings_dialog(w, cx)),
            );
        TitleBar::new()
            .h(px(t.metrics.title_bar_height))
            .bg(to_hsla(if app.effective_translucency() {
                t.colors.bg_sidebar
            } else {
                t.colors.bg_muted
            }))
            .child(
                h_flex()
                    .size_full()
                    .gap(px(16.))
                    .pr(px(12.))
                    .child(left)
                    .child(center)
                    .child(right),
            )
    }

    pub(super) fn footer(&self, cx: &mut Context<Self>) -> Div {
        let app = AppState::global(cx);
        let t = &app.active_theme;
        let i = &app.i18n;
        let mut row = h_flex()
            .w_full()
            .h(px(30.))
            .flex_shrink_0()
            .px(px(12.))
            .gap(px(10.))
            .border_t_1()
            .border_color(to_hsla(t.colors.border_default))
            .bg(to_hsla(t.colors.bg_muted))
            .text_size(px(t.typography.caption_size))
            .text_color(to_hsla(t.colors.fg_secondary));
        if let Some(tab) = self.active_session() {
            let s = tab.read(cx);
            row = row.child(glyph(IconName::GitBranch)).child(
                div()
                    .max_w(px(240.))
                    .truncate()
                    .child(s.current_branch_label()),
            );
            if let Some(tip) = s.detached_tip() {
                row =
                    row.child(
                        button("branch-from-head")
                            .ghost()
                            .label(i.t("branch.keep_head").to_owned())
                            .tooltip(i.t("branch.detached_hint").to_owned())
                            .disabled(s.changes.writing || app.git_version.is_none())
                            .on_click(cx.listener(move |shell, _, w, cx| {
                                shell.keep_detached_head(tip, w, cx)
                            })),
                    );
            }
            if s.watch.failed {
                row = row.child(i.t("statusbar.watch_failed").to_owned());
            }
            if s.changes.writing {
                row = row.child(i.t("composer.busy").to_owned());
            }
            row = row.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(to_hsla(t.colors.fg_tertiary))
                    .child(
                        i.t(area_title_key(
                            self.shared.active_focus.get(),
                            self.shared.workspace_mode.get(),
                        ))
                        .to_owned(),
                    ),
            );
        }
        if app.keymap_error.is_some() {
            row = row.child("Invalid keymap.json — see Settings");
        }
        row = row.child(div().flex_1());
        if app.zoom_percent != 100 {
            row = row.child(format!("{}%", app.zoom_percent));
        }
        row = row.child(
            app.git_version
                .map_or_else(|| "Git not found".to_string(), |v| format!("Git {v}")),
        );
        if self.active_session().is_some() {
            row = row.child(
                button("statusbar-toggle-output")
                    .ghost()
                    .icon(glyph(IconName::SquareTerminal))
                    .label(i.t("statusbar.git_output").to_owned())
                    .toggled(self.layout.output)
                    .text_color(to_hsla(if self.layout.output {
                        t.colors.accent_default
                    } else {
                        t.colors.fg_secondary
                    }))
                    .on_click(cx.listener(|this, _, w, cx| {
                        if this.layout.output {
                            this.focus_area(FocusArea::BottomDiff, w, cx)
                        } else {
                            this.focus_area(FocusArea::GitOutput, w, cx)
                        }
                    })),
            );
        }
        row.child(
            icon_button("shortcuts", IconName::Keyboard, "Keyboard Shortcuts  ?")
                .on_click(|_, w, cx| open_shortcuts_dialog(w, cx)),
        )
    }
}
