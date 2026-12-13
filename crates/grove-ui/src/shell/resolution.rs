//! Three-pane text review. Git has already combined non-conflicting edits in
//! the worktree; never replace the result with an entire side's blob.
use super::*;
use gpui_kit::component::{
    Disableable as _, WindowExt as _,
    input::{Textarea, TextareaState},
};
use grove_core::op::{
    integration::Integration,
    resolution::{Choice, ConflictFile, accept, has_markers},
};

struct MergeEditor {
    file: Rc<ConflictFile>,
    panes: [Entity<TextareaState>; 3],
    undo: Vec<String>,
    session: WeakEntity<RepoTabSession>,
    shell: WeakEntity<GroveShell>,
    _changes: Subscription,
}
impl MergeEditor {
    fn choose(&mut self, choice: Option<Choice>, w: &mut Window, cx: &mut Context<Self>) {
        let text = self.panes[1].read(cx).value().to_string();
        let next = match choice {
            Some(side) => {
                let Some(result) = accept(&text, side) else {
                    return;
                };
                if self.undo.len() == 20 {
                    self.undo.remove(0);
                }
                self.undo.push(text);
                result
            }
            None => {
                let Some(previous) = self.undo.pop() else {
                    return;
                };
                previous
            }
        };
        self.panes[1].update(cx, |s, cx| s.set_value(next, w, cx));
        cx.notify();
    }
}
impl Render for MergeEditor {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = &AppState::global(cx).active_theme.colors;
        let result = self.panes[1].read(cx).value();
        let remaining = result.lines().filter(|l| l.starts_with("<<<<<<< ")).count();
        let blocked = has_markers(&result);
        let mut panel = v_flex().gap(px(10.));
        if self.file.rebasing {
            panel = panel.child(
                "Rebasing. The left side is the target branch; the right side is your commits.",
            );
        }
        let mut row = h_flex().w_full().gap(px(8.));
        let labels = [
            self.file.labels[0].clone(),
            format!("Merge result · {remaining} unresolved"),
            self.file.labels[1].clone(),
        ];
        let tints = [
            colors.conflict_ours_bg,
            if blocked {
                colors.conflict_both_bg
            } else {
                colors.conflict_resolved_bg
            },
            colors.conflict_theirs_bg,
        ];
        for (i, state) in self.panes.iter().enumerate() {
            row = row.child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .bg(to_hsla(tints[i]))
                            .p(px(6.))
                            .truncate()
                            .child(labels[i].clone()),
                    )
                    .child(
                        Textarea::new(state)
                            .readonly(i != 1)
                            .h((w.viewport_size().height * 0.48).min(px(440.))),
                    ),
            );
        }
        let mut tools = h_flex().gap(px(6.));
        for (id, label, choice) in [
            ("take-left", "Left »", Some(Choice::Left)),
            ("take-both", "Both", Some(Choice::Both)),
            ("take-right", "« Right", Some(Choice::Right)),
            ("undo-choice", "Undo choice", None),
        ] {
            tools = tools.child(
                button(id)
                    .label(label)
                    .disabled(if choice.is_some() {
                        remaining == 0
                    } else {
                        self.undo.is_empty()
                    })
                    .on_click(cx.listener(move |this, _, w, cx| this.choose(choice, w, cx))),
            );
        }
        panel.child(row).child(
            tools.child(div().flex_1()).child(
                button("apply-resolution")
                    .primary()
                    .label("Apply and mark resolved")
                    .disabled(blocked)
                    .on_click(cx.listener(|this, _, w, cx| {
                        let Some(session) = this.session.upgrade() else {
                            return;
                        };
                        let text = this.panes[1].read(cx).value().to_string();
                        let _ = this.shell.update(cx, |shell, cx| {
                            if shell.active_session().as_ref() != Some(&session)
                                || session.read(cx).changes.writing
                            {
                                return;
                            }
                            shell.integrate(
                                Integration::Resolve(Box::new((*this.file).clone()), text),
                                w,
                                cx,
                            );
                        });
                    })),
            ),
        )
    }
}
impl GroveShell {
    pub(super) fn resolve_file(&mut self, path: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        let service = AppState::global(cx).changes_service.clone();
        let repo = session.read(cx).handle.clone();
        cx.spawn_in(w, async move |this, cx| {
            let file = cx
                .background_spawn(async move { service.conflict(&repo, &path) })
                .await;
            let _ = this.update_in(cx, |shell, w, cx| {
                if shell.active_session().as_ref() != Some(&session) {
                    return;
                }
                let file = match file {
                    Ok(file) => Rc::new(file),
                    Err(err) => return shell.show_git_error(err, w, cx),
                };
                let title = format!("Resolve conflicts · {}", file.stamp.path);
                let panes = [&file.left, &file.text, &file.right].map(|text| {
                    cx.new(|cx| {
                        let mut editor = TextareaState::new(w, cx);
                        editor.set_value(text.clone(), w, cx);
                        editor
                    })
                });
                let weak = cx.weak_entity();
                let view = cx.new(|cx| MergeEditor {
                    _changes: cx.observe(&panes[1], |_, _, cx| cx.notify()),
                    panes,
                    file,
                    session: session.downgrade(),
                    shell: weak,
                    undo: Vec::new(),
                });
                w.open_dialog(cx, move |d, w, _| {
                    d.w((w.viewport_size().width * 0.94).min(px(1400.)))
                        .title(title.clone())
                        .child(view.clone())
                });
            });
        })
        .detach();
    }
}
