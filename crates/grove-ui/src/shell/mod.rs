//! Window shell, repository sessions, and keyboard action dispatch.

mod avatars;
mod changes;
mod composer;
pub mod diff_pane;
pub mod graph_canvas;
pub mod inspector;
mod partial;
pub mod session;
mod tools;
mod watch;
pub mod welcome;
mod workspace;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::TestSupportExt as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{DiffMode, DiffState};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use workspace::Layout;

use gpui_kit::component::{Sizable as _, TitleBar, h_flex, v_flex, v_virtual_list};
use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Div, Entity, ExternalPaths, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, Render,
    ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    WeakEntity, Window, WindowOptions, div, px, size,
};
use grove_core::CancellationToken;
use grove_core::I18n;
use grove_core::model::{
    AppearanceMode, CommitId, DEFAULT_MAX_DIFF_FILE_BYTES, DiffSpec, DiffTarget, FocusArea,
    GraphScopeMode, Ref, RefKind, SessionTabsState, UiDensity, WalkSpec, WhitespaceMode,
    WorkspaceMode,
};
use grove_theme::Theme;

use crate::app::AppState;
use crate::keymap::{
    ActivateSelectedItem, CloseRepositoryTab, CopyCommitSha, DiscardFile, DiscardSelection,
    FocusArea1, FocusArea2, FocusArea3, FocusArea4, FocusArea5, FocusComposer, FocusNextArea,
    FocusPreviousArea, FocusRefFilter, NextHunk, NextRepositoryTab, OpenRepository, OpenSettings,
    PreviousHunk, PreviousRepositoryTab, RefreshRepository, RevealInFinder, SelectFirstItem,
    SelectLastItem, SelectNextItem, SelectPreviousItem, SetDensityComfortable, SetDensityCompact,
    SetThemeDark, SetThemeLight, SetThemeSystem, ShowCommandPalette, ShowShortcuts, ShowWelcome,
    SubmitCommit, SwitchToChanges, SwitchToHistory, ToggleAmend, ToggleBottomDock, ToggleDiffMode,
    ToggleFileStaging, ToggleFirstParent, ToggleIgnoreWhitespace, ToggleLeftDock,
    TogglePartialStaging, ToggleRemoteRefs, ToggleRightDock, ToggleTranslucency, UndoLastCommit,
    ZoomIn, ZoomOut, ZoomReset,
};
use crate::platform::select_window_background;
use crate::shell::diff_pane::{DiffPaneCallbacks, render_diff_pane};
use crate::shell::graph_canvas::{render_graph_cell, render_ref_badges};
use crate::shell::inspector::{InspectorCallbacks, render_inspector_pane};
use crate::shell::session::{CommitListEntry, RefSection, RepoTabSession, SidebarRow};
use crate::shell::welcome::{WelcomeCallbacks, render_welcome_screen};
use crate::theme::to_hsla;
use crate::util::time::{format_relative_seconds, now_unix_seconds};
use crate::views::{open_command_palette, open_settings_dialog, open_shortcuts_dialog};
use crate::widgets::{button, glyph, heading, metadata, render_empty_state, toolbar};

/// Shared reactive pointers read by `AreaPanel`s without re-entrant borrows on `GroveShell`.
#[derive(Clone)]
struct ShellShared {
    workspace_mode: Rc<Cell<WorkspaceMode>>,
    active_focus: Rc<Cell<FocusArea>>,
    active_session: Rc<RefCell<Option<Entity<RepoTabSession>>>>,
    shell: Rc<RefCell<Option<WeakEntity<GroveShell>>>>,
}

/// Panel wrapper representing one of Grove's five numbered focus areas (`1`–`5`).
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
}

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

        let area = self.area;
        let focus_handle = self.focus_handle.clone();
        let session_ent = self.shared.active_session.borrow().clone();
        let shell_weak = self.shared.shell.borrow().clone();
        let panel_entity = cx.entity();

        let content: Div = match self.area {
            FocusArea::Sidebar => render_sidebar_panel(
                is_focused,
                session_ent.as_ref(),
                shell_weak.clone(),
                row_h,
                &theme,
                cx,
            ),
            FocusArea::MainList => render_main_list_panel(
                panel_entity,
                mode,
                session_ent.as_ref(),
                shell_weak.clone(),
                row_h,
                &i18n,
                &theme,
                cx,
            ),
            FocusArea::RightPane => match mode {
                WorkspaceMode::History => {
                    let shell_for_file = shell_weak.clone();
                    let shell_for_parent = shell_weak.clone();
                    let shell_for_jump = shell_weak.clone();
                    let callbacks = InspectorCallbacks {
                        on_select_file: Rc::new(move |path, window, cx| {
                            if let Some(weak) = &shell_for_file {
                                let _ = weak.update(cx, |shell, cx| {
                                    shell.select_changed_file(path, window, cx);
                                });
                            }
                        }),
                        on_select_parent: Rc::new(move |parent_ix, window, cx| {
                            if let Some(weak) = &shell_for_parent {
                                let _ = weak.update(cx, |shell, cx| {
                                    shell.select_commit_parent(parent_ix, window, cx);
                                });
                            }
                        }),
                        on_jump_commit: Rc::new(move |oid, window, cx| {
                            if let Some(weak) = &shell_for_jump {
                                let _ = weak.update(cx, |shell, cx| {
                                    shell.jump_to_commit(oid, window, cx);
                                });
                            }
                        }),
                    };
                    let session_ref = session_ent.as_ref().map(|e| e.read(cx));
                    render_inspector_pane(session_ref, row_h, &i18n, &theme, callbacks)
                }
                WorkspaceMode::Changes => composer::render(
                    session_ent.as_ref().map(|e| e.read(cx)),
                    shell_weak.clone(),
                    cx,
                ),
            },
            FocusArea::BottomDiff => {
                let shell_for_force = shell_weak.clone();
                let shell_for_clear = shell_weak.clone();
                let ruler_shell = shell_weak.clone();
                let callbacks = DiffPaneCallbacks {
                    on_hunk: (mode == WorkspaceMode::Changes).then(|| {
                        Rc::new(move |ix: usize, cx: &mut App| {
                            if let Some(weak) = &ruler_shell {
                                let _ = weak.update(cx, |shell, cx| shell.goto_hunk(ix, cx));
                            }
                        }) as diff_pane::HunkCallback
                    }),
                    on_force_large_diff: Rc::new(move |window, cx| {
                        if let Some(weak) = &shell_for_force {
                            let _ = weak.update(cx, |shell, cx| {
                                shell.force_load_large_diff(window, cx);
                            });
                        }
                    }),
                    on_clear_file_scope: Rc::new(move |window, cx| {
                        if let Some(weak) = &shell_for_clear {
                            let _ = weak.update(cx, |shell, cx| {
                                shell.select_changed_file(None, window, cx);
                            });
                        }
                    }),
                };
                let session_ref = session_ent.as_ref().map(|e| e.read(cx));
                if mode == WorkspaceMode::Changes
                    && let Some(session) = session_ref
                {
                    changes::render_preview(
                        session,
                        shell_weak.clone(),
                        &i18n,
                        &theme,
                        callbacks,
                        cx,
                    )
                } else {
                    render_diff_pane(session_ref.map(Into::into), &i18n, &theme, callbacks, cx)
                }
            }
            FocusArea::GitOutput => changes::render_output(
                session_ent.as_ref().map(|e| e.read(cx)),
                shell_weak.clone(),
                &i18n,
                &theme,
            ),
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
            .role(gpui_kit::Role::Group)
            .aria_label(i18n.t(area_title_key(area, mode)).to_owned())
            .track_focus(&self.focus_handle)
            .key_context(
                if mode == WorkspaceMode::Changes && area == FocusArea::MainList {
                    "ChangesList ChangesWorkspace"
                } else if mode == WorkspaceMode::Changes && area == FocusArea::BottomDiff {
                    "ChangesDiff ChangesWorkspace DiffViewer"
                } else if mode == WorkspaceMode::Changes {
                    "ChangesWorkspace"
                } else {
                    match area {
                        FocusArea::Sidebar => "GrovePanel Sidebar",
                        FocusArea::MainList => "GrovePanel Graph",
                        FocusArea::BottomDiff => "GrovePanel DiffViewer",
                        _ => "GrovePanel",
                    }
                },
            )
            .size_full()
            .bg(bg_color)
            .overflow_hidden()
            .border_t_1()
            .border_color(if is_focused {
                to_hsla(theme.colors.focus_ring)
            } else {
                to_hsla(theme.colors.border_default)
            })
            .on_click(move |_, window, cx| {
                if !focus_handle.contains_focused(window, cx) {
                    focus_handle.focus(window, cx);
                }
            })
            .child(content)
    }
}

