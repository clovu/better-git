//! Files section actions operate on snapshot rows, not the expanded tree.
use super::{AppState, BetterGitShell, RepoTabSession, composer::Write};
use crate::widgets::{icon_button, metadata};
use app_core::{I18n, model::ChangeGroup};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::dialog::{Confirm, DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{
    Disableable as _, WindowExt as _, h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::{
    AppContext as _, Context, Div, Entity, Focusable as _, ParentElement as _, Styled as _,
    WeakEntity, Window, px,
};

#[derive(Clone, Copy)]
enum GroupAction {
    Diff,
    Stage,
    Discard,
    Stash,
}

pub(super) fn buttons(
    session: &RepoTabSession,
    group: ChangeGroup,
    count: usize,
    busy: bool,
    has_git: bool,
    i18n: &I18n,
    shell: Option<WeakEntity<BetterGitShell>>,
) -> Div {
    let mut row = h_flex().gap(px(1.)).flex_shrink_0();
    if count == 0 || group == ChangeGroup::Conflicted {
        return row;
    }
    let state = &session.changes;
    let writable = has_git && !busy && state.status_error.is_none();
    let can_commit = state
        .snapshot
        .as_ref()
        .is_some_and(|snap| snap.can_commit());
    let can_stash = can_commit
        && state
            .snapshot
            .as_ref()
            .is_some_and(|snap| snap.base.head.is_some());
    let can_discard = can_commit
        && state
            .rows()
            .iter()
            .filter(|f| f.group == group)
            .all(|f| f.is_discardable());
    let control = |id: &'static str, icon, key, enabled: bool, action| {
        let weak = shell.clone();
        icon_button((id, group as usize), icon, i18n.t(key).to_owned())
            .size(px(23.))
            .disabled(!enabled || weak.is_none())
            .on_click(move |_, w, cx| {
                cx.stop_propagation();
                if let Some(weak) = &weak {
                    let _ =
                        weak.update(cx, |shell, cx| shell.run_group_action(group, action, w, cx));
                }
            })
    };
    row = row.child(control(
        "group-diff",
        IconName::FileDiff,
        "changes.group_diff",
        true,
        GroupAction::Diff,
    ));
    if group == ChangeGroup::Staged {
        row = row.child(control(
            "group-stage",
            IconName::Minus,
            "changes.unstage_all",
            writable,
            GroupAction::Stage,
        ));
    } else {
        row = row.child(control(
            "group-discard",
            IconName::Undo2,
            "changes.discard_all",
            writable && can_discard,
            GroupAction::Discard,
        ));
        row = row.child(control(
            "group-stage",
            IconName::Plus,
            "changes.stage_all",
            writable,
            GroupAction::Stage,
        ));
        if group == ChangeGroup::Unstaged {
            row = row.child(control(
                "group-stash",
                IconName::Archive,
                "changes.stash_unstaged",
                writable && can_stash,
                GroupAction::Stash,
            ));
        }
    }
    row
}

impl BetterGitShell {
    fn run_group_action(
        &mut self,
        group: ChangeGroup,
        action: GroupAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        // Writes can remove the whole section, including its focused button.
        self.focus_area(super::FocusArea::MainList, w, cx);
        let state = &session.read(cx).changes;
        if !state.rows().iter().any(|row| row.group == group) {
            return;
        }
        match action {
            GroupAction::Diff => {
                self.show_diff(w, cx);
                session.update(cx, |s, _| {
                    let state = &mut s.changes;
                    state.preview_group = Some(group);
                    state.selected = None;
                    state.marks.clear();
                    state.anchor = None;
                    state.force_large = false;
                });
                self.reload_change_diff(session, w, cx);
            }
            GroupAction::Stash => self.open_stash(session, w, cx),
            GroupAction::Stage | GroupAction::Discard => {
                if !can_write(&session, cx) {
                    return;
                }
                let files = state
                    .rows()
                    .iter()
                    .filter(|r| r.group == group)
                    .cloned()
                    .collect::<Vec<_>>();
                if matches!(action, GroupAction::Stage) {
                    self.write_changes(session, Write::Stage(files), w, cx);
                } else if files.iter().all(|f| f.is_discardable()) {
                    self.review_discard(session, files, w, cx);
                }
            }
        }
    }

    fn open_stash(
        &mut self,
        session: Entity<RepoTabSession>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !can_stash(&session, cx) {
            return;
        }
        let app = AppState::global(cx);
        let i18n = app.i18n.clone();
        let theme = app.active_theme.clone();
        let field = cx.new(|cx| {
            InputState::new(w, cx).placeholder(i18n.t("changes.stash_message").to_owned())
        });
        let input = field.clone();
        let weak = cx.weak_entity();
        w.open_dialog(cx, move |d, _, _| {
            let input = input.clone();
            let weak = weak.clone();
            let session = session.clone();
            d.title(i18n.t("changes.stash_title").to_owned())
                .w(px(520.))
                .overlay_closable(false)
                .child(
                    v_flex()
                        .gap(px(8.))
                        .child(Input::new(&input).accessibility_id("stash-message"))
                        .child(metadata(&theme).child(i18n.t("changes.stash_hint").to_owned())),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            DialogClose::new()
                                .trigger(|b| b.label(i18n.t("composer.cancel").to_owned())),
                        )
                        .child(
                            DialogAction::new().child(
                                crate::widgets::button("stash-confirm")
                                    .primary()
                                    .label(i18n.t("changes.stash").to_owned()),
                            ),
                        ),
                )
                .on_ok(move |_, w, cx| {
                    let message = input.read(cx).value().trim().to_owned();
                    if message.is_empty() {
                        return false;
                    }
                    weak.update(cx, |shell, cx| {
                        if shell.active_session().as_ref() != Some(&session)
                            || !can_stash(&session, cx)
                        {
                            return false;
                        }
                        shell.write_changes(session.clone(), Write::Stash(message), w, cx);
                        true
                    })
                    .unwrap_or(false)
                })
        });
        field.read(cx).focus_handle(cx).focus(w, cx);
        // The text input consumes Enter before the dialog sees it.
        cx.subscribe_in(
            &field,
            w,
            |_, _, event: &gpui_kit::component::input::InputEvent, w, cx| {
                if matches!(
                    event,
                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                ) {
                    w.dispatch_action(Box::new(Confirm { secondary: false }), cx);
                }
            },
        )
        .detach();
    }
}

