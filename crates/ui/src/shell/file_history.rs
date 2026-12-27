//! Read-only file timeline. Selection never touches the worktree or the graph
//! until the user explicitly follows a commit.
mod blame;
mod line_history;

use super::*;
use app_core::op::history::FileRevision;
use gpui_kit::component::Selectable as _;
use gpui_kit::component::{WindowExt as _, tooltip::Tooltip};

const ROW_HEIGHT: f32 = 22.;

struct Timeline {
    code_scroll: gpui_kit::UniformListScrollHandle,
    shell: WeakEntity<BetterGitShell>,
    session: Entity<RepoTabSession>,
    revisions: Vec<FileRevision>,
    selected: usize,
    lines: Vec<SharedString>,
    widest: Option<usize>,
    note: String,
    focus: FocusHandle,
    blame: blame::Blame,
    trace: Option<line_history::Trace>,
    preview: Option<gpui_kit::Task<()>>,
}

fn message(err: app_core::Error) -> String {
    match err {
        app_core::Error::Unsupported { message } => message,
        app_core::Error::Git { stderr, .. } => stderr,
        other => other.to_string(),
    }
}

impl Timeline {
    fn load(&self, at: CommitId, path: String, cx: &mut Context<Self>) {
        let history = AppState::global(cx).history_service.clone();
        let repo = self.session.read(cx).handle.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { history.file_history(&repo, at, &path) })
                .await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(rows) if rows.is_empty() => {
                        view.note = "No commits found for this path.".into()
                    }
                    Ok(rows) => {
                        view.revisions = rows;
                        view.select(0, cx);
                    }
                    Err(e) => view.note = message(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(row) = self.revisions.get(ix) else {
            return;
        };
        self.selected = ix;
        self.code_scroll = gpui_kit::UniformListScrollHandle::new();
        self.preview = None;
        self.lines.clear();
        self.blame.clear();
        self.widest = None;
        cx.notify();
        if row.deleted {
            self.note =
                "Deleted in this commit. Select an earlier revision to view the file.".into();
            return;
        }
        self.note = "Reading file…".into();
        let history = AppState::global(cx).history_service.clone();
        let repo = self.session.read(cx).handle.clone();
        let path = row.path.clone();
        let id = row.commit.id;
        self.preview = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    history.file_text(&repo, id, &path).map(|s| {
                        s.lines()
                            .map(|line| SharedString::from(line.to_owned()))
                            .collect::<Vec<_>>()
                    })
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(lines) if lines.is_empty() => view.note = "Empty file".into(),
                    Ok(lines) => {
                        view.widest = (0..lines.len()).max_by_key(|&ix| lines[ix].len());
                        view.lines = lines;
                        view.note.clear();
                        view.load_blame(cx);
                    }
                    Err(e) => view.note = message(e),
                }
                cx.notify();
            });
        }));
    }

    fn reveal(&self, id: CommitId, w: &mut Window, cx: &mut App) {
        w.close_dialog(cx);
        let _ = self.shell.update(cx, |shell, cx| {
            if shell.active_session().as_ref() == Some(&self.session) {
                shell.reveal_commit(id, w, cx);
            }
        });
    }

    fn revision(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let row = &self.revisions[ix];
        let hit = &row.commit;
        let hover = to_hsla(theme.colors.bg_hover);
        let detail = format!("{}   {}   {}", hit.id.short_hex(), hit.author, hit.date);
        let label = if row.deleted {
            format!("Deleted · {}", hit.subject)
        } else {
            hit.subject.clone()
        };
        v_flex()
            .id(("file-revision", ix))
            .test_support()
            .role(gpui_kit::Role::Button)
            .aria_label(label.clone())
            .aria_selected(ix == self.selected)
            .w_full()
            .h(px(50.))
            .justify_center()
            .px(px(8.))
            .rounded(px(5.))
            .cursor_pointer()
            .when(ix == self.selected, |d| {
                d.bg(to_hsla(theme.colors.accent_subtle))
            })
            .when(ix != self.selected, |d| d.hover(move |s| s.bg(hover)))
            .child(heading(theme).child(label))
            .child(metadata(theme).truncate().child(detail))
            .on_click(cx.listener(move |view, _, _, cx| view.select(ix, cx)))
    }
}