fn render_sidebar_panel(
    focused: bool,
    session_ent: Option<&Entity<RepoTabSession>>,
    shell_weak: Option<WeakEntity<GroveShell>>,
    row_height: f32,
    theme: &Theme,
    cx: &App,
) -> Div {
    let Some(session_ent) = session_ent else {
        return render_no_repo_state(&AppState::global(cx).i18n, theme);
    };
    let session = session_ent.read(cx);
    let filter_input = Input::new(&session.ref_filter_input)
        .h(px(28.))
        .prefix(glyph(IconName::Search))
        .cleanable(true);
    let source = session_ent.clone();
    let scroll = gpui_kit::uniform_list(
        "sidebar-refs-scroll",
        session.sidebar_rows.len(),
        move |range, _, cx| {
            let s = source.read(cx);
            let app = AppState::global(cx);
            let cursor = s.sidebar_nav[s.sidebar_cursor_ix];
            range
                .map(|ix| {
                    render_sidebar_row(
                        s,
                        ix,
                        focused && cursor == ix,
                        row_height,
                        app,
                        shell_weak.clone(),
                    )
                })
                .collect()
        },
    )
    .track_scroll(&session.sidebar_scroll)
    .w_full()
    .flex_1()
    .min_h_0();

    v_flex()
        .size_full()
        .p(px(10.0))
        .gap(px(8.0))
        .child(div().flex_shrink_0().w_full().child(filter_input))
        .child(scroll)
}

fn render_sidebar_row(
    s: &RepoTabSession,
    ix: usize,
    is_cursor: bool,
    row_height: f32,
    app: &AppState,
    shell: Option<WeakEntity<GroveShell>>,
) -> Div {
    let theme = &app.active_theme;
    let i18n = &app.i18n;
    let row = div().w_full().h(px(row_height + 2.)).flex().items_center();
    match s.sidebar_rows[ix] {
        SidebarRow::All | SidebarRow::Current => {
            let (id, label, badge, scope) = if matches!(s.sidebar_rows[ix], SidebarRow::All) {
                (
                    "sidebar-scope-all",
                    i18n.t("sidebar.all_commits").to_owned(),
                    None,
                    GraphScopeMode::AllBranches,
                )
            } else {
                (
                    "sidebar-scope-current",
                    s.current_branch_label(),
                    Some("HEAD"),
                    GraphScopeMode::CurrentBranch,
                )
            };
            row.child(render_scope_row(
                id,
                &label,
                badge,
                s.filter.mode == scope,
                is_cursor,
                row_height,
                theme,
                move |w, cx| {
                    if let Some(weak) = &shell {
                        let _ = weak
                            .update(cx, |shell, cx| shell.set_graph_scope(scope.clone(), w, cx));
                    }
                },
            ))
        }
        SidebarRow::Header(section, count) => {
            let (_, key) = section.labels();
            row.child(render_ref_header(
                i18n.t(key),
                section,
                s.collapsed_sections.contains(&section),
                count,
                theme,
                shell,
            ))
        }
        SidebarRow::Empty => {
            row.child(metadata(theme).child(i18n.t("sidebar.no_matching_refs").to_owned()))
        }
        SidebarRow::Ref {
            section,
            index,
            ordinal,
        } => {
            let r = &s.refs[index];
            let selected = matches!(&s.filter.mode, GraphScopeMode::Ref(f) if f == &r.full_name);
            row.child(render_ref_row(
                section.labels().0,
                ordinal,
                r,
                selected,
                is_cursor,
                row_height,
                theme,
                shell,
            ))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_scope_row(
    id: &'static str,
    label: &str,
    badge: Option<&str>,
    is_selected: bool,
    is_cursor: bool,
    row_height: f32,
    theme: &Theme,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui_kit::Stateful<Div> {
    let bg = if is_selected {
        to_hsla(theme.colors.accent_subtle)
    } else if is_cursor {
        to_hsla(theme.colors.bg_hover)
    } else {
        gpui_kit::Hsla::transparent_black()
    };
    let fg = if is_selected {
        to_hsla(theme.colors.accent_default)
    } else {
        to_hsla(theme.colors.fg_primary)
    };

    let mut row = h_flex()
        .id(id)
        .role(gpui_kit::Role::Button)
        .aria_label(label.to_owned())
        .aria_selected(is_selected)
        .w_full()
        .h(px(row_height))
        .px(px(8.0))
        .rounded(px(theme.metrics.control_radius))
        .items_center()
        .justify_between()
        .cursor_pointer()
        .bg(bg)
        .hover(|s| s.bg(to_hsla(theme.colors.bg_hover)))
        .gap(px(8.))
        .child(
            glyph(if badge.is_some() {
                IconName::GitBranch
            } else {
                IconName::GitCommitHorizontal
            })
            .text_color(fg),
        )
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(theme.typography.secondary_size))
                .text_color(fg)
                .child(SharedString::from(label.to_string())),
        );

    if let Some(b) = badge {
        row = row.child(
            div()
                .flex_shrink_0()
                .px(px(4.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(to_hsla(theme.colors.bg_muted))
                .text_size(px(theme.typography.caption_size - 1.0))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .child(SharedString::from(b.to_string())),
        );
    }
    row
}

fn render_ref_header(
    title: &str,
    section: RefSection,
    collapsed: bool,
    count: usize,
    theme: &Theme,
    shell_toggle: Option<WeakEntity<GroveShell>>,
) -> gpui_kit::Stateful<Div> {
    let (id_prefix, _) = section.labels();
    let arrow = glyph(if collapsed {
        IconName::ChevronRight
    } else {
        IconName::ChevronDown
    });
    h_flex()
        .id(SharedString::from(format!("ref-sec-{id_prefix}")))
        .role(gpui_kit::Role::Button)
        .aria_label(title.to_owned())
        .aria_expanded(!collapsed)
        .w_full()
        .px(px(4.0))
        .py(px(2.0))
        .items_center()
        .justify_between()
        .cursor_pointer()
        .rounded(px(4.0))
        .hover(|s| s.bg(to_hsla(theme.colors.bg_hover)))
        .on_click(move |_, _window, cx| {
            if let Some(weak) = &shell_toggle {
                let _ = weak.update(cx, |shell, cx| {
                    shell.toggle_ref_section(section, cx);
                });
            }
        })
        .child(
            h_flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(arrow)
                .child(SharedString::from(title.to_string())),
        )
        .child(
            div()
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_disabled))
                .child(SharedString::from(count.to_string())),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_ref_row(
    id_prefix: &'static str,
    ix: usize,
    r: &Ref,
    is_selected: bool,
    is_cursor: bool,
    row_height: f32,
    theme: &Theme,
    shell_ref: Option<WeakEntity<GroveShell>>,
) -> gpui_kit::Stateful<Div> {
    let bg = if is_selected {
        to_hsla(theme.colors.accent_subtle)
    } else if is_cursor {
        to_hsla(theme.colors.bg_hover)
    } else {
        gpui_kit::Hsla::transparent_black()
    };
    let fg = if is_selected || r.is_head {
        to_hsla(theme.colors.accent_default)
    } else {
        to_hsla(theme.colors.fg_primary)
    };

    let symbol = match r.kind {
        RefKind::Tag => IconName::Tag,
        RefKind::RemoteBranch => IconName::Cloud,
        _ if r.is_head => IconName::Check,
        _ => IconName::GitBranch,
    };
    let display_name = r.short_name.clone();
    let mut tracking = String::new();
    if let Some(a) = r.ahead
        && a > 0
    {
        tracking.push_str(&format!("↑{a}"));
    }
    if let Some(b) = r.behind
        && b > 0
    {
        if !tracking.is_empty() {
            tracking.push(' ');
        }
        tracking.push_str(&format!("↓{b}"));
    }

    let full_name = r.full_name.clone();
    let mut item = h_flex()
        .id(SharedString::from(format!("ref-{id_prefix}-{ix}")))
        .role(gpui_kit::Role::Button)
        .aria_label(display_name.clone())
        .aria_selected(is_selected)
        .w_full()
        .h(px(row_height))
        .px(px(8.0))
        .rounded(px(theme.metrics.control_radius))
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .cursor_pointer()
        .bg(bg)
        .hover(|s| s.bg(to_hsla(theme.colors.bg_hover)))
        .on_click(move |_, window, cx| {
            if let Some(weak) = &shell_ref {
                let target = GraphScopeMode::Ref(full_name.clone());
                let _ = weak.update(cx, |shell, cx| {
                    shell.set_graph_scope(target, window, cx);
                });
            }
        })
        .child(glyph(symbol).text_color(if r.is_head {
            fg
        } else {
            to_hsla(theme.colors.fg_secondary)
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(theme.typography.secondary_size))
                .text_color(fg)
                .child(SharedString::from(display_name)),
        );

    if !tracking.is_empty() {
        item = item.child(
            div()
                .flex_shrink_0()
                .text_size(px(theme.typography.caption_size - 1.0))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .child(SharedString::from(tracking)),
        );
    }
    item
}

#[allow(clippy::too_many_arguments)]
fn render_main_list_panel(
    panel_entity: Entity<AreaPanel>,
    mode: WorkspaceMode,
    session_ent: Option<&Entity<RepoTabSession>>,
    shell_weak: Option<WeakEntity<GroveShell>>,
    row_height: f32,
    i18n: &I18n,
    theme: &Theme,
    cx: &App,
) -> Div {
    if mode == WorkspaceMode::Changes {
        return changes::render_list(
            session_ent.map(|e| e.read(cx)),
            shell_weak,
            row_height,
            AppState::global(cx).git_version.is_some(),
            i18n,
            theme,
        );
    }

    let Some(session_ent) = session_ent else {
        return render_no_repo_state(i18n, theme);
    };

    let session = session_ent.read(cx);
    let scope_text = match &session.filter.mode {
        GraphScopeMode::AllBranches => i18n.t("graph.scope.all").to_string(),
        GraphScopeMode::CurrentBranch => session.current_branch_label(),
        GraphScopeMode::Ref(full) => session
            .refs
            .iter()
            .find(|r| &r.full_name == full)
            .map(|r| r.short_name.clone())
            .unwrap_or_else(|| full.clone()),
    };

    let count = session.entries.len();
    let is_loading = session.loading_history;
    let is_updating = session.updating_snapshot;
    let err_banner = session.history_error.clone();
    let first_parent = session.filter.first_parent;

    let mut header_left = h_flex()
        .flex_1()
        .min_w_0()
        .gap(px(8.))
        .child(heading(theme).child(scope_text))
        .child(metadata(theme).flex_shrink_0().child(format!(
            "{count} {}",
            i18n.t(if count == 1 {
                "graph.commit"
            } else {
                "graph.commits_loaded"
            })
        )));
    if count > 0 && (is_loading || is_updating) {
        let status_lbl = i18n.t("graph.updating");
        header_left = header_left.child(
            div()
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.accent_default))
                .child(SharedString::from(status_lbl.to_string())),
        );
    }

    let hide = session.filter.hide_remotes;
    let toolbar = toolbar(theme)
        .child(header_left)
        .child(
            button("sidebar-toggle-fp")
                .ghost()
                .toggled(first_parent)
                .label(i18n.t("sidebar.first_parent").to_owned())
                .text_color(to_hsla(if first_parent {
                    theme.colors.accent_default
                } else {
                    theme.colors.fg_secondary
                }))
                .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleFirstParent), cx)),
        )
        .child(
            button("sidebar-toggle-remotes")
                .ghost()
                .toggled(hide)
                .label(
                    i18n.t(if hide {
                        "sidebar.show_remotes"
                    } else {
                        "sidebar.hide_remotes"
                    })
                    .to_owned(),
                )
                .text_color(to_hsla(if hide {
                    theme.colors.accent_default
                } else {
                    theme.colors.fg_secondary
                }))
                .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleRemoteRefs), cx)),
        );
    if let Some(err) = err_banner {
        return v_flex()
            .size_full()
            .child(toolbar)
            .child(render_empty_state(
                "Failed to load commit history".to_string(),
                err,
                None,
                theme,
            ));
    }

    if count == 0 {
        let (title, sub) = if is_loading {
            (i18n.t("graph.loading"), "")
        } else {
            (
                i18n.t("graph.no_commits.title"),
                i18n.t("graph.no_commits.subtitle"),
            )
        };
        return v_flex()
            .size_full()
            .child(toolbar)
            .child(render_empty_state(
                title.to_string(),
                sub.to_string(),
                None,
                theme,
            ));
    }

    // Keep graph geometry and virtual row estimates in lockstep.
    let row_height = row_height + 18.;
    let item_sizes = session.item_sizes(row_height);
    let scroll_handle = session.graph_scroll.clone();
    let session_for_list = session_ent.clone();
    let theme_for_list = theme.clone();

    let vlist = v_virtual_list(
        panel_entity,
        "commit-graph-vlist",
        item_sizes,
        move |_panel, visible_range, _window, cx| {
            let sess = session_for_list.read(cx);
            let selected_ix = sess.selected_commit_ix;
            let now_secs = now_unix_seconds();
            let mut rows = Vec::with_capacity(visible_range.len());

            for ix in visible_range {
                let Some(entry) = sess.entries.get(ix) else {
                    continue;
                };
                let refs = sess
                    .refs_by_oid
                    .get(&entry.commit.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let is_selected = selected_ix == Some(ix);
                rows.push(render_commit_graph_row(
                    ix,
                    entry,
                    &sess.remote_host,
                    refs,
                    is_selected,
                    row_height,
                    now_secs,
                    &theme_for_list,
                    shell_weak.clone(),
                ));
            }
            rows
        },
    )
    .track_scroll(&scroll_handle);

    v_flex()
        .size_full()
        .child(toolbar)
        .child(div().flex_1().w_full().min_h_0().child(vlist))
}