fn can_write(session: &Entity<RepoTabSession>, cx: &gpui_kit::App) -> bool {
    let s = session.read(cx);
    s.watch.ready
        && !s.changes.writing
        && s.changes.status_task.is_none()
        && s.changes.status_error.is_none()
        && AppState::global(cx).git_version.is_some()
}

fn can_stash(session: &Entity<RepoTabSession>, cx: &gpui_kit::App) -> bool {
    can_write(session, cx)
        && session
            .read(cx)
            .changes
            .snapshot
            .as_ref()
            .is_some_and(|snap| {
                snap.can_commit()
                    && snap.base.head.is_some()
                    && snap.rows.iter().any(|f| f.group == ChangeGroup::Unstaged)
            })
}

pub(super) fn render_preview(
    state: &super::session::ChangesState,
    group: ChangeGroup,
    i18n: &I18n,
    theme: &app_theme::Theme,
    callbacks: super::diff_pane::DiffPaneCallbacks,
    cx: &gpui_kit::App,
) -> Div {
    use super::diff_pane::{DiffPaneData, render_diff_pane};
    use crate::widgets::{heading, render_empty_state, toolbar};
    let key = match group {
        ChangeGroup::Staged => "changes.staged",
        ChangeGroup::Unstaged => "changes.unstaged",
        ChangeGroup::Untracked => "changes.untracked",
        ChangeGroup::Conflicted => "changes.conflicted",
    };
    let body = if let Some(err) = &state.diff_error {
        render_empty_state(
            i18n.t("changes.diff_failed").to_owned(),
            err.clone(),
            None,
            theme,
        )
    } else {
        render_diff_pane(
            Some(DiffPaneData {
                loading: state.diff_task.is_some(),
                diff: state.diff.as_ref(),
                path: None,
                state: &state.diff_state,
                whitespace: state.whitespace,
            }),
            i18n,
            theme,
            callbacks,
            cx,
        )
    };
    let mut preview =
        v_flex()
            .size_full()
            .min_h_0()
            .child(toolbar(theme).child(heading(theme).child(format!(
                "{} · {}",
                i18n.t(key),
                i18n.t("changes.all_files")
            ))));
    if let Some(diff) = &state.diff
        && diff.files.len() > 1
    {
        use app_core::model::FileSpecialHint;
        use gpui_kit::{InteractiveElement as _, StatefulInteractiveElement as _};
        let mut notes = v_flex()
            .id("group-diff-notes")
            .max_h(px(100.))
            .overflow_y_scroll()
            .flex_shrink_0();
        let mut omitted = 0;
        for fd in &diff.files {
            if !fd.patch.trim().is_empty() {
                continue;
            }
            let key = match fd.hint {
                Some(FileSpecialHint::Binary { .. }) => "diff.binary.title",
                Some(FileSpecialHint::TooLarge { .. }) => "diff.large.title",
                Some(FileSpecialHint::SubmodulePointer { .. }) => "diff.submodule.title",
                None => "diff.identical.title",
            };
            notes = notes.child(
                metadata(theme)
                    .px(px(10.))
                    .py(px(3.))
                    .flex_shrink_0()
                    .child(format!("{} · {}", fd.file.path, i18n.t(key))),
            );
            omitted += 1;
        }
        if omitted > 0 {
            if omitted == diff.files.len() {
                return preview.child(notes.max_h(gpui_kit::relative(1.)).flex_1());
            }
            preview = preview.child(notes);
        }
    }
    preview.child(gpui_kit::div().flex_1().min_h_0().w_full().child(body))
}
