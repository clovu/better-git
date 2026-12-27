//! Save whole paths: Changes has two selectable rows for a partially staged
//! file, but the stash must hold both versions of that path.
use super::*;
use crate::widgets::{segment, segments};
use app_core::{
    model::{Change, ChangeGroup, ChangesSnapshot},
    op::stash::{SaveStash, files_in_scope},
};
use gpui_kit::component::{
    Disableable as _, WindowExt as _,
    checkbox::Checkbox,
    input::{InputEvent, InputState},
};
use std::collections::BTreeSet;

struct SaveForm {
    shell: WeakEntity<BetterGitShell>,
    session: Entity<RepoTabSession>,
    snapshot: ChangesSnapshot,
    selected: BTreeSet<String>,
    only_selected: bool,
    untracked: bool,
    message: Entity<InputState>,
    error: Option<String>,
    _enter: Subscription,
}

impl SaveForm {
    fn files(&self) -> Vec<Change> {
        files_in_scope(
            &self.snapshot.rows,
            self.only_selected.then_some(&self.selected),
            self.untracked,
        )
    }

    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let message = self.message.read(cx).value().trim().to_owned();
        let files = self.files();
        if files.is_empty() || message.is_empty() {
            self.error = Some(
                if files.is_empty() {
                    "Choose files to stash."
                } else {
                    "Enter a stash message."
                }
                .into(),
            );
            self.message.read(cx).focus_handle(cx).focus(w, cx);
            cx.notify();
            return;
        }
        let request = SaveStash {
            base: self.snapshot.base.clone(),
            files,
            message,
        };
        let _ = self.shell.update(cx, |shell, cx| {
            let state = &self.session.read(cx).changes;
            if shell.active_session().as_ref() != Some(&self.session)
                || state.writing
                || state.status_task.is_some()
                || state.status_error.is_some()
            {
                return;
            }
            w.close_dialog(cx);
            shell.write_changes(
                self.session.clone(),
                composer::Write::SaveStash(request),
                w,
                cx,
            );
        });
    }
}

impl Render for SaveForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = AppState::global(cx).active_theme.clone();
        let files = self.files();
        let paths = files
            .iter()
            .map(|f| f.path.as_str())
            .collect::<BTreeSet<_>>();
        let scope = segments(&theme)
            .child(
                segment("stash-all", "All files", !self.only_selected, &theme).on_click(
                    cx.listener(|form, _, _, cx| {
                        form.only_selected = false;
                        form.error = None;
                        cx.notify();
                    }),
                ),
            )
            .child(
                segment(
                    "stash-selection",
                    format!("Selected ({})", self.selected.len()),
                    self.only_selected,
                    &theme,
                )
                .disabled(self.selected.is_empty())
                .on_click(cx.listener(|form, _, _, cx| {
                    form.only_selected = true;
                    form.error = None;
                    cx.notify();
                })),
            );
        let has_untracked = self.snapshot.rows.iter().any(|r| {
            r.group == ChangeGroup::Untracked
                && (!self.only_selected || self.selected.contains(&r.path))
        });
        let untracked = Checkbox::new("stash-untracked")
            .small()
            .label("Include untracked files")
            .checked(has_untracked && self.untracked)
            .disabled(!has_untracked)
            .on_change(cx.listener(|form, &value, _, cx| {
                form.untracked = value;
                form.error = None;
                cx.notify();
            }));
        let count = paths.len();
        let list = v_flex()
            .id("stash-paths")
            .max_h(px(124.))
            .overflow_y_scroll()
            .rounded(px(5.))
            .p(px(8.))
            .bg(to_hsla(theme.colors.bg_muted))
            .when(paths.is_empty(), |d| {
                d.child("No files in this scope. Include untracked files or change the selection.")
            })
            .children(
                paths
                    .into_iter()
                    .map(|path| div().flex_shrink_0().child(path.to_owned())),
            );
        let controls = h_flex()
            .justify_end()
            .gap(px(8.))
            .child(
                button("stash-cancel")
                    .label("Cancel")
                    .on_click(|_, w, cx| w.close_dialog(cx)),
            )
            .child(
                button("stash-confirm")
                    .primary()
                    .label(if count == 1 {
                        "Stash 1 file".into()
                    } else {
                        format!("Stash {count} files")
                    })
                    .disabled(count == 0)
                    .on_click(cx.listener(|view, _, w, cx| view.submit(w, cx))),
            );
        v_flex()
            .gap(px(10.))
            .child(h_flex().justify_between().child(scope).child(untracked))
            .child(metadata(&theme).child("Save both staged and unstaged changes for these paths:"))
            .child(list)
            .child(Input::new(&self.message).accessibility_id("save-stash-message"))
            .when_some(self.error.clone(), |d, msg| {
                d.child(
                    metadata(&theme)
                        .text_color(to_hsla(theme.colors.status_danger))
                        .child(msg),
                )
            })
            .child(controls)
    }
}

impl BetterGitShell {
    pub(super) fn save_stash_dialog(
        &self,
        only_selected: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        if w.has_active_dialog(cx) {
            return;
        }
        let state = &session.read(cx).changes;
        let Some(snapshot) = state.snapshot.clone() else {
            return;
        };
        if state.writing || snapshot.rows.is_empty() {
            return;
        }
        if !snapshot.can_commit() || snapshot.base.head.is_none() {
            self.show_git_error(
                app_core::Error::Unsupported {
                    message: "Stashing requires an existing commit and no operation in progress."
                        .into(),
                },
                w,
                cx,
            );
            return;
        }
        let selected = state
            .selection()
            .into_iter()
            .map(|r| r.path)
            .collect::<BTreeSet<_>>();
        let untracked = if only_selected {
            snapshot
                .rows
                .iter()
                .any(|r| r.group == ChangeGroup::Untracked && selected.contains(&r.path))
        } else {
            snapshot
                .rows
                .iter()
                .all(|r| r.group == ChangeGroup::Untracked)
        };
        let message = cx.new(|cx| InputState::new(w, cx).placeholder("Stash message"));
        let shell = cx.weak_entity();
        let view = cx.new(|cx: &mut Context<SaveForm>| {
            let enter = cx.subscribe_in(&message, w, |view, _, event, w, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    w.dispatch_action(
                        Box::new(gpui_kit::component::dialog::Confirm { secondary: false }),
                        cx,
                    );
                } else if matches!(event, InputEvent::Change) && view.error.take().is_some() {
                    cx.notify();
                }
            });
            SaveForm {
                shell,
                session,
                snapshot,
                selected,
                only_selected,
                untracked,
                message: message.clone(),
                error: None,
                _enter: enter,
            }
        });
        w.open_dialog(cx, move |d, _, _| {
            let confirm = view.clone();
            d.title("Stash Changes")
                .on_ok(move |_, w, cx| {
                    confirm.update(cx, |v, cx| v.submit(w, cx));
                    false
                })
                .w(px(560.))
                .overlay_closable(false)
                .child(view.clone())
        });
        w.on_next_frame(move |w, cx| message.update(cx, |state, cx| state.focus(w, cx)));
    }
}
mod browser;