#[allow(clippy::too_many_arguments)]
fn render_commit_graph_row(
    ix: usize,
    entry: &CommitListEntry,
    host: &grove_core::model::RemoteHost,
    refs: &[Ref],
    is_selected: bool,
    row_height: f32,
    now_secs: i64,
    theme: &Theme,
    shell_weak: Option<WeakEntity<GroveShell>>,
) -> impl gpui_kit::IntoElement + use<> {
    let bg = if is_selected {
        to_hsla(theme.colors.accent_subtle)
    } else {
        gpui_kit::Hsla::transparent_black()
    };
    let rel_time = format_relative_seconds(entry.commit.author_time, now_secs);
    let short_sha = entry.commit.id.short_hex();
    let mut byline = h_flex()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .items_center()
        .gap(px(8.))
        .child(
            h_flex()
                .min_w_0()
                .child(avatars::AvatarStack::new(&entry.commit, host))
                .child(
                    metadata(theme)
                        .truncate()
                        .max_w(px(140.))
                        .child(entry.commit.author_name.clone()),
                ),
        )
        .child(
            metadata(theme)
                .font_family(theme.typography.mono_font_family.clone())
                .child(short_sha),
        );
    if !refs.is_empty() {
        byline = byline.child(render_ref_badges(refs, theme));
    }
    let center_line = v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(
            h_flex()
                .w_full()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(if is_selected {
                            gpui_kit::FontWeight::SEMIBOLD
                        } else {
                            gpui_kit::FontWeight::MEDIUM
                        })
                        .child(entry.commit.summary.clone()),
                )
                .child(metadata(theme).flex_shrink_0().child(rel_time)),
        )
        .child(byline);
    h_flex()
        .id(("commit-row", ix))
        .test_support()
        .role(gpui_kit::Role::Button)
        .aria_label(format!(
            "{} · {} · {}",
            entry.commit.summary,
            entry.commit.author_name,
            entry.commit.id.short_hex()
        ))
        .aria_selected(is_selected)
        .w_full()
        .h(px(row_height))
        .pr(px(10.0))
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .bg(bg)
        .when(!is_selected, |row| {
            row.hover(|s| s.bg(to_hsla(theme.colors.bg_hover)))
        })
        .on_click(move |_, window, cx| {
            if let Some(weak) = &shell_weak {
                let _ = weak.update(cx, |shell, cx| {
                    shell.select_commit_index(ix, false, window, cx);
                });
            }
        })
        .child(render_graph_cell(&entry.graph, row_height, theme))
        .child(center_line)
}