impl Render for Timeline {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = AppState::global(cx).active_theme.clone();
        if let Some(trace) = &self.trace {
            return trace
                .render(&self.revisions[self.selected], &theme, w, cx)
                .into_any_element();
        }
        self.blame.measure(w, self.lines.len());
        let owner = cx.entity();
        let list = gpui_kit::uniform_list(
            "file-revisions",
            self.revisions.len(),
            move |range, _, cx| {
                let theme = AppState::global(cx).active_theme.clone();
                owner.update(cx, |view, cx| {
                    range
                        .map(|ix| view.revision(ix, &theme, cx).into_any_element())
                        .collect()
                })
            },
        )
        .size_full();
        let owner = cx.entity();
        let code = gpui_kit::uniform_list(
            ("revision-content", self.selected),
            self.lines.len(),
            move |range, _, cx| {
                let view = owner.read(cx);
                let theme = &AppState::global(cx).active_theme;
                // A partially scrolled first row may hide the only label of a long run.
                let offset = view.code_scroll.0.borrow().base_handle.offset().y;
                let start = (-offset / px(ROW_HEIGHT)).ceil() as usize;
                range
                    .map(|ix| {
                        let gutter = view.blame.gutter(ix + 1, start + 1, theme, owner.clone());
                        let hover_owner = owner.clone();
                        let owner = owner.clone();
                        let hover = to_hsla(theme.colors.bg_hover);
                        let source = h_flex()
                            .id(("history-line", ix))
                            .test_support()
                            .role(gpui_kit::Role::Button)
                            .aria_label(format!("History of line {}", ix + 1))
                            .cursor_pointer()
                            .hover(move |d| d.bg(hover))
                            .on_hover(move |over, _, cx| {
                                if *over {
                                    hover_owner.update(cx, |view, cx| view.blame.leave_gutter(cx));
                                }
                            })
                            .on_click(move |_, _, cx| {
                                owner.update(cx, |view, cx| view.trace_line(ix + 1, cx))
                            })
                            .h_full()
                            .gap(px(12.))
                            .px(px(8.))
                            .child(
                                metadata(theme)
                                    .w(px(42.))
                                    .text_right()
                                    .child((ix + 1).to_string()),
                            )
                            .child(
                                div()
                                    .font_family(theme.typography.mono_font_family.clone())
                                    .text_size(px(13.))
                                    .child(view.lines[ix].clone()),
                            );
                        h_flex().h(px(ROW_HEIGHT)).children(gutter).child(source)
                    })
                    .collect()
            },
        )
        .track_scroll(&self.code_scroll)
        .with_width_from_item(self.widest)
        .with_horizontal_sizing_behavior(gpui_kit::ListHorizontalSizingBehavior::Unconstrained)
        .size_full();
        let mut header = h_flex().gap(px(10.));
        if let Some(row) = self.revisions.get(self.selected) {
            let path = if let Some(old) = &row.previous_path {
                format!("{old} → {}", row.path)
            } else {
                row.path.clone()
            };
            let id = row.commit.id;
            header = header
                .child(
                    heading(&theme)
                        .id("revision-path")
                        .flex_1()
                        .child(path.clone())
                        .tooltip(move |w, cx| Tooltip::new(path.clone()).build(w, cx)),
                )
                .child(metadata(&theme).child(id.short_hex()))
                .when(!self.lines.is_empty() || self.blame.enabled, |d| {
                    d.child(
                        button("file-blame")
                            .label("Blame")
                            .selected(self.blame.enabled)
                            .toggled(self.blame.enabled)
                            .when(self.blame.enabled, |b| b.primary())
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.blame.enabled = !view.blame.enabled;
                                view.load_blame(cx);
                            })),
                    )
                    .when(self.blame.enabled, |d| {
                        d.child(
                            button("blame-whitespace")
                                .label("Ignore whitespace")
                                .selected(self.blame.ignore_whitespace)
                                .toggled(self.blame.ignore_whitespace)
                                .when(self.blame.ignore_whitespace, |b| b.primary())
                                .on_click(cx.listener(|view, _, _, cx| {
                                    view.blame.ignore_whitespace = !view.blame.ignore_whitespace;
                                    view.load_blame(cx);
                                })),
                        )
                    })
                })
                .child(
                    button("reveal-file-commit")
                        .label("Show in History")
                        .on_click(cx.listener(move |view, _, w, cx| view.reveal(id, w, cx))),
                );
        }
        let needed = (self.lines.len() * ROW_HEIGHT as usize + 16).max(self.revisions.len() * 50);
        let height = (w.viewport_size().height - px(235.))
            .clamp(px(160.), px(needed.clamp(180, 500) as f32));
        v_flex()
            .id("file-history-panel")
            .test_support()
            .role(gpui_kit::Role::Group)
            .aria_label("File revisions")
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|view, _: &gpui_kit::component::dialog::Confirm, w, cx| {
                    if let Some(id) = view.blame.selected {
                        view.reveal(id, w, cx);
                    }
                }),
            )
            .gap(px(10.))
            .child(header)
            .child(
                h_flex()
                    .h(height)
                    .gap(px(10.))
                    .child(div().w(gpui_kit::relative(0.33)).h_full().child(list))
                    .child(
                        div()
                            .id("historical-source")
                            .on_hover(cx.listener(|view, over: &bool, _, cx| {
                                if !*over {
                                    view.blame.leave_gutter(cx);
                                }
                            }))
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .rounded(px(6.))
                            .bg(to_hsla(theme.colors.bg_muted))
                            .py(px(8.))
                            .when(self.note.is_empty(), |d| d.child(code))
                            .when(!self.note.is_empty(), |d| {
                                d.child(div().px(px(12.)).child(self.note.clone()))
                            }),
                    ),
            )
            .when(!self.lines.is_empty(), |d| {
                d.child(self.blame.footer(&theme, cx))
            })
            .into_any_element()
    }
}

impl BetterGitShell {
    pub(super) fn file_history(
        &self,
        at: CommitId,
        path: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if w.has_active_dialog(cx) {
            return;
        }
        let Some(session) = self.active_session() else {
            return;
        };
        let shell = cx.weak_entity();
        let view = cx.new(|cx| {
            let view = Timeline {
                code_scroll: gpui_kit::UniformListScrollHandle::new(),
                shell,
                session,
                revisions: Vec::new(),
                selected: 0,
                lines: Vec::new(),
                widest: None,
                note: "Loading file history…".into(),
                focus: cx.focus_handle(),
                blame: blame::Blame::default(),
                trace: None,
                preview: None,
            };
            view.load(at, path, cx);
            view
        });
        w.open_dialog(cx, move |d, w, _| {
            d.title("File History")
                .w((w.viewport_size().width - px(48.)).min(px(1020.)))
                .child(view.clone())
        });
    }
}
