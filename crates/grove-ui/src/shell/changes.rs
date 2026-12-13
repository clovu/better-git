//! Working tree file list, preview, and index actions.

use crate::keymap::{IgnoreSelected, ToggleFileTree};
use crate::widgets::{
    button, file_badge, heading, icon_button, metadata, segment, segments, toolbar,
};
use gpui_kit::TestSupportExt as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::diff::DiffFile;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, px,
};
use grove_core::I18n;
#[derive(Clone)]
struct FileDrag {
    root: std::path::PathBuf,
    files: std::rc::Rc<Vec<Change>>,
}
impl gpui_kit::Render for FileDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        div()
            .bg(to_hsla(
                AppState::global(cx).active_theme.colors.bg_elevated,
            ))
            .text_color(to_hsla(AppState::global(cx).active_theme.colors.fg_primary))
            .p(px(6.))
            .child(format!("{} · {}", self.files.len(), self.files[0].path))
    }
}

use grove_core::model::{Change, ChangeGroup, DiffScopePreference};
use grove_theme::Theme;

use super::diff_pane::{DiffPaneCallbacks, DiffPaneData, render_diff_pane};
use super::session::RepoTabSession;
use super::{GroveShell, render_no_repo_state};
use crate::app::AppState;
use crate::keymap::{DiscardFile, ToggleFileStaging};
use crate::theme::to_hsla;
use crate::widgets::render_empty_state;

const GROUPS: [(ChangeGroup, &str); 4] = [
    (ChangeGroup::Conflicted, "changes.conflicted"),
    (ChangeGroup::Staged, "changes.staged"),
    (ChangeGroup::Unstaged, "changes.unstaged"),
    (ChangeGroup::Untracked, "changes.untracked"),
];

