//! Three-pane text review. Git has already combined non-conflicting edits in
//! the worktree; never replace the result with an entire side's blob.
use super::*;
use app_core::op::{
    integration::Integration,
    resolution::{Choice, ConflictFile, accept_at, has_markers, starts},
};
use gpui_kit::component::{
    Disableable as _, WindowExt as _,
    input::{Textarea, TextareaState},
};

struct MergeEditor {
    file: Rc<ConflictFile>,
    panes: [Entity<TextareaState>; 3],
    undo: Vec<(SharedString, usize)>,
    last_result: Option<SharedString>,
    current: usize,
    base: Option<Entity<TextareaState>>,
    show_base: bool,
    session: WeakEntity<RepoTabSession>,
    shell: WeakEntity<BetterGitShell>,
    _changes: Subscription,
}
impl MergeEditor {
    fn apply(&self, w: &mut Window, cx: &mut Context<Self>) {
        if has_markers(&self.panes[1].read(cx).value()) {
            return;
        }
        let Some(session) = self.session.upgrade() else {
            return;
        };
        let text = self.panes[1].read(cx).value().to_string();
        let _ = self.shell.update(cx, |shell, cx| {
            if shell.active_session().as_ref() != Some(&session) || session.read(cx).changes.writing
            {
                return;
            }
            shell.integrate(
                Integration::Resolve(Box::new((*self.file).clone()), text),
                w,
                cx,
            );
        });
    }
    fn shortcut(&mut self, e: &gpui_kit::KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = &e.keystroke;
        let m = key.modifiers;
        match key.key.as_str() {
            "f7" => self.navigate(!m.shift, cx),
            "enter" if m.platform => self.apply(w, cx),
            "o" if m.alt => self.choose(Some(Choice::Left), w, cx),
            "t" if m.alt => self.choose(Some(Choice::Right), w, cx),
            "b" if m.alt => self.choose(
                Some(if m.shift {
                    Choice::RightFirst
                } else {
                    Choice::Both
                }),
                w,
                cx,
            ),
            "x" if m.alt => self.choose(Some(Choice::Neither), w, cx),
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
    }
    fn navigate(&mut self, forward: bool, cx: &mut Context<Self>) {
        let text = self.panes[1].read(cx).value();
        let count = starts(&text).count();
        if count == 0 {
            return;
        }
        self.current = (self.current.min(count - 1) + if forward { 1 } else { count - 1 }) % count;
        self.locate(cx);
    }
    fn locate(&mut self, cx: &mut Context<Self>) {
        let text = self.panes[1].read(cx).value();
        self.current = self.current.min(starts(&text).count().saturating_sub(1));
        if let Some(start) = starts(&text).nth(self.current) {
            self.panes[1].update(cx, |s, cx| s.set_selected_range(start..start + 7, cx));
        }
        cx.notify();
    }
    fn choose(&mut self, choice: Option<Choice>, w: &mut Window, cx: &mut Context<Self>) {
        let text = self.panes[1].read(cx).value();
        // A manual edit ends the undo chain. Never restore a stale whole file.
        if self.last_result.as_ref() != Some(&text) {
            self.undo.clear();
        }
        let next = if let Some(side) = choice {
            let index = self.current.min(starts(&text).count().saturating_sub(1));
            let Some(result) = accept_at(&text, index, side) else {
                return;
            };
            if self.undo.len() == 20 {
                self.undo.remove(0);
            }
            self.undo.push((text, index));
            SharedString::from(result)
        } else {
            let Some((previous, index)) = self.undo.pop() else {
                return;
            };
            self.current = index;
            previous
        };
        self.last_result = Some(next.clone());
        self.panes[1].update(cx, |s, cx| s.set_value(next, w, cx));
        self.locate(cx);
    }
}
impl Render for MergeEditor {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = &AppState::global(cx).active_theme.colors;
        let result = self.panes[1].read(cx).value();
        let remaining = starts(&result).count();
        let blocked = has_markers(&result);
        let mut panel = v_flex()
            .gap(px(10.))
            .capture_key_down(cx.listener(Self::shortcut));
        if self.file.rebasing {
            panel = panel.child(
                "Rebasing. The left side is the target branch; the right side is your commits.",
            );
        }
        let position = if remaining == 0 {
            if blocked {
                "Check conflict markers"
            } else {
                "Ready to apply"
            }
            .to_owned()
        } else {
            format!(
                "Conflict {} / {remaining}",
                (self.current + 1).min(remaining)
            )
        };
        let mut nav = h_flex().gap(px(8.)).child(position);
        for (id, label, forward) in [
            ("prev-conflict", "↑ Previous", false),
            ("next-conflict", "↓ Next", true),
        ] {
            nav = nav.child(
                button(id)
                    .label(label)
                    .disabled(remaining < 2)
                    .on_click(cx.listener(move |this, _, _, cx| this.navigate(forward, cx))),
            );
        }
        if self.base.is_some() {
            nav = nav.child(div().flex_1()).child(
                button("merge-base")
                    .label(if self.show_base {
                        "Hide base"
                    } else {
                        "Show base"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_base = !this.show_base;
                        cx.notify()
                    })),
            );
        }
        panel = panel.child(nav);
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
                    .on_scroll(cx.listener(move |this, _, _, cx| {
                        let y = this.panes[i].read(cx).scroll_y_f64();
                        for (j, pane) in this.panes.iter().enumerate() {
                            if i != j {
                                pane.update(cx, |s, cx| s.set_scroll_y_f64(y, cx));
                            }
                        }
                    }))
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
                            .aria_label(labels[i].clone())
                            .readonly(i != 1)
                            .h((w.viewport_size().height
                                * if self.show_base { 0.31 } else { 0.45 })
                            .min(px(440.))),
                    ),
            );
        }
        panel = panel.child(row);
        if self.show_base
            && let Some(base) = &self.base
        {
            panel = panel
                .child("Base version · read-only")
                .child(Textarea::new(base).readonly(true).h(px(94.)));
        }
        let mut tools = h_flex().gap(px(6.));
        for (id, label, choice) in [
            ("take-left", "Left »", Some(Choice::Left)),
            ("take-both", "Both", Some(Choice::Both)),
            ("take-right", "« Right", Some(Choice::Right)),
            ("take-reverse", "Right + left", Some(Choice::RightFirst)),
            ("take-neither", "Neither", Some(Choice::Neither)),
            ("undo-choice", "Undo choice", None),
        ] {
            tools = tools.child(
                button(id)
                    .label(label)
                    .disabled(if choice.is_some() {
                        remaining == 0
                    } else {
                        self.undo.is_empty() || self.last_result.as_ref() != Some(&result)
                    })
                    .on_click(cx.listener(move |this, _, w, cx| this.choose(choice, w, cx))),
            );
        }
        panel.child(
            tools.child(div().flex_1()).child(
                button("apply-resolution")
                    .primary()
                    .label("Apply and mark resolved")
                    .disabled(blocked)
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.apply(w, cx);
                    })),
            ),
        )
    }
}
impl BetterGitShell {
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
                let base = file.base.as_ref().map(|text| {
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
                    base,
                    show_base: false,
                    current: 0,
                    last_result: None,
                });
                view.update(cx, |s, cx| s.locate(cx));
                let center = view.read(cx).panes[1].clone();
                w.open_dialog(cx, move |d, w, _| {
                    d.w((w.viewport_size().width * 0.94).min(px(1400.)))
                        .title(title.clone())
                        .child(view.clone())
                });
                center.read(cx).focus_handle(cx).focus(w, cx);
            });
        })
        .detach();
    }
}