fn render_no_repo_state(i18n: &I18n, theme: &Theme) -> Div {
    let open_btn = Button::new("empty-open-repo")
        .small()
        .primary()
        .label(SharedString::from(format!(
            "{}  ⌘O",
            i18n.t("welcome.open_repo")
        )))
        .on_click(|_, window, cx| {
            window.dispatch_action(Box::new(OpenRepository), cx);
        });

    let palette_btn = Button::new("empty-open-palette")
        .small()
        .label(SharedString::from(
            i18n.t("cmd.show_command_palette").to_string(),
        ))
        .on_click(|_, window, cx| {
            open_command_palette(window, cx);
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
        .p(px(32.0))
        .gap(px(14.0))
        .child(
            div()
                .text_size(px(theme.typography.dialog_title_size))
                .text_color(to_hsla(theme.colors.fg_primary))
                .child(SharedString::from(i18n.t("graph.empty.title").to_string())),
        )
        .child(
            div()
                .max_w(px(500.0))
                .text_size(px(theme.typography.body_size))
                .text_color(to_hsla(theme.colors.fg_secondary))
                .child(SharedString::from(
                    i18n.t("graph.empty.subtitle").to_string(),
                )),
        )
        .child(
            h_flex()
                .gap(px(8.0))
                .pt(px(4.0))
                .child(open_btn)
                .child(palette_btn)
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

/// Focus and data live independently of the currently visible splits.
pub struct GroveShell {
    focus_handle: FocusHandle,
    layout: Layout,
    tab_scroll: gpui_kit::ScrollHandle,
    panels: [Entity<AreaPanel>; 5],
    shared: ShellShared,
    tabs: Vec<Entity<RepoTabSession>>,
    active_tab_ix: Option<usize>,
    showing_welcome: bool,
    welcome_cursor_ix: usize,
    welcome_error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl GroveShell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, startup_instant: Instant) -> Self {
        AppState::sync_theme(Some(window), cx);

        let shared = ShellShared {
            workspace_mode: Rc::new(Cell::new(WorkspaceMode::History)),
            active_focus: Rc::new(Cell::new(FocusArea::MainList)),
            active_session: Rc::new(RefCell::new(None)),
            shell: Rc::new(RefCell::new(Some(cx.weak_entity()))),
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

        let appearance_sub = window.observe_window_appearance(|window, cx| {
            AppState::sync_theme(Some(window), cx);
        });

        let focus_handle = cx.focus_handle();
        let mut shell = Self {
            focus_handle,
            layout: Layout::default(),
            tab_scroll: gpui_kit::ScrollHandle::new(),
            panels: [sidebar, main_list, right_pane, bottom_diff, git_output],
            shared,
            tabs: Vec::new(),
            active_tab_ix: None,
            showing_welcome: true,
            welcome_cursor_ix: 0,
            welcome_error: None,
            _subscriptions: vec![appearance_sub],
        };

        // A refresh may remove the focused diff, file row or editor. Restore the
        // nearest surviving workspace ancestor, leaving modal focus to GPUI Root.
        shell
            ._subscriptions
            .push(cx.on_focus_lost(window, |shell, w, cx| {
                if let Some(target) = w.focus_lost_restore_target(cx)
                    && shell.focus_handle.contains(&target, w)
                {
                    if target == shell.focus_handle && shell.active_session().is_some() {
                        shell.focus_area(FocusArea::MainList, w, cx);
                    } else {
                        target.focus(w, cx);
                    }
                    w.defer(cx, |w, _| w.refresh());
                }
            }));
        shell
            ._subscriptions
            .push(cx.observe_window_bounds(window, |shell, _, _| {
                if let Some(ix) = shell.active_tab_ix {
                    shell.tab_scroll.scroll_to_item(ix);
                }
            }));
        for panel in &shell.panels {
            let panel = panel.read(cx);
            let area = panel.area;
            let handle = panel.focus_handle.clone();
            shell
                ._subscriptions
                .push(cx.on_focus_in(&handle, window, move |shell, _, cx| {
                    if shell.shared.active_focus.replace(area) != area {
                        shell.notify_panels(cx);
                        cx.notify();
                    }
                }));
        }
        shell.restore_startup_repositories(window, cx);

        if shell.showing_welcome {
            shell.focus_handle.focus(window, cx);
        } else {
            shell.panels[1].read(cx).focus_handle(cx).focus(window, cx);
        }

        tracing::info!(
            startup_ms = startup_instant.elapsed().as_millis(),
            open_tabs = shell.tabs.len(),
            "Grove main window initialized"
        );

        shell
    }

    fn restore_startup_repositories(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (initial_tabs, cli_path) = {
            let state = AppState::global(cx);
            (
                if state.prefs.general.reopen_tabs {
                    state.initial_session_tabs.clone()
                } else {
                    SessionTabsState::default()
                },
                state.cli_repo_path.clone(),
            )
        };

        for path in &initial_tabs.open_paths {
            self.open_repository_internal(path.clone(), false, window, cx);
        }

        if let Some(cli_repo) = cli_path {
            self.open_repository_internal(cli_repo, true, window, cx);
        } else if let Some(active_path) = initial_tabs.active_path
            && let Some(ix) = self
                .tabs
                .iter()
                .position(|t| t.read(cx).handle.workdir == active_path)
        {
            self.activate_tab(ix, window, cx);
        } else if !self.tabs.is_empty() {
            self.activate_tab(0, window, cx);
        }

        self.showing_welcome = self.tabs.is_empty();
        self.sync_shared_session(cx);
    }

    fn active_session(&self) -> Option<Entity<RepoTabSession>> {
        if self.showing_welcome {
            return None;
        }
        self.active_tab_ix.and_then(|ix| self.tabs.get(ix).cloned())
    }

    fn active_diff_entity(&self, session: &Entity<RepoTabSession>, cx: &App) -> Entity<DiffState> {
        let session = session.read(cx);
        match self.shared.workspace_mode.get() {
            WorkspaceMode::History => session.diff_state.clone(),
            WorkspaceMode::Changes => session.changes.diff_state.clone(),
        }
    }

    fn sync_shared_session(&self, cx: &mut Context<Self>) {
        if let Some(ix) = self.active_tab_ix {
            self.tab_scroll.scroll_to_item(ix);
        }
        *self.shared.active_session.borrow_mut() = self.active_session();
        self.notify_panels(cx);
    }

    fn notify_panels(&self, cx: &mut Context<Self>) {
        for panel in &self.panels {
            panel.update(cx, |_, cx| cx.notify());
        }
    }

    fn persist_session_tabs(&self, cx: &mut App) {
        let open_paths: Vec<PathBuf> = self
            .tabs
            .iter()
            .map(|t| t.read(cx).handle.workdir.clone())
            .collect();
        let active_path = self
            .active_tab_ix
            .and_then(|ix| self.tabs.get(ix))
            .map(|t| t.read(cx).handle.workdir.clone());
        let tabs_state = SessionTabsState {
            open_paths,
            active_path,
        };
        let repo_service = AppState::global(cx).repo_service.clone();
        cx.background_spawn(async move {
            if let Err(err) = repo_service.save_session_tabs(&tabs_state) {
                tracing::warn!(error = %err, "failed to persist session tabs");
            }
        })
        .detach();
    }

    fn persist_repo_ui_state(&self, session_ent: &Entity<RepoTabSession>, cx: &mut App) {
        let ui_state = session_ent.update(cx, |s, _| {
            s.sync_ui_state_fields();
            s.ui_state.clone()
        });
        let repo_service = AppState::global(cx).repo_service.clone();
        cx.background_spawn(async move {
            if let Err(err) = repo_service.save_ui_state(&ui_state) {
                tracing::debug!(error = %err, "failed to persist repo ui state");
            }
        })
        .detach();
    }

    fn refresh_recent_repos(&self, cx: &mut Context<Self>) {
        let repo_service = AppState::global(cx).repo_service.clone();
        if let Ok(recents) = repo_service.list_recent_repos() {
            cx.global_mut::<AppState>().recent_repos = recents;
        }
    }

    pub fn prompt_open_repository(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        AppState::record_command_execution("repo.open", cx);
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = receiver.await
                && let Some(first) = paths.drain(..).next()
            {
                let _ = this.update_in(cx, |shell, window, cx| {
                    shell.open_repository_path(first, window, cx);
                });
            }
        })
        .detach();
    }

    pub fn open_repository_path(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_repository_internal(path, true, window, cx);
    }

    fn open_repository_internal(
        &mut self,
        path: PathBuf,
        activate: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Tab paths are already canonical. Avoid Git discovery and recent/UI-state
        // writes on the common path; still resolve aliases and nested directories.
        if let Some(ix) = self
            .tabs
            .iter()
            .position(|t| t.read(cx).handle.workdir == path)
        {
            if activate {
                self.welcome_error = None;
                self.activate_tab(ix, window, cx);
            }
            return;
        }
        let repo_service = AppState::global(cx).repo_service.clone();
        let opened = match repo_service.open_repo(&path) {
            Ok(opened) => opened,
            Err(err) => {
                if activate {
                    self.welcome_error = Some(err.to_string());
                    cx.notify();
                }
                tracing::warn!(error = %err, path = %path.display(), "failed to open repository");
                return;
            }
        };
        self.welcome_error = None;
        if let Some(ix) = self
            .tabs
            .iter()
            .position(|t| t.read(cx).handle.workdir == opened.handle.workdir)
        {
            if activate {
                self.activate_tab(ix, window, cx);
            }
            return;
        }
        if activate {
            self.refresh_recent_repos(cx);
        }

        let (view_mode, ignore_ws, ctx_lines, placeholder) = {
            let state = AppState::global(cx);
            (
                state.prefs.diff.layout,
                state.prefs.diff.ignore_whitespace,
                state.prefs.diff.context_lines,
                state.i18n.t("sidebar.filter_placeholder").to_string(),
            )
        };

        let session_ent = cx.new(|cx| {
            RepoTabSession::new(
                opened.record,
                opened.handle,
                opened.ui_state,
                view_mode,
                ignore_ws,
                u32::from(ctx_lines),
                placeholder,
                window,
                cx,
            )
        });

        // The filter is observed by the session, but the sidebar is a separate view.
        cx.subscribe(
            &session_ent.read(cx).ref_filter_input.clone(),
            |shell, _, event: &gpui_kit::component::input::InputEvent, cx| {
                if matches!(event, gpui_kit::component::input::InputEvent::Change) {
                    shell.panels[0].update(cx, |_, cx| cx.notify());
                }
            },
        )
        .detach();
        for summary in session_ent.read(cx).changes.composer.summaries() {
            cx.subscribe(
                &summary,
                |shell, _, event: &gpui_kit::component::input::InputEvent, cx| {
                    if matches!(event, gpui_kit::component::input::InputEvent::Change) {
                        shell.panels[2].update(cx, |_, cx| cx.notify());
                    }
                },
            )
            .detach();
        }
        // Diff is a RenderOnce component, not a view in the dispatch tree.
        // Its own notifications (pinning, highlighting, selection) must also
        // invalidate the cached preview, but never another tab's preview.
        for diff in [
            session_ent.read(cx).diff_state.clone(),
            session_ent.read(cx).changes.diff_state.clone(),
        ] {
            cx.observe(&diff, |shell, diff, cx| {
                if shell.layout.diff_visible()
                    && let Some(active) = shell.active_session()
                    && shell.active_diff_entity(&active, cx) == diff
                {
                    shell.panels[3].update(cx, |_, cx| cx.notify());
                }
            })
            .detach();
        }
        self.observe_changes_diff(&session_ent, cx);
        self.tabs.push(session_ent.clone());
        let new_ix = self.tabs.len() - 1;
        self.watch_repository(&session_ent, window, cx);

        if activate {
            self.activate_tab(new_ix, window, cx);
        }
    }

    pub fn activate_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_tab_ix == Some(ix) && !self.showing_welcome {
            return;
        }
        if ix < self.tabs.len() {
            self.active_tab_ix = Some(ix);
            self.showing_welcome = false;
            self.sync_shared_session(cx);
            self.persist_session_tabs(cx);
            if self.shared.workspace_mode.get() == WorkspaceMode::Changes {
                self.refresh_changes(self.tabs[ix].clone(), window, cx);
            }
            self.focus_area(FocusArea::MainList, window, cx);
            cx.notify();
        }
    }

    pub fn close_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() || self.tabs[ix].read(cx).changes.writing {
            return;
        }
        let closing_active = self.active_tab_ix == Some(ix);
        let removed = self.tabs.remove(ix);
        removed.update(cx, |s, _| {
            s.history_cancel.cancel();
            s.watch.task = None;
            s.changes.status_task = None;
            s.changes.diff_task = None;
            s.history_task = None;
            s.details_task = None;
            s.diff_task = None;
        });

        if self.tabs.is_empty() {
            self.active_tab_ix = None;
            self.showing_welcome = true;
            self.focus_handle.focus(window, cx);
        } else if let Some(cur) = self.active_tab_ix {
            self.active_tab_ix = Some(if cur > ix {
                cur - 1
            } else {
                cur.min(self.tabs.len() - 1)
            });
        }

        if closing_active {
            self.sync_shared_session(cx);
            if self.shared.workspace_mode.get() == WorkspaceMode::Changes
                && let Some(session) = self.active_session()
            {
                self.refresh_changes(session, window, cx);
            }
        } else if let Some(active) = self.active_tab_ix {
            self.tab_scroll.scroll_to_item(active);
        }
        self.persist_session_tabs(cx);
        cx.notify();
    }

    pub fn cycle_tab(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        let cur = self.active_tab_ix.unwrap_or(0) as isize;
        let len = self.tabs.len() as isize;
        let next = (cur + delta).rem_euclid(len) as usize;
        self.activate_tab(next, window, cx);
    }

    pub fn toggle_pin_recent(&mut self, repo_id: i64, pinned: bool, cx: &mut Context<Self>) {
        let repo_service = AppState::global(cx).repo_service.clone();
        if let Err(err) = repo_service.set_pinned(repo_id, pinned) {
            tracing::warn!(error = %err, "failed to update repo pinned flag");
        }
        self.refresh_recent_repos(cx);
        cx.notify();
    }

    pub fn remove_recent_repo(&mut self, repo_id: i64, cx: &mut Context<Self>) {
        let repo_service = AppState::global(cx).repo_service.clone();
        if let Err(err) = repo_service.remove_recent(repo_id) {
            tracing::warn!(error = %err, "failed to remove recent repository");
        }
        self.refresh_recent_repos(cx);
        let count = AppState::global(cx).recent_repos.len();
        if self.welcome_cursor_ix >= count && count > 0 {
            self.welcome_cursor_ix = count - 1;
        }
        cx.notify();
    }

    fn open_external(&self, terminal: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(sess) = self.active_session() else {
            return;
        };
        let dir = sess.read(cx).handle.workdir.clone();
        let git = &AppState::global(cx).prefs.git;
        let tool = if terminal {
            git.terminal.clone()
        } else {
            git.editor.clone()
        };
        let name = tool.clone();
        cx.spawn_in(w, async move |this, cx| {
            let ok = cx
                .background_spawn(async move {
                    #[cfg(target_os = "macos")]
                    let result = Command::new("open")
                        .args(["-a", tool.as_str()])
                        .arg(dir)
                        .status();
                    #[cfg(not(target_os = "macos"))]
                    let result = Command::new(if terminal {
                        "x-terminal-emulator"
                    } else {
                        "code"
                    })
                    .current_dir(dir)
                    .spawn()
                    .map(|_| ());
                    #[cfg(target_os = "macos")]
                    let success = result.is_ok_and(|s| s.success());
                    #[cfg(not(target_os = "macos"))]
                    let success = result.is_ok();
                    success
                })
                .await;
            if !ok {
                let _ = this.update_in(cx, |_, w, cx| {
                    use gpui_kit::component::WindowExt as _;
                    w.open_dialog(cx, move |d, _, _| d.title(format!("Could not open {name}")));
                });
            }
        })
        .detach();
    }
    pub fn reveal_active_in_finder(&self, cx: &mut App) {
        AppState::record_command_execution("repo.reveal_in_finder", cx);
        let Some(sess) = self.active_session() else {
            return;
        };
        let dir = sess.read(cx).handle.workdir.clone();
        #[cfg(target_os = "macos")]
        let _ = Command::new("open").arg(&dir).spawn();
        #[cfg(not(target_os = "macos"))]
        let _ = Command::new("xdg-open").arg(&dir).spawn();
    }

    pub fn toggle_ref_section(&mut self, section: RefSection, cx: &mut Context<Self>) {
        if let Some(sess) = self.active_session() {
            sess.update(cx, |s, cx| {
                if !s.collapsed_sections.remove(&section) {
                    s.collapsed_sections.insert(section);
                }
                s.rebuild_sidebar();
                cx.notify();
            });
            self.panels[0].update(cx, |_, cx| cx.notify());
        }
    }

    pub fn set_graph_scope(
        &mut self,
        mode: GraphScopeMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sess) = self.active_session() else {
            return;
        };
        if self.shared.workspace_mode.get() == WorkspaceMode::Changes {
            self.set_workspace_mode(WorkspaceMode::History, window, cx);
        }
        let changed = sess.update(cx, |s, _| {
            if s.filter.mode != mode {
                s.filter.mode = mode;
                true
            } else {
                false
            }
        });
        if changed {
            self.persist_repo_ui_state(&sess, cx);
            self.start_history_load(sess, window, cx);
            self.notify_panels(cx);
        }
    }

    fn start_history_load(
        &mut self,
        session_ent: Entity<RepoTabSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let history_service = AppState::global(cx).history_service.clone();
        let cancel = CancellationToken::new();
        let (repo_id, handle, filter) = session_ent.update(cx, |s, cx| {
            s.history_cancel.cancel();
            s.watch.pending.history = false;
            s.history_cancel = cancel.clone();
            s.loading_history = true;
            s.updating_snapshot = false;
            s.history_error = None;
            cx.notify();
            (s.record.id, s.handle.clone(), s.filter.clone())
        });

        let (batch_tx, batch_rx) = smol::channel::unbounded();
        let history_for_prep = history_service.clone();
        let handle_for_prep = handle.clone();
        let filter_for_prep = filter.clone();

        let prep_job = cx.background_spawn(async move {
            history_for_prep.prepare_history(repo_id, &handle_for_prep, &filter_for_prep, 10_000)
        });

        let sess_for_task = session_ent.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let initial = match prep_job.await {
                Ok(init) => init,
                Err(err) => {
                    let _ = this.update_in(cx, |shell, window, cx| {
                        sess_for_task.update(cx, |s, cx| {
                            s.loading_history = false;
                            s.updating_snapshot = false;
                            s.history_error = Some(err.to_string());
                            cx.notify();
                        });
                        shell.finish_history(&sess_for_task, window, cx);
                        shell.notify_panels(cx);
                    });
                    return;
                }
            };

            if cancel.is_cancelled() {
                return;
            }

            let snapshot_fresh = initial.snapshot_fresh;
            let fingerprint = initial.fingerprint.clone();
            let had_cached = !initial.cached_rows.is_empty();

            let _ = this.update_in(cx, |shell, window, cx| {
                sess_for_task.update(cx, |s, cx| {
                    s.head_oid = initial.head_oid;
                    s.refs = initial.refs;
                    s.remote_host = initial.remote_host;
                    s.rebuild_ref_map();
                    if had_cached || snapshot_fresh {
                        s.entries.clear();
                        s.oid_to_index.clear();
                        for (ix, (commit, graph)) in initial.cached_rows.into_iter().enumerate() {
                            s.oid_to_index.insert(commit.id, ix);
                            s.entries.push(CommitListEntry { commit, graph });
                        }
                    }
                    if snapshot_fresh && !had_cached {
                        s.selected_commit_ix = None;
                        s.selected_commit_id = None;
                        s.details_task = None;
                        s.diff_task = None;
                        s.commit_details = None;
                        s.current_diff = None;
                        s.sync_diff_files(cx);
                    }
                    s.loading_history = !snapshot_fresh && !had_cached;
                    s.updating_snapshot = !snapshot_fresh && had_cached;
                    cx.notify();
                });
                if had_cached {
                    shell.reconcile_commit_selection(&sess_for_task, window, cx);
                }
                if snapshot_fresh {
                    shell.finish_history(&sess_for_task, window, cx);
                } else {
                    cx.notify();
                }
                shell.notify_panels(cx);
            });

            if snapshot_fresh {
                return;
            }

            let walk_spec = WalkSpec {
                filter,
                first_batch_size: 250,
                batch_size: 2_500,
                max_count: None,
                cancel: cancel.clone(),
            };
            let walk_job = cx.background_spawn(async move {
                let res = history_service.stream_history(
                    repo_id,
                    &handle,
                    &walk_spec,
                    &fingerprint,
                    |batch| {
                        let _ = batch_tx.send_blocking(batch);
                    },
                );
                batch_tx.close();
                res
            });

            let mut first_batch = true;
            while let Ok(batch) = batch_rx.recv().await {
                if cancel.is_cancelled() {
                    return;
                }
                let is_first = first_batch;
                first_batch = false;
                let _ = this.update_in(cx, |shell, window, cx| {
                    sess_for_task.update(cx, |s, cx| {
                        if is_first {
                            s.entries.clear();
                            s.oid_to_index.clear();
                        }
                        for (commit, graph) in batch {
                            let ix = s.entries.len();
                            s.oid_to_index.insert(commit.id, ix);
                            s.entries.push(CommitListEntry { commit, graph });
                        }
                        s.loading_history = false;
                        cx.notify();
                    });
                    if is_first {
                        shell.reconcile_commit_selection(&sess_for_task, window, cx);
                    }
                    shell.notify_panels(cx);
                });
            }

            let walk_res = walk_job.await;
            if cancel.is_cancelled() {
                return;
            }

            let _ = this.update_in(cx, |shell, window, cx| {
                sess_for_task.update(cx, |s, cx| {
                    if first_batch {
                        s.entries.clear();
                        s.oid_to_index.clear();
                        s.selected_commit_ix = None;
                        s.selected_commit_id = None;
                        s.commit_details = None;
                        s.current_diff = None;
                    }
                    s.loading_history = false;
                    s.updating_snapshot = false;
                    if let Err(err) = walk_res {
                        s.history_error = Some(err.to_string());
                    }
                    cx.notify();
                });
                if first_batch {
                    sess_for_task.update(cx, |s, cx| s.sync_diff_files(cx));
                } else {
                    shell.reconcile_commit_selection(&sess_for_task, window, cx);
                }
                shell.finish_history(&sess_for_task, window, cx);
                shell.notify_panels(cx);
            });
        });

        session_ent.update(cx, |s, _| {
            s.history_task = Some(task);
        });
    }

    fn reconcile_commit_selection(
        &mut self,
        session_ent: &Entity<RepoTabSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target_ix = {
            let s = session_ent.read(cx);
            if s.entries.is_empty() {
                None
            } else if let Some(wanted) = s.selected_commit_id
                && let Some(&ix) = s.oid_to_index.get(&wanted)
            {
                Some(ix)
            } else {
                Some(0)
            }
        };

        if let Some(ix) = target_ix {
            self.select_commit_for_session(session_ent.clone(), ix, false, window, cx);
        }
    }

    pub fn select_commit_index(
        &mut self,
        ix: usize,
        scroll: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(sess) = self.active_session() {
            self.select_commit_for_session(sess, ix, scroll, window, cx);
        }
    }

    fn select_commit_for_session(
        &mut self,
        session_ent: Entity<RepoTabSession>,
        ix: usize,
        scroll: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = session_ent.update(cx, |s, cx| {
            let entry = s.entries.get(ix)?;
            let oid = entry.commit.id;
            let parent = entry.commit.parents.first().copied();
            let already_loaded = s.selected_commit_id == Some(oid)
                && (s.loading_details
                    || s.commit_details
                        .as_ref()
                        .is_some_and(|d| d.summary_info.id == oid));
            if already_loaded && s.selected_commit_ix == Some(ix) {
                return None;
            }
            s.selected_commit_ix = Some(ix);
            s.selected_commit_id = Some(oid);
            if !already_loaded {
                s.selected_parent_ix = 0;
                s.selected_file_path = None;
                s.force_large_diff = false;
            }
            if scroll {
                s.graph_scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
            }
            cx.notify();
            Some((oid, parent, already_loaded))
        });

        let Some((oid, parent, already_loaded)) = selection else {
            return;
        };

        self.persist_repo_ui_state(&session_ent, cx);
        self.notify_panels(cx);

        if !already_loaded {
            self.spawn_commit_details_and_diff(session_ent, oid, parent, window, cx);
        }
    }

    fn spawn_commit_details_and_diff(
        &mut self,
        session_ent: Entity<RepoTabSession>,
        commit_id: CommitId,
        parent_id: Option<CommitId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let history_for_details = AppState::global(cx).history_service.clone();
        let handle = session_ent.read(cx).handle.clone();

        session_ent.update(cx, |s, _| {
            s.loading_details = true;
        });

        let handle_details = handle.clone();
        let sess_details = session_ent.clone();
        let details_task = cx.spawn_in(window, async move |this, cx| {
            let job = cx
                .background_spawn(async move {
                    history_for_details.commit_details(&handle_details, &commit_id)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                sess_details.update(cx, |s, cx| {
                    if s.selected_commit_id == Some(commit_id) {
                        s.loading_details = false;
                        if let Ok(details) = job {
                            s.set_commit_details(details);
                        }
                        cx.notify();
                    }
                });
                shell.notify_panels(cx);
            });
        });

        session_ent.update(cx, |s, _| {
            s.details_task = Some(details_task);
        });

        self.reload_session_diff(session_ent, commit_id, parent_id, window, cx);
    }

    fn reload_session_diff(
        &mut self,
        session_ent: Entity<RepoTabSession>,
        commit_id: CommitId,
        parent_id: Option<CommitId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let history_service = AppState::global(cx).history_service.clone();
        let context_lines = AppState::global(cx).prefs.diff.context_lines;
        let (handle, whitespace, force_large) = session_ent.update(cx, |s, _| {
            s.loading_diff = true;
            (s.handle.clone(), s.whitespace_mode, s.force_large_diff)
        });

        let spec = DiffSpec {
            target: DiffTarget::Commit {
                commit: commit_id,
                parent: parent_id,
                path: None,
            },
            context_lines: u32::from(context_lines),
            whitespace,
            max_file_bytes: DEFAULT_MAX_DIFF_FILE_BYTES,
            force_large_files: force_large,
        };

        let sess_diff = session_ent.clone();
        let diff_task = cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_spawn(async move { history_service.diff(&handle, &spec) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                sess_diff.update(cx, |s, cx| {
                    if s.selected_commit_id == Some(commit_id) {
                        s.loading_diff = false;
                        if let Ok(diff) = res {
                            s.current_diff = Some(diff);
                            s.sync_diff_files(cx);
                        }
                        cx.notify();
                    }
                });
                shell.notify_panels(cx);
            });
        });

        session_ent.update(cx, |s, _| {
            s.diff_task = Some(diff_task);
        });
    }

    pub fn select_changed_file(
        &mut self,
        path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sess) = self.active_session() else {
            return;
        };
        self.show_diff(window, cx);
        if sess.read(cx).selected_file_path == path {
            return;
        }
        sess.update(cx, |s, cx| {
            s.selected_file_path = path;
            s.sync_diff_files(cx);
            cx.notify();
        });
        self.panels[2].update(cx, |_, cx| cx.notify());
    }

    pub fn select_commit_parent(
        &mut self,
        parent_ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sess) = self.active_session() else {
            return;
        };
        let target = sess.update(cx, |s, cx| {
            let details = s.commit_details.as_ref()?;
            if s.selected_parent_ix == parent_ix
                || Some(details.summary_info.id) != s.selected_commit_id
            {
                return None;
            }
            let parent_oid = Some(*details.summary_info.parents.get(parent_ix)?);
            s.selected_parent_ix = parent_ix;
            s.force_large_diff = false;
            cx.notify();
            Some((details.summary_info.id, parent_oid))
        });
        if let Some((commit_id, parent_id)) = target {
            self.reload_session_diff(sess, commit_id, parent_id, window, cx);
            self.notify_panels(cx);
        }
    }

    pub fn jump_to_commit(&mut self, oid: CommitId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sess) = self.active_session() else {
            return;
        };
        let ix_opt = sess.read(cx).oid_to_index.get(&oid).copied();
        if let Some(ix) = ix_opt {
            self.select_commit_for_session(sess, ix, true, window, cx);
        }
    }

    pub fn force_load_large_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shared.workspace_mode.get() == WorkspaceMode::Changes {
            if let Some(sess) = self.active_session() {
                sess.update(cx, |s, _| s.changes.force_large = true);
                self.reload_change_diff(sess, window, cx);
            }
            return;
        }
        let Some(sess) = self.active_session() else {
            return;
        };
        let target = sess.update(cx, |s, _| {
            s.force_large_diff = true;
            let commit_id = s.selected_commit_id?;
            let parent_id = s
                .commit_details
                .as_ref()
                .and_then(|d| d.summary_info.parents.get(s.selected_parent_ix).copied());
            Some((commit_id, parent_id))
        });
        if let Some((commit_id, parent_id)) = target {
            self.reload_session_diff(sess, commit_id, parent_id, window, cx);
            self.notify_panels(cx);
        }
    }

    fn move_focused_selection(
        &mut self,
        step: ListStep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.showing_welcome || self.tabs.is_empty() {
            let len = AppState::global(cx).recent_repos.len();
            if len > 0 {
                self.welcome_cursor_ix = step.apply(self.welcome_cursor_ix, len);
                cx.notify();
            }
            return;
        }

        let Some(sess) = self.active_session() else {
            return;
        };

        if self.shared.workspace_mode.get() == WorkspaceMode::Changes
            && self.shared.active_focus.get() != FocusArea::Sidebar
        {
            let state = &sess.read(cx).changes;
            if self.shared.active_focus.get() == FocusArea::MainList {
                let visible = state.visible_indices().collect::<Vec<_>>();
                if !visible.is_empty() {
                    let current = visible
                        .iter()
                        .position(|&ix| Some(ix) == state.selected)
                        .unwrap_or(0);
                    self.select_change(visible[step.apply(current, visible.len())], window, cx);
                }
            }
            return;
        }
        match self.shared.active_focus.get() {
            FocusArea::Sidebar => {
                sess.update(cx, |s, cx| {
                    s.sidebar_cursor_ix = step.apply(s.sidebar_cursor_ix, s.sidebar_nav.len());
                    s.sidebar_scroll.scroll_to_item(
                        s.sidebar_nav[s.sidebar_cursor_ix],
                        ScrollStrategy::Nearest,
                    );
                    cx.notify();
                });
                self.panels[0].update(cx, |_, cx| cx.notify());
            }
            FocusArea::MainList => {
                let next_ix = {
                    let s = sess.read(cx);
                    let len = s.entries.len();
                    if len == 0 {
                        None
                    } else {
                        let cur = s.selected_commit_ix.unwrap_or(0);
                        Some(step.apply(cur, len))
                    }
                };
                if let Some(ix) = next_ix {
                    self.select_commit_for_session(sess, ix, true, window, cx);
                }
            }
            FocusArea::RightPane => {
                let next_path = {
                    let s = sess.read(cx);
                    if let Some(details) = &s.commit_details
                        && !details.files.is_empty()
                    {
                        let total = details.files.len() + 1;
                        let cur = s
                            .selected_file_path
                            .as_ref()
                            .and_then(|p| details.files.iter().position(|f| &f.path == p))
                            .map(|ix| ix + 1)
                            .unwrap_or(0);
                        let next = step.apply(cur, total);
                        if next != cur {
                            // A distant row may have no measured height yet. Anchor by
                            // index instead of estimating its offset from unmeasured rows.
                            if s.inspector_scroll.bounds_for_item(next).is_some() {
                                s.inspector_scroll.scroll_to_reveal_item(next);
                            } else {
                                s.inspector_scroll.scroll_to(gpui_kit::ListOffset {
                                    item_ix: next,
                                    offset_in_item: px(0.),
                                });
                            }
                        }
                        if next == 0 {
                            Some(None)
                        } else {
                            Some(Some(details.files[next - 1].path.clone()))
                        }
                    } else {
                        None
                    }
                };
                if let Some(path_choice) = next_path {
                    self.select_changed_file(path_choice, window, cx);
                }
            }
            FocusArea::BottomDiff | FocusArea::GitOutput => {
                sess.update(cx, |s, cx| {
                    s.diff_state.update(cx, |diff, cx| match step {
                        ListStep::Next | ListStep::Last => diff.next_change(cx),
                        ListStep::Prev | ListStep::First => diff.previous_change(cx),
                    });
                });
            }
        }
    }

    fn activate_focused_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_welcome || self.tabs.is_empty() {
            let path_opt = AppState::global(cx)
                .recent_repos
                .get(self.welcome_cursor_ix)
                .map(|r| r.path.clone());
            if let Some(path) = path_opt {
                self.open_repository_path(path, window, cx);
            }
            return;
        }

        let Some(sess) = self.active_session() else {
            return;
        };

        if self.shared.workspace_mode.get() == WorkspaceMode::Changes
            && self.shared.active_focus.get() != FocusArea::Sidebar
        {
            if self.shared.active_focus.get() == FocusArea::MainList {
                self.focus_area(FocusArea::BottomDiff, window, cx);
            }
            return;
        }
        match self.shared.active_focus.get() {
            FocusArea::Sidebar => {
                self.set_graph_scope(sess.read(cx).sidebar_scope(), window, cx);
            }
            FocusArea::MainList => {
                self.focus_area(FocusArea::BottomDiff, window, cx);
            }
            FocusArea::RightPane => {
                self.focus_area(FocusArea::BottomDiff, window, cx);
            }
            FocusArea::BottomDiff | FocusArea::GitOutput => {}
        }
    }

    fn focus_area(&mut self, area: FocusArea, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_session().is_none() {
            return;
        }
        let idx = usize::from(area.number() - 1);
        let handle = self.panels[idx].read(cx).focus_handle(cx);
        if self.shared.active_focus.get() == area
            && handle.is_focused(window)
            && handle.is_rendered(window)
        {
            return;
        }
        self.shared.active_focus.set(area);
        self.layout.reveal(area, self.shared.workspace_mode.get());
        handle.focus(window, cx);
        self.notify_panels(cx);
        cx.notify();
    }

    fn set_workspace_mode(
        &mut self,
        mode: WorkspaceMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.showing_welcome && self.shared.workspace_mode.get() == mode {
            return;
        }
        if self.showing_welcome && !self.tabs.is_empty() {
            self.showing_welcome = false;
            self.sync_shared_session(cx);
        }
        if self.shared.workspace_mode.get() != mode {
            self.shared.workspace_mode.set(mode);
            self.layout.output = false;
            self.notify_panels(cx);
            cx.notify();
        }
        match mode {
            WorkspaceMode::History => self.focus_area(FocusArea::MainList, window, cx),
            WorkspaceMode::Changes => {
                if let Some(session) = self.active_session() {
                    self.refresh_changes(session, window, cx);
                    self.show_diff(window, cx);
                }
                self.focus_area(FocusArea::MainList, window, cx);
            }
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

#[derive(Debug, Clone, Copy)]
enum ListStep {
    Next,
    Prev,
    First,
    Last,
}

impl ListStep {
    fn apply(self, cur: usize, len: usize) -> usize {
        if len == 0 {
            return 0;
        }
        match self {
            Self::Next => (cur + 1).min(len - 1),
            Self::Prev => cur.saturating_sub(1),
            Self::First => 0,
            Self::Last => len - 1,
        }
    }
}

impl Focusable for GroveShell {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for GroveShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = AppState::global(cx);
        let theme = state.active_theme.clone();
        let i18n = state.i18n.clone();
        let is_welcome = self.showing_welcome || self.tabs.is_empty();
        let title_bar = self.window_toolbar(window, cx);
        let status_bar = self.footer(cx);
        let body = if is_welcome {
            let weak_open = cx.weak_entity();
            let weak_pin = cx.weak_entity();
            let weak_rm = cx.weak_entity();
            let callbacks = WelcomeCallbacks {
                on_open_path: Rc::new(move |path, window, cx| {
                    let _ = weak_open.update(cx, |shell, cx| {
                        shell.open_repository_path(path, window, cx);
                    });
                }),
                on_toggle_pin: Rc::new(move |repo_id, pinned, _window, cx| {
                    let _ = weak_pin.update(cx, |shell, cx| {
                        shell.toggle_pin_recent(repo_id, pinned, cx);
                    });
                }),
                on_remove_recent: Rc::new(move |repo_id, _window, cx| {
                    let _ = weak_rm.update(cx, |shell, cx| {
                        shell.remove_recent_repo(repo_id, cx);
                    });
                }),
            };
            div()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .child(render_welcome_screen(
                    &AppState::global(cx).recent_repos,
                    self.welcome_cursor_ix,
                    self.welcome_error.as_deref(),
                    &i18n,
                    &theme,
                    callbacks,
                ))
        } else {
            div()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .min_h_0()
                .child(self.workspace(window))
        };

        v_flex()
            .id("grove-window-shell")
            .role(gpui_kit::Role::Group)
            .aria_label("Grove")
            .key_context("GroveShell")
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(to_hsla(theme.colors.bg_app))
            .text_size(px(theme.typography.body_size))
            .text_color(to_hsla(theme.colors.fg_primary))
            .font_family(SharedString::from(theme.typography.ui_font_family.clone()))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                if let Some(first) = paths.paths().first() {
                    this.open_repository_path(first.clone(), window, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &ShowCommandPalette, window, cx| {
                open_command_palette(window, cx);
            }))
            .on_action(cx.listener(|_, _: &ShowShortcuts, window, cx| {
                open_shortcuts_dialog(window, cx);
            }))
            .on_action(cx.listener(|_, _: &OpenSettings, window, cx| {
                open_settings_dialog(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenRepository, window, cx| {
                this.prompt_open_repository(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseRepositoryTab, window, cx| {
                AppState::record_command_execution("repo.close_tab", cx);
                if let Some(ix) = this.active_tab_ix {
                    this.close_tab(ix, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ShowWelcome, window, cx| {
                AppState::record_command_execution("repo.welcome", cx);
                this.showing_welcome = if this.tabs.is_empty() {
                    true
                } else {
                    !this.showing_welcome
                };
                this.sync_shared_session(cx);
                if this.showing_welcome {
                    this.focus_handle.focus(window, cx);
                } else {
                    this.panels[1].read(cx).focus_handle(cx).focus(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NextRepositoryTab, window, cx| {
                AppState::record_command_execution("repo.next_tab", cx);
                this.cycle_tab(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousRepositoryTab, window, cx| {
                AppState::record_command_execution("repo.prev_tab", cx);
                this.cycle_tab(-1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &RevealInFinder, _window, cx| {
                this.reveal_active_in_finder(cx);
            }))
            .on_action(cx.listener(|this, _: &RefreshRepository, window, cx| {
                AppState::record_command_execution("repo.refresh", cx);
                if let Some(sess) = this.active_session() {
                    if this.shared.workspace_mode.get() == WorkspaceMode::Changes {
                        this.refresh_changes(sess, window, cx);
                    } else {
                        this.start_history_load(sess, window, cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &crate::keymap::OpenTerminal, w, cx| {
                AppState::record_command_execution("repo.terminal", cx);
                this.open_external(true, w, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keymap::OpenEditor, w, cx| {
                AppState::record_command_execution("repo.editor", cx);
                this.open_external(false, w, cx);
            }))
            .on_action(
                cx.listener(|this, _: &crate::keymap::CopyRepoPath, _w, cx| {
                    AppState::record_command_execution("repo.path", cx);
                    if let Some(s) = this.active_session() {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            s.read(cx).handle.workdir.display().to_string(),
                        ));
                    }
                }),
            )
            .on_action(cx.listener(|this, _: &crate::keymap::EditIgnore, w, cx| {
                AppState::record_command_execution("repo.ignore", cx);
                this.edit_ignore(false, w, cx);
            }))
            .on_action(
                cx.listener(|this, _: &crate::keymap::IgnoreSelected, w, cx| {
                    AppState::record_command_execution("changes.ignore", cx);
                    this.edit_ignore(true, w, cx);
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::keymap::ToggleFileTree, _w, cx| {
                    AppState::record_command_execution("changes.toggle_tree", cx);
                    if let Some(s) = this.active_session() {
                        s.update(cx, |s, _| {
                            s.changes.tree = !s.changes.tree;
                            s.changes.folded.clear();
                        });
                        this.notify_panels(cx);
                    }
                }),
            )
            .on_action(cx.listener(|this, _: &crate::keymap::LoadTemplate, w, cx| {
                AppState::record_command_execution("composer.template", cx);
                this.load_messages(true, w, cx);
            }))
            .on_action(
                cx.listener(|this, _: &crate::keymap::RecentMessages, w, cx| {
                    AppState::record_command_execution("composer.recent", cx);
                    this.load_messages(false, w, cx);
                }),
            )
            .on_action(cx.listener(|this, _: &DiscardFile, window, cx| {
                AppState::record_command_execution("changes.discard_files", cx);
                this.discard_change(false, None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &DiscardSelection, window, cx| {
                AppState::record_command_execution("changes.discard_lines", cx);
                this.discard_change(true, None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &UndoLastCommit, window, cx| {
                AppState::record_command_execution("changes.undo_commit", cx);
                this.undo_last_commit(window, cx);
            }))
            .on_action(cx.listener(|this, _: &TogglePartialStaging, window, cx| {
                AppState::record_command_execution("changes.partial_action", cx);
                this.stage_partial(None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleFileStaging, window, cx| {
                AppState::record_command_execution("changes.stage_files", cx);
                if this.shared.workspace_mode.get() == WorkspaceMode::Changes {
                    this.toggle_stage(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FocusRefFilter, window, cx| {
                AppState::record_command_execution("history.focus_ref_filter", cx);
                this.focus_area(FocusArea::Sidebar, window, cx);
                if let Some(sess) = this.active_session() {
                    let input = sess.read(cx).ref_filter_input.clone();
                    input.update(cx, |state, cx| state.focus(window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleFirstParent, window, cx| {
                AppState::record_command_execution("history.toggle_first_parent", cx);
                if let Some(sess) = this.active_session() {
                    sess.update(cx, |s, _| {
                        s.filter.first_parent = !s.filter.first_parent;
                    });
                    this.start_history_load(sess, window, cx);
                    this.notify_panels(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleRemoteRefs, window, cx| {
                AppState::record_command_execution("history.toggle_remotes", cx);
                if let Some(sess) = this.active_session() {
                    sess.update(cx, |s, _| {
                        s.filter.hide_remotes = !s.filter.hide_remotes;
                    });
                    this.start_history_load(sess, window, cx);
                    this.notify_panels(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CopyCommitSha, _window, cx| {
                AppState::record_command_execution("history.copy_sha", cx);
                if let Some(sess) = this.active_session()
                    && let Some(oid) = sess.read(cx).selected_commit_id
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(oid.to_hex()));
                }
            }))
            .on_action(cx.listener(|this, _: &SelectNextItem, window, cx| {
                this.move_focused_selection(ListStep::Next, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectPreviousItem, window, cx| {
                this.move_focused_selection(ListStep::Prev, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectFirstItem, window, cx| {
                this.move_focused_selection(ListStep::First, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectLastItem, window, cx| {
                this.move_focused_selection(ListStep::Last, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ActivateSelectedItem, window, cx| {
                this.activate_focused_selection(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleDiffMode, _window, cx| {
                AppState::record_command_execution("diff.toggle_mode", cx);
                if let Some(sess) = this.active_session() {
                    let diff_ent = this.active_diff_entity(&sess, cx);
                    diff_ent.update(cx, |state, cx| {
                        let next = match state.mode() {
                            DiffMode::Split => DiffMode::Unified,
                            _ => DiffMode::Split,
                        };
                        // A split selection covers just one side, whereas a unified
                        // selection also includes intervening opposite-side lines.
                        if this.shared.workspace_mode.get() == WorkspaceMode::Changes {
                            state.set_selected_lines(None, cx);
                        }
                        state.set_mode(next, cx);
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleIgnoreWhitespace, window, cx| {
                AppState::record_command_execution("diff.toggle_whitespace", cx);
                if let Some(sess) = this.active_session() {
                    if this.shared.workspace_mode.get() == WorkspaceMode::Changes {
                        sess.update(cx, |s, _| {
                            s.changes.whitespace = if s.changes.whitespace == WhitespaceMode::None {
                                WhitespaceMode::IgnoreAll
                            } else {
                                WhitespaceMode::None
                            };
                        });
                        this.reload_change_diff(sess, window, cx);
                        return;
                    }
                    let target = sess.update(cx, |s, _| {
                        s.whitespace_mode = match s.whitespace_mode {
                            WhitespaceMode::None => WhitespaceMode::IgnoreAll,
                            _ => WhitespaceMode::None,
                        };
                        let commit = s.selected_commit_id?;
                        let parent = s.commit_details.as_ref().and_then(|d| {
                            d.summary_info.parents.get(s.selected_parent_ix).copied()
                        });
                        Some((commit, parent))
                    });
                    if let Some((commit, parent)) = target {
                        this.reload_session_diff(sess, commit, parent, window, cx);
                    }
                    this.notify_panels(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextHunk, window, cx| {
                AppState::record_command_execution("diff.next_hunk", cx);
                this.show_diff(window, cx);
                if this.shared.workspace_mode.get() == WorkspaceMode::Changes {
                    this.step_hunk(true, cx);
                    return;
                }
                if let Some(sess) = this.active_session() {
                    let diff_ent = this.active_diff_entity(&sess, cx);
                    diff_ent.update(cx, |state, cx| state.next_change(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &PreviousHunk, window, cx| {
                AppState::record_command_execution("diff.prev_hunk", cx);
                this.show_diff(window, cx);
                if this.shared.workspace_mode.get() == WorkspaceMode::Changes {
                    this.step_hunk(false, cx);
                    return;
                }
                if let Some(sess) = this.active_session() {
                    let diff_ent = this.active_diff_entity(&sess, cx);
                    diff_ent.update(cx, |state, cx| state.previous_change(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &SwitchToHistory, window, cx| {
                AppState::record_command_execution("workspace.history", cx);
                this.set_workspace_mode(WorkspaceMode::History, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchToChanges, window, cx| {
                AppState::record_command_execution("workspace.changes", cx);
                this.set_workspace_mode(WorkspaceMode::Changes, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusComposer, window, cx| {
                AppState::record_command_execution("workspace.composer", cx);
                this.focus_composer(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SubmitCommit, window, cx| {
                AppState::record_command_execution("changes.submit", cx);
                this.submit_commit(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleAmend, window, cx| {
                AppState::record_command_execution("changes.amend", cx);
                this.toggle_rewrite(grove_core::op::CommitMode::Amend, window, cx);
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
            .on_action(cx.listener(|this, _: &ToggleLeftDock, w, cx| {
                this.toggle_panel(FocusArea::Sidebar, w, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleRightDock, w, cx| {
                this.toggle_panel(FocusArea::RightPane, w, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleBottomDock, w, cx| {
                let area = if this.layout.output {
                    FocusArea::GitOutput
                } else {
                    FocusArea::BottomDiff
                };
                this.toggle_panel(area, w, cx);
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
            .child(body)
            .child(status_bar)
    }
}

/// Construct macOS-styled window options for Grove's main window.
pub fn main_window_options(cx: &App) -> WindowOptions {
    let translucency = AppState::global(cx).effective_translucency();
    WindowOptions {
        window_min_size: Some(size(px(960.0), px(600.0))),
        window_background: select_window_background(translucency),
        titlebar: Some(gpui_kit::TitlebarOptions {
            traffic_light_position: Some(gpui_kit::point(px(14.), px(17.))),
            ..TitleBar::title_bar_options()
        }),
        ..crate::platform::centered_window(None, size(px(1280.), px(820.)), cx)
    }
}

/// Open the primary Grove window.
pub fn open_main_window(cx: &mut App, startup_instant: Instant) -> Result<(), String> {
    crate::windows::open_or_activate(cx, main_window_options, move |window, cx| {
        cx.new(|cx| GroveShell::new(window, cx, startup_instant))
    });
    Ok(())
}

#[cfg(test)]
mod acceptance;