pub(super) fn render_list(
    session: Option<&RepoTabSession>,
    shell: Option<WeakEntity<GroveShell>>,
    row_height: f32,
    has_git: bool,
    i18n: &I18n,
    theme: &Theme,
) -> Div {
    let Some(session) = session else {
        return render_no_repo_state(i18n, theme);
    };
    let state = &session.changes;
    let selected = state.selected.and_then(|ix| state.rows().get(ix));
    let stage_key = if selected.is_some_and(|r| r.group == ChangeGroup::Staged) {
        "changes.unstage"
    } else {
        "changes.stage"
    };
    let busy = !session.watch.ready || state.status_task.is_some() || state.writing;
    let files = std::rc::Rc::new(state.selection());
    let mixed = files.iter().any(|f| {
        f.group == ChangeGroup::Conflicted
            || (f.group == ChangeGroup::Staged) != (files[0].group == ChangeGroup::Staged)
    });
    let header = toolbar(theme)
        .child(heading(theme).flex_1().child("Files"))
        .child(
            icon_button(
                "tree",
                if state.tree {
                    IconName::List
                } else {
                    IconName::ListTree
                },
                i18n.t(if state.tree {
                    "changes.flat"
                } else {
                    "changes.tree"
                })
                .to_owned(),
            )
            .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleFileTree), cx)),
        )
        .child(
            icon_button(
                "discard-file",
                IconName::Undo2,
                i18n.t("discard.file_hint").to_owned(),
            )
            .disabled(!has_git || !state.can_discard(false))
            .on_click(|_, w, cx| w.dispatch_action(Box::new(DiscardFile), cx)),
        )
        .child(
            button("file-stage")
                .label(if files.len() > 1 {
                    format!("{} ({})", i18n.t(stage_key), files.len())
                } else {
                    i18n.t(stage_key).to_owned()
                })
                .tooltip("Stage or unstage selected files  Space")
                .disabled(
                    busy || mixed
                        || state.status_error.is_some()
                        || !has_git
                        || !selected.is_some_and(|r| r.group != ChangeGroup::Conflicted),
                )
                .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleFileStaging), cx)),
        );
    let mut pane = v_flex().size_full().min_h_0().child(header);
    if let Some(message) = state.status_error.as_ref().or(state.write_error.as_ref()) {
        pane = pane.child(
            div()
                .p(px(8.0))
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.status_danger))
                .child(message.clone()),
        );
    }
    if state.rows().is_empty() {
        let key = if !session.watch.ready || state.status_task.is_some() {
            "changes.loading"
        } else if state.status_error.is_some() {
            "changes.load_failed"
        } else {
            "changes.clean"
        };
        return pane.child(render_empty_state(
            i18n.t(key).to_owned(),
            String::new(),
            None,
            theme,
        ));
    }
    let mut list = v_flex()
        .id("changes-files")
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .track_scroll(&state.scroll);
    for (group, key) in GROUPS {
        let count = state.rows().iter().filter(|r| r.group == group).count();
        if count == 0 && !matches!(group, ChangeGroup::Staged | ChangeGroup::Unstaged) {
            continue;
        }
        let drop_target = shell.clone();
        list = list.child(
            div()
                .id(("drop-group", group as usize))
                .test_support()
                .on_drop(move |drag: &FileDrag, w, cx| {
                    if let Some(weak) = &drop_target {
                        let _ = weak.update(cx, |shell, cx| {
                            let Some(sess) = shell.active_session() else {
                                return;
                            };
                            if drag.root != sess.read(cx).handle.workdir
                                || group == ChangeGroup::Conflicted
                                || group == ChangeGroup::Untracked
                                || drag.files.iter().any(|f| {
                                    (f.group == ChangeGroup::Staged)
                                        == (group == ChangeGroup::Staged)
                                })
                            {
                                return;
                            }
                            shell.write_changes(
                                sess,
                                super::composer::Write::Stage(drag.files.as_ref().clone()),
                                w,
                                cx,
                            );
                        });
                    }
                })
                .h(px(row_height))
                .flex_shrink_0()
                .px(px(10.0))
                .bg(to_hsla(theme.colors.bg_muted))
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_secondary))
                .flex()
                .items_center()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .gap(px(6.))
                .child(i18n.t(key).to_owned())
                .child(metadata(theme).child(count.to_string())),
        );
        let mut last: Vec<&str> = Vec::new();
        for (ix, change) in state
            .rows()
            .iter()
            .enumerate()
            .filter(|(_, r)| r.group == group)
        {
            let weak = shell.clone();
            let mut parts = change.path.split('/').collect::<Vec<_>>();
            let name = parts.pop().unwrap_or_default();
            if state.tree {
                let same = parts.iter().zip(&last).take_while(|(a, b)| a == b).count();
                let mut path = String::new();
                for (depth, dir) in parts.iter().enumerate() {
                    path.push_str(dir);
                    path.push('/');
                    let key = (group, path.clone());
                    let closed = state.folded.contains(&key);
                    if depth >= same {
                        let weak = shell.clone();
                        list = list.child(
                            div()
                                .id(gpui_kit::SharedString::from(format!(
                                    "folder-{group:?}/{path}"
                                )))
                                .test_support()
                                .pl(px(10. + depth as f32 * 14.))
                                .h(px(row_height))
                                .flex_shrink_0()
                                .cursor_pointer()
                                .text_color(to_hsla(theme.colors.fg_secondary))
                                .child(format!("{} {dir}/", if closed { "▸" } else { "▾" }))
                                .on_click(move |_, w, cx| {
                                    if let Some(weak) = &weak {
                                        let _ = weak.update(cx, |shell, cx| {
                                            shell.fold_directory(key.clone(), w, cx)
                                        });
                                    }
                                }),
                        );
                    }
                    if closed {
                        break;
                    }
                }
                last = parts;
                if !state.visible(change) {
                    continue;
                }
            }
            let label = change
                .old_path
                .as_ref()
                .map(|old| format!("{old} → {}", change.path))
                .unwrap_or_else(|| {
                    if state.tree {
                        name.to_owned()
                    } else {
                        change.path.clone()
                    }
                });
            let badge = match group {
                ChangeGroup::Conflicted => "!",
                ChangeGroup::Untracked => "?",
                _ => change.kind.badge_letter(),
            };
            let hover = to_hsla(theme.colors.bg_hover);
            let is_selected = state.selected == Some(ix) || state.marks.contains(&ix);
            let context = shell.clone();
            let drag = FileDrag {
                root: session.handle.workdir.clone(),
                files: if is_selected {
                    files.clone()
                } else {
                    std::rc::Rc::new(vec![change.clone()])
                },
            };
            let stage = i18n
                .t(if group == ChangeGroup::Staged {
                    "changes.unstage"
                } else {
                    "changes.stage"
                })
                .to_owned();
            let discard = i18n.t("discard.action").to_owned();
            let ignore = i18n.t("changes.ignore").to_owned();
            let row = h_flex()
                .id(("change-row", ix))
                .role(gpui_kit::Role::Button)
                .aria_label(format!("{group:?} · {badge} · {}", change.path))
                .aria_selected(is_selected)
                .test_support()
                .on_drag(drag, |d, _, _, cx| cx.new(|_| d.clone()))
                .h(px(row_height))
                .flex_shrink_0()
                .w_full()
                .min_w_0()
                .pl(px(12.
                    + if state.tree {
                        last.len().min(8) as f32 * 14.
                    } else {
                        0.
                    }))
                .pr(px(10.))
                .gap(px(8.0))
                .items_center()
                .cursor_pointer()
                .hover(move |s| if is_selected { s } else { s.bg(hover) })
                .child(file_badge(change.kind, badge, theme))
                .child(
                    div()
                        .min_w_0()
                        .max_w(gpui_kit::relative(0.72))
                        .truncate()
                        .child(name.to_owned()),
                )
                .child(metadata(theme).flex_1().min_w_0().truncate().child(
                    if let Some(old) = &change.old_path {
                        format!("← {old}")
                    } else if state.tree {
                        String::new()
                    } else {
                        change
                            .path
                            .rsplit_once('/')
                            .map(|p| p.0.to_owned())
                            .unwrap_or_default()
                    },
                ))
                .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
                .on_click(move |e, window, cx| {
                    if let Some(weak) = &weak {
                        let m = e.modifiers();
                        let _ = weak.update(cx, |shell, cx| {
                            shell.mark_change(ix, m.platform || m.control, m.shift, window, cx)
                        });
                    }
                });
            let row = if group == ChangeGroup::Conflicted {
                let path = change.path.clone();
                let weak = shell.clone();
                row.child(
                    button(("resolve-file", ix))
                        .label("Resolve…")
                        .disabled(busy)
                        .on_click(move |_, w, cx| {
                            cx.stop_propagation();
                            if let Some(weak) = &weak {
                                let _ = weak.update(cx, |shell, cx| {
                                    shell.resolve_file(path.clone(), w, cx)
                                });
                            }
                        }),
                )
            } else {
                row
            };
            let row = if is_selected {
                row.bg(to_hsla(theme.colors.accent_subtle))
            } else {
                row
            };
            list = list.child(row.context_menu(move |menu, w, cx| {
                if !is_selected && let Some(weak) = &context {
                    let _ = weak.update(cx, |shell, cx| shell.select_change(ix, w, cx));
                }
                let menu = menu.menu(stage.clone(), Box::new(ToggleFileStaging));
                let menu = if group == ChangeGroup::Staged {
                    menu
                } else {
                    menu.menu(discard.clone(), Box::new(DiscardFile))
                };
                if group == ChangeGroup::Untracked {
                    menu.menu(ignore.clone(), Box::new(IgnoreSelected))
                } else {
                    menu
                }
            }));
        }
    }
    pane.child(list)
}

