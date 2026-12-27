//! Browse a snapshot of the stash stack. Only writes need the mutable slot;
//! both preview tabs always read the selected immutable commit.
use super::*;
use app_core::{
    model::CommitBase,
    op::{
        recovery::ReflogEntry,
        stash::{StashAction, StashRequest},
    },
};
use gpui_kit::component::{
    diff::{Diff, DiffFile},
    tooltip::Tooltip,
};

struct Browser {
    focus: FocusHandle,
    scroll: gpui_kit::UniformListScrollHandle,
    shell: WeakEntity<BetterGitShell>,
    session: Entity<RepoTabSession>,
    base: CommitBase,
    entries: Vec<ReflogEntry>,
    selected: usize,
    staged: bool,
    diff: Entity<DiffState>,
    ready: bool,
    note: String,
    confirm: Option<StashAction>,
    task: Option<gpui_kit::Task<()>>,
}

impl Browser {
    fn shortcut(&mut self, e: &gpui_kit::KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        match e.keystroke.key.as_str() {
            "escape" => {
                if self.confirm.take().is_none() {
                    w.close_dialog(cx);
                }
                cx.notify();
            }
            "up" | "down" if !self.entries.is_empty() => {
                let ix = if e.keystroke.key == "up" {
                    self.selected.saturating_sub(1)
                } else {
                    (self.selected + 1).min(self.entries.len() - 1)
                };
                if ix != self.selected {
                    self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
                    self.preview(ix, self.staged, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.confirm = None;
        self.entries.clear();
        self.ready = false;
        self.note = "Reading stashes…".into();
        let history = AppState::global(cx).history_service.clone();
        let repo = self.session.read(cx).handle.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { history.reflog(&repo, "refs/stash") })
                .await;
            let _ =
                this.update(cx, |v, cx| {
                    match result {
                        Ok(rows) if rows.is_empty() => v.note =
                            "No stashes yet. Use Stash Changes in the Files toolbar to save work."
                                .into(),
                        Ok(rows) => {
                            v.entries = rows;
                            v.preview(0, false, cx);
                        }
                        Err(e) => v.note = e.to_string(),
                    }
                    cx.notify();
                });
        }));
        cx.notify();
    }

    fn preview(&mut self, ix: usize, staged: bool, cx: &mut Context<Self>) {
        self.selected = ix;
        self.staged = staged;
        self.ready = false;
        self.confirm = None;
        self.note = "Reading saved files…".into();
        let id = self.entries[ix].id;
        let app = AppState::global(cx);
        let history = app.history_service.clone();
        let context = app.prefs.diff.context_lines.into();
        let repo = self.session.read(cx).handle.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let data = history.stash_preview(&repo, id, staged, context)?;
                    let mut note = match data.files.len() {
                        0 if staged => "No staged changes".into(),
                        0 => "No working tree changes".into(),
                        n => format!(
                            "{n} {}   +{}   −{}",
                            if n == 1 { "file" } else { "files" },
                            data.total_additions,
                            data.total_deletions
                        ),
                    };
                    let mut files = Vec::new();
                    for file in data.files {
                        match DiffFile::parse(&file.patch) {
                            Ok(parsed) if !parsed.is_empty() => files.extend(parsed),
                            _ => {
                                note.push_str(&format!("  ·  No text preview: {}", file.file.path))
                            }
                        }
                    }
                    Ok::<_, app_core::Error>((files, note))
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                match result {
                    Ok((files, note)) => {
                        v.diff = cx.new(|cx| {
                            let mut d = DiffState::new(files, cx);
                            d.set_mode(DiffMode::Unified, cx);
                            d
                        });
                        v.ready = true;
                        v.note = note;
                    }
                    Err(e) => v.note = e.to_string(),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn submit(&mut self, action: StashAction, w: &mut Window, cx: &mut Context<Self>) {
        if !self.ready {
            return;
        }
        let req = StashRequest {
            action,
            position: self.selected,
            id: self.entries[self.selected].id,
            base: self.base.clone(),
        };
        let _ = self.shell.update(cx, |shell, cx| {
            let changes = &self.session.read(cx).changes;
            if shell.active_session().as_ref() != Some(&self.session)
                || changes.writing
                || changes.status_task.is_some()
                || changes.status_error.is_some()
            {
                self.note = "Changes are not ready. Reopen Stashes after refreshing.".into();
                self.confirm = None;
                return;
            }
            w.close_dialog(cx);
            shell.write_changes(
                self.session.clone(),
                composer::Write::ManageStash(req),
                w,
                cx,
            );
        });
        cx.notify();
    }

    fn row(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let row = &self.entries[ix];
        let label = format!("stash@{{{ix}}} · {}", row.action);
        let tip = format!("{label}\n{}", row.id.to_hex());
        let hover = to_hsla(theme.colors.bg_hover);
        v_flex()
            .id(("stash-entry", ix))
            .test_support()
            .role(gpui_kit::Role::Button)
            .aria_label(label)
            .aria_selected(ix == self.selected)
            .w_full()
            .h(px(54.))
            .justify_center()
            .px(px(9.))
            .rounded(px(5.))
            .cursor_pointer()
            .when(ix == self.selected, |d| {
                d.bg(to_hsla(theme.colors.accent_subtle))
            })
            .when(ix != self.selected, |d| d.hover(move |s| s.bg(hover)))
            .child(heading(theme).truncate().child(row.action.clone()))
            .child(metadata(theme).child(format!(
                "stash@{{{ix}}}   ·   {}",
                format_relative_seconds(row.time, now_unix_seconds())
            )))
            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
            .on_click(cx.listener(move |v, _, _, cx| v.preview(ix, false, cx)))
    }

    fn controls(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let bar = h_flex().gap(px(8.));
        if let Some(action) = self.confirm {
            let (label, hint) = if action == StashAction::Drop {
                (
                    "Drop stash",
                    "Remove without applying? This cannot be undone.",
                )
            } else {
                (
                    "Pop stash",
                    "Restore files and staging, then remove this stash on success?",
                )
            };
            return bar
                .child(
                    metadata(theme)
                        .text_color(to_hsla(theme.colors.status_warning))
                        .flex_1()
                        .child(format!("stash@{{{}}} · {hint}", self.selected)),
                )
                .child(
                    button("stash-back")
                        .label("Cancel")
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.confirm = None;
                            cx.notify();
                        })),
                )
                .child(
                    button("stash-proceed")
                        .label(label)
                        .on_click(cx.listener(move |v, _, w, cx| v.submit(action, w, cx))),
                );
        }
        let enabled = self.ready && AppState::global(cx).git_version.is_some();
        let can_apply = enabled
            && self.base.head.is_some()
            && self
                .session
                .read(cx)
                .changes
                .snapshot
                .as_ref()
                .is_some_and(|s| s.can_commit());
        bar.child(
            button("stash-drop")
                .label("Drop…")
                .disabled(!enabled)
                .on_click(cx.listener(|v, _, _, cx| {
                    v.confirm = Some(StashAction::Drop);
                    cx.notify();
                })),
        )
        .child(metadata(theme).flex_1().child(if can_apply {
            "Apply restores files and staging, keeping the stash."
        } else {
            "Finish any Git operations before applying."
        }))
        .child(
            button("stash-pop")
                .label("Pop…")
                .disabled(!can_apply)
                .on_click(cx.listener(|v, _, _, cx| {
                    v.confirm = Some(StashAction::Pop);
                    cx.notify();
                })),
        )
        .child(
            button("stash-apply")
                .primary()
                .label("Apply")
                .disabled(!can_apply)
                .on_click(cx.listener(|v, _, w, cx| v.submit(StashAction::Apply, w, cx))),
        )
    }
}