pub(super) fn render_preview(
    session: &RepoTabSession,
    shell: Option<WeakEntity<GroveShell>>,
    i18n: &I18n,
    theme: &Theme,
    callbacks: DiffPaneCallbacks,
    cx: &App,
) -> Div {
    let state = &session.changes;
    let selected = state.selected.and_then(|ix| state.rows().get(ix));
    let Some(file) = selected else {
        return render_empty_state(
            i18n.t("changes.no_selection").to_owned(),
            String::new(),
            None,
            theme,
        );
    };
    if file.group == ChangeGroup::Conflicted {
        return render_empty_state(
            file.path.clone(),
            i18n.t("changes.conflict_hint").to_owned(),
            None,
            theme,
        );
    }
    let mut scopes = segments(theme);
    for (scope, key) in [
        (DiffScopePreference::All, "changes.all"),
        (DiffScopePreference::Unstaged, "changes.unstaged"),
        (DiffScopePreference::Staged, "changes.staged"),
    ] {
        let weak = shell.clone();
        let btn = segment(key, i18n.t(key).to_owned(), state.scope == scope, theme);
        scopes = scopes.child(btn.on_click(move |_, window, cx| {
            if let Some(weak) = &weak {
                let _ = weak.update(cx, |shell, cx| shell.set_change_scope(scope, window, cx));
            }
        }));
    }
    let scopes = toolbar(theme)
        .flex_wrap()
        .justify_between()
        .child(scopes)
        .child(super::partial::controls(state, shell, cx));
    let preview = if let Some(err) = &state.diff_error {
        render_empty_state(
            i18n.t("changes.diff_failed").to_owned(),
            err.clone(),
            None,
            theme,
        )
    } else if state
        .diff
        .as_ref()
        .is_some_and(|diff| diff.files.is_empty())
    {
        render_empty_state(
            i18n.t("changes.empty_scope").to_owned(),
            file.path.clone(),
            None,
            theme,
        )
    } else {
        render_diff_pane(
            Some(DiffPaneData {
                loading: state.diff_task.is_some(),
                diff: state.diff.as_ref(),
                path: Some(&file.path),
                state: &state.diff_state,
                whitespace: state.whitespace,
            }),
            i18n,
            theme,
            callbacks,
            cx,
        )
    };
    v_flex()
        .size_full()
        .min_h_0()
        .child(scopes)
        .child(div().flex_1().min_h_0().w_full().child(preview))
}

pub(super) fn render_output(
    session: Option<&RepoTabSession>,
    shell: Option<WeakEntity<GroveShell>>,
    i18n: &I18n,
    theme: &Theme,
) -> Div {
    let Some(session) = session.filter(|s| !s.git_output.is_empty()) else {
        return render_empty_state(
            i18n.t("git_output.empty.title").to_owned(),
            i18n.t("git_output.empty.subtitle").to_owned(),
            Some(("5", "5")),
            theme,
        );
    };
    let filter = shell.clone();
    let toggle = button("filter-errors")
        .ghost()
        .label(
            i18n.t(if session.failures_only {
                "git_output.all"
            } else {
                "git_output.failures"
            })
            .to_owned(),
        )
        .on_click(move |_, _, cx| {
            if let Some(weak) = &filter {
                let _ = weak.update(cx, |shell, cx| {
                    if let Some(s) = shell.active_session() {
                        s.update(cx, |s, _| s.failures_only = !s.failures_only);
                        shell.panels[4].update(cx, |_, cx| cx.notify());
                    }
                });
            }
        });
    let no_failures =
        session.failures_only && session.git_output.iter().all(|r| r.exit_code == Some(0));
    v_flex()
        .size_full()
        .child(
            toolbar(theme)
                .child(
                    heading(theme)
                        .flex_1()
                        .child(i18n.t("statusbar.git_output").to_owned()),
                )
                .child(toggle),
        )
        .children(no_failures.then(|| {
            metadata(theme)
                .p(px(16.))
                .child(i18n.t("git_output.no_failures").to_owned())
        }))
        .child(
            v_flex()
                .id("change-command-log")
                .p(px(12.))
                .font_family(theme.typography.mono_font_family.clone())
                .text_size(px(theme.typography.secondary_size))
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .gap(px(6.0))
                .children(
                    session
                        .git_output
                        .iter()
                        .enumerate()
                        .rev()
                        .filter(|(_, r)| !session.failures_only || r.exit_code != Some(0))
                        .map(|(ix, record)| {
                            let weak = shell.clone();
                            let expanded = !session.collapsed_commands.contains(&ix);
                            let time = crate::util::time::format_utc_timestamp(
                                record
                                    .started_at
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .unwrap_or_default()
                                    .as_secs() as i64,
                            );
                            let exit = record
                                .exit_code
                                .map(|code| code.to_string())
                                .unwrap_or_else(|| "—".to_owned());
                            let mut row = v_flex()
                                .w_full()
                                .gap(px(2.0))
                                .pb(px(6.0))
                                .border_b_1()
                                .border_color(to_hsla(theme.colors.border_default))
                                .text_size(px(theme.typography.caption_size))
                                .child(
                                    div()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(to_hsla(if record.exit_code == Some(0) {
                                            theme.colors.fg_primary
                                        } else {
                                            theme.colors.status_danger
                                        }))
                                        .child(record.command_line.clone()),
                                )
                                .child(div().text_color(to_hsla(theme.colors.fg_secondary)).child(
                                    format!(
                                        "{time} · {} {exit} · {} ms",
                                        i18n.t("git_output.exit"),
                                        record.duration.as_millis()
                                    ),
                                ));
                            for output in [&record.stdout, &record.stderr]
                                .into_iter()
                                .filter(|_| expanded)
                            {
                                if !output.trim().is_empty() {
                                    row = row.child(div().child(output.trim_end().to_owned()));
                                }
                            }
                            let command = record.command_line.clone();
                            let label = i18n.t("git_output.copy").to_owned();
                            row.id(("command-log", ix))
                                .role(gpui_kit::Role::Button)
                                .aria_label(record.command_line.clone())
                                .aria_expanded(expanded)
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    if let Some(weak) = &weak {
                                        let _ = weak.update(cx, |shell, cx| {
                                            if let Some(s) = shell.active_session() {
                                                s.update(cx, |s, _| {
                                                    if !s.collapsed_commands.remove(&ix) {
                                                        s.collapsed_commands.insert(ix);
                                                    }
                                                });
                                                shell.panels[4].update(cx, |_, cx| cx.notify());
                                            }
                                        });
                                    }
                                })
                                .context_menu(move |menu, _, _| {
                                    let command = command.clone();
                                    menu.item(
                                        gpui_kit::component::menu::PopupMenuItem::new(
                                            label.clone(),
                                        )
                                        .on_click(
                                            move |_, _, cx| {
                                                cx.write_to_clipboard(
                                                    gpui_kit::ClipboardItem::new_string(
                                                        command.clone(),
                                                    ),
                                                )
                                            },
                                        ),
                                    )
                                })
                        }),
                ),
        )
}