impl Render for Browser {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = AppState::global(cx).active_theme.clone();
        let panel = v_flex()
            .id("stash-browser")
            .test_support()
            .role(gpui_kit::Role::Group)
            .aria_label("Saved changes")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::shortcut));
        if self.entries.is_empty() {
            return panel.p(px(12.)).child(self.note.clone());
        }
        let owner = cx.entity();
        let entries =
            gpui_kit::uniform_list("stash-list", self.entries.len(), move |range, _, cx| {
                let theme = AppState::global(cx).active_theme.clone();
                owner.update(cx, |v, cx| {
                    range
                        .map(|ix| v.row(ix, &theme, cx).into_any_element())
                        .collect()
                })
            })
            .track_scroll(&self.scroll)
            .size_full();
        let tabs = segments(&theme)
            .child(
                segment("saved-worktree", "Working tree", !self.staged, &theme)
                    .on_click(cx.listener(|v, _, _, cx| v.preview(v.selected, false, cx))),
            )
            .child(
                segment("saved-index", "Staged", self.staged, &theme)
                    .on_click(cx.listener(|v, _, _, cx| v.preview(v.selected, true, cx))),
            );
        let note = self.note.clone();
        let content = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(px(8.))
            .child(
                h_flex().gap(px(10.)).child(tabs).child(
                    metadata(&theme)
                        .id("stash-summary")
                        .flex_1()
                        .truncate()
                        .child(note.clone())
                        .tooltip(move |w, cx| Tooltip::new(note.clone()).build(w, cx)),
                ),
            )
            .when(self.ready, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(Diff::new(&self.diff).size_full()),
                )
            });
        let height = (w.viewport_size().height - px(290.)).clamp(px(165.), px(400.));
        panel
            .gap(px(14.))
            .child(
                h_flex()
                    .gap(px(12.))
                    .h(height)
                    .child(div().w(px(235.)).h_full().child(entries))
                    .child(content),
            )
            .child(self.controls(&theme, cx))
    }
}

impl BetterGitShell {
    pub(in crate::shell) fn browse_stashes(&self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        if w.has_active_dialog(cx) {
            return;
        }
        let Some(base) = session
            .read(cx)
            .changes
            .snapshot
            .as_ref()
            .map(|s| s.base.clone())
        else {
            return;
        };
        let shell = cx.weak_entity();
        let diff = cx.new(|cx| DiffState::new(Vec::new(), cx));
        let focus = cx.focus_handle();
        let view = cx.new(|cx| {
            let mut v = Browser {
                focus: focus.clone(),
                scroll: gpui_kit::UniformListScrollHandle::new(),
                session,
                shell,
                base,
                diff,
                entries: Vec::new(),
                selected: 0,
                staged: false,
                ready: false,
                note: String::new(),
                confirm: None,
                task: None,
            };
            v.load(cx);
            v
        });
        w.open_dialog(cx, move |d, w, _| {
            let cancel = view.clone();
            d.title("Stashes")
                .on_cancel(move |_, _, cx| {
                    cancel.update(cx, |v, cx| {
                        let close = v.confirm.take().is_none();
                        cx.notify();
                        close
                    })
                })
                .w((w.viewport_size().width - px(48.)).min(px(920.)))
                .child(view.clone())
        });
        w.on_next_frame(move |w, cx| focus.focus(w, cx));
    }
}