impl GroveShell {
    fn fold_directory(
        &mut self,
        key: (ChangeGroup, String),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        let changed = session.update(cx, |s, _| {
            let state = &mut s.changes;
            if !state.folded.remove(&key) {
                state.folded.insert(key);
            }
            state.marks.clear();
            state.anchor = None;
            if state
                .selected
                .and_then(|ix| state.rows().get(ix))
                .is_some_and(|row| state.visible(row))
            {
                return false;
            }
            let next = state.visible_indices().next();
            state.selected = next;
            state.scope = next.map(|ix| state.rows()[ix].scope()).unwrap_or_default();
            state.force_large = false;
            true
        });
        if changed {
            self.reload_change_diff(session, w, cx)
        } else {
            self.notify_changes(&session, cx)
        }
    }
    fn notify_changes(&self, session: &Entity<RepoTabSession>, cx: &mut Context<Self>) {
        if self.active_session().as_ref() == Some(session)
            && self.shared.workspace_mode.get() == grove_core::model::WorkspaceMode::Changes
        {
            for panel in &self.panels[1..=3] {
                panel.update(cx, |_, cx| cx.notify());
            }
        }
    }
    pub(super) fn refresh_changes(
        &mut self,
        session: Entity<RepoTabSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !session.read(cx).watch.ready || session.read(cx).changes.writing {
            session.update(cx, |s, _| s.watch.pending.changes = true);
            return;
        }
        let service = AppState::global(cx).changes_service.clone();
        let repo = session.read(cx).handle.clone();
        let target = session.downgrade();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { service.snapshot(&repo) })
                .await;
            let _ = cx.update(|window, cx| {
                let (Some(shell), Some(target)) = (this.upgrade(), target.upgrade()) else {
                    return;
                };
                shell.update(cx, |shell, cx| {
                    let preserve = target.update(cx, |s, _| {
                        let state = &mut s.changes;
                        state.status_task = None;
                        match result {
                            Ok(snapshot) => {
                                let rows = &snapshot.rows;
                                let old = state.selected.and_then(|ix| state.rows().get(ix));
                                let next = old
                                    .and_then(|file| reselect(rows, file))
                                    .filter(|&ix| state.visible(&rows[ix]))
                                    .or_else(|| rows.iter().position(|row| state.visible(row)));
                                let same = old.is_some() && old == next.and_then(|ix| rows.get(ix));
                                if !same {
                                    state.scope =
                                        next.map(|ix| rows[ix].scope()).unwrap_or_default();
                                    state.force_large = false;
                                }
                                let marks = state
                                    .marks
                                    .iter()
                                    .filter_map(|&ix| state.rows().get(ix))
                                    .filter_map(|old| rows.iter().position(|r| r == old))
                                    .collect::<std::collections::BTreeSet<_>>();
                                state.marks = if same && marks.len() == state.marks.len() {
                                    marks
                                } else {
                                    Default::default()
                                };
                                state.anchor = next;
                                state.snapshot = Some(snapshot);
                                state.selected = next;
                                same
                            }
                            Err(err) => {
                                state.status_error = Some(err.to_string());
                                false
                            }
                        }
                    });
                    shell.load_change_diff(target.clone(), preserve, window, cx);
                    shell.flush_refresh(&target, window, cx);
                });
            });
        });
        session.update(cx, |s, _| {
            s.watch.pending.changes = false;
            s.changes.status_error = None;
            s.changes.status_task = Some(task);
        });
        self.notify_changes(&session, cx);
    }

    pub(super) fn select_change(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_change(ix, false, false, window, cx);
    }
    fn mark_change(
        &mut self,
        ix: usize,
        toggle: bool,
        range: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        let state = &session.read(cx).changes;
        if ix >= state.rows().len() || !state.visible(&state.rows()[ix]) {
            return;
        }
        let unchanged = !toggle && !range && state.selected == Some(ix) && state.marks.is_empty();
        self.show_diff(window, cx);
        if unchanged {
            return;
        }
        let changed = session.update(cx, |s, _| {
            let state = &mut s.changes;
            let mut ix = ix;
            if range {
                let anchor = state.anchor.or(state.selected).unwrap_or(ix);
                state.anchor = Some(anchor);
                state.marks = (anchor.min(ix)..=anchor.max(ix))
                    .filter(|&i| state.visible(&state.rows()[i]))
                    .collect();
            } else if toggle {
                if let Some(old) = state.selected {
                    state.marks.insert(old);
                }
                if state.marks.len() > 1 && state.marks.remove(&ix) {
                    ix = *state.marks.last().unwrap();
                } else {
                    state.marks.insert(ix);
                }
                state.anchor = Some(ix);
            } else {
                state.marks.clear();
                state.anchor = Some(ix);
            }
            let Some(file) = state.rows().get(ix) else {
                return false;
            };
            if state.selected == Some(ix) {
                return false;
            }
            state.scope = file.scope();
            state.selected = Some(ix);
            state.force_large = false;
            // Group headers are drop targets even if one side is empty.
            let prefix = &state.rows()[..=ix];
            let mut offset = GROUPS
                .iter()
                .filter(|(g, _)| {
                    matches!(g, ChangeGroup::Staged | ChangeGroup::Unstaged)
                        && *g <= prefix[ix].group
                        || prefix.iter().any(|r| r.group == *g)
                })
                .count();
            if state.tree {
                let mut dirs = std::collections::BTreeSet::new();
                for row in prefix {
                    for (end, _) in row.path.match_indices('/') {
                        let dir = &row.path[..=end];
                        dirs.insert((row.group, dir));
                        if state.folded.contains(&(row.group, dir.into())) {
                            break;
                        }
                    }
                }
                offset += dirs.len();
            }
            state
                .scroll
                .scroll_to_item(offset + prefix[..ix].iter().filter(|r| state.visible(r)).count());
            true
        });
        if changed {
            self.reload_change_diff(session, window, cx);
        } else {
            self.notify_changes(&session, cx);
        }
    }

    fn set_change_scope(
        &mut self,
        scope: DiffScopePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        let changed = session.update(cx, |s, _| {
            if s.changes.scope == scope {
                return false;
            }
            s.changes.scope = scope;
            s.changes.force_large = false;
            true
        });
        self.show_diff(window, cx);
        if changed {
            self.reload_change_diff(session, window, cx);
        }
    }

    pub(super) fn reload_change_diff(
        &mut self,
        session: Entity<RepoTabSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load_change_diff(session, false, window, cx);
    }

    fn load_change_diff(
        &mut self,
        session: Entity<RepoTabSession>,
        preserve: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = AppState::global(cx);
        let service = app.changes_service.clone();
        let context_lines = u32::from(app.prefs.diff.context_lines);
        let spec = session.update(cx, |s, _| {
            let state = &mut s.changes;
            state.diff_task = None;
            state.diff_error = None;
            if !preserve {
                state.diff = None;
                state.hunk = 0;
            }
            state.context_lines = context_lines;
            let file = state.preview_file()?.clone();
            if file.group == ChangeGroup::Conflicted {
                return None;
            }
            Some((
                s.handle.clone(),
                file,
                state.scope,
                state.whitespace,
                state.force_large,
            ))
        });
        if let Some((repo, file, scope, whitespace, force_large)) = spec {
            let target = session.downgrade();
            let task = cx.spawn_in(window, async move |this, cx| {
                let result = cx
                    .background_spawn(async move {
                        service.preview(&repo, &file, scope, context_lines, whitespace, force_large)
                    })
                    .await;
                let _ = this.update_in(cx, |shell, window, cx| {
                    let Some(target) = target.upgrade() else {
                        return;
                    };
                    target.update(cx, |s, cx| {
                        let state = &mut s.changes;
                        state.diff_task = None;
                        match result {
                            // set_files resets the line selection and viewport. An edit
                            // elsewhere in this repository should not disturb either.
                            Ok(diff) if state.diff.as_ref() == Some(&diff) => {}
                            Ok(diff) => {
                                state.hunk = 0;
                                let files = diff
                                    .files
                                    .iter()
                                    .filter(|f| f.hint.is_none() && !f.patch.is_empty())
                                    .filter_map(|f| DiffFile::parse(&f.patch).ok())
                                    .flatten()
                                    .collect::<Vec<_>>();
                                state
                                    .diff_state
                                    .update(cx, |diff, cx| diff.set_files(files, cx));
                                state.diff = Some(diff);
                            }
                            Err(err) => {
                                state.diff = None;
                                state.diff_error = Some(err.to_string());
                            }
                        }
                    });
                    shell.flush_refresh(&target, window, cx);
                    shell.panels[3].update(cx, |_, cx| cx.notify());
                });
            });
            session.update(cx, |s, _| s.changes.diff_task = Some(task));
        }
        self.notify_changes(&session, cx);
    }

    pub(super) fn toggle_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        let app = AppState::global(cx);
        if app.git_version.is_none() {
            return;
        }
        let state = &session.read(cx).changes;
        let Some(file) = state.selected.and_then(|ix| state.rows().get(ix)) else {
            return;
        };
        if file.group != ChangeGroup::Conflicted {
            let files = state.selection();
            self.write_changes(session, super::composer::Write::Stage(files), window, cx);
        }
    }
}

fn reselect(rows: &[Change], old: &Change) -> Option<usize> {
    rows.iter()
        .position(|r| r.path == old.path && r.group == old.group)
        .or_else(|| rows.iter().position(|r| r.path == old.path))
}
