//! Tab-local commit drafts and the Changes workspace write lifecycle.
use std::sync::mpsc;

use crate::widgets::{button, icon_button, segment, segments};
use app_core::event::RepoEvent;
use app_core::model::{
    Change, ChangeGroup, ChangesSnapshot, CommitId, FocusArea, UndoTarget, WorkspaceMode,
};
use app_core::op::{CommitMode, CommitRequest, DiscardRequest, PatchSelection, StageSelection};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, InteractiveElement as _, ParentElement as _,
    PromptButton, PromptLevel, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    div, px,
};

use super::session::{ChangesState, RepoTabSession};
use super::{BetterGitShell, render_no_repo_state};
use crate::app::AppState;
use crate::keymap::{SubmitCommit, UndoLastCommit};
use crate::theme::to_hsla;

struct Draft {
    summary: Entity<InputState>,
    body: Entity<TextareaState>,
    sign_off: bool,
}

impl Draft {
    fn new(window: &mut Window, cx: &mut Context<RepoTabSession>) -> Self {
        let i18n = AppState::global(cx).i18n.clone();
        Self {
            summary: cx.new(|cx| {
                InputState::new(window, cx).placeholder(i18n.t("composer.summary").to_owned())
            }),
            body: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder(i18n.t("composer.description").to_owned())
            }),
            sign_off: false,
        }
    }

    fn reset(&mut self, message: &str, window: &mut Window, cx: &mut App) {
        let (summary, body) = split_message(message);
        self.summary
            .update(cx, |s, cx| s.set_value(summary.to_owned(), window, cx));
        self.body
            .update(cx, |s, cx| s.set_value(body.to_owned(), window, cx));
        self.sign_off = false;
    }
}

fn split_message(message: &str) -> (&str, &str) {
    let (summary, body) = message.split_once('\n').unwrap_or((message, ""));
    (
        summary.trim_end_matches('\r'),
        body.trim_start_matches(['\r', '\n'])
            .trim_end_matches(['\r', '\n']),
    )
}

pub(super) struct Composer {
    new: Draft,
    rewrite: Draft,
    target: Option<(CommitId, Option<String>)>,
    mode: CommitMode,
    error: Option<String>,
}

impl Composer {
    pub(super) fn new(window: &mut Window, cx: &mut Context<RepoTabSession>) -> Self {
        Self {
            new: Draft::new(window, cx),
            rewrite: Draft::new(window, cx),
            target: None,
            mode: CommitMode::New,
            error: None,
        }
    }

    pub(super) fn summaries(&self) -> [Entity<InputState>; 2] {
        [self.new.summary.clone(), self.rewrite.summary.clone()]
    }

    pub(super) fn insert_message(&mut self, message: &str, w: &mut Window, cx: &mut App) {
        if self.mode != CommitMode::New
            || !self.new.summary.read(cx).value().is_empty()
            || !self.new.body.read(cx).value().is_empty()
        {
            self.error = Some(
                AppState::global(cx)
                    .i18n
                    .t("composer.keep_draft")
                    .to_owned(),
            );
            return;
        }
        let sign = self.new.sign_off;
        self.new.reset(message, w, cx);
        self.new.sign_off = sign;
        self.error = None;
    }
    fn draft(&self) -> &Draft {
        if self.mode == CommitMode::New {
            &self.new
        } else {
            &self.rewrite
        }
    }

    fn draft_mut(&mut self) -> &mut Draft {
        if self.mode == CommitMode::New {
            &mut self.new
        } else {
            &mut self.rewrite
        }
    }

    fn same_target(&self, snapshot: &ChangesSnapshot) -> bool {
        self.target.as_ref().is_some_and(|(id, branch)| {
            Some(*id) == snapshot.base.head && *branch == snapshot.base.branch
        })
    }
}

fn blocked(state: &ChangesState, cx: &App) -> Option<&'static str> {
    if AppState::global(cx).git_version.is_none() {
        return Some("composer.no_git");
    }
    if state.writing {
        return Some("composer.busy");
    }
    if state.status_error.is_some() {
        return Some("changes.load_failed");
    }
    let Some(snapshot) = state
        .snapshot
        .as_ref()
        .filter(|_| state.status_task.is_none())
    else {
        return Some("changes.loading");
    };
    if !snapshot.can_commit() {
        return Some("composer.conflict");
    }
    let composer = &state.composer;
    if composer.mode == CommitMode::New {
        if snapshot.base.staged.is_empty() {
            return Some("composer.stage_first");
        }
    } else if !composer.same_target(snapshot) {
        return Some("composer.stale");
    }
    if composer.draft().summary.read(cx).value().trim().is_empty() {
        return Some("composer.summary");
    }
    None
}

fn action_key(mode: CommitMode) -> &'static str {
    match mode {
        CommitMode::New => "composer.commit",
        CommitMode::Amend => "composer.amend",
        CommitMode::Reword => "composer.reword",
    }
}

pub(super) fn render(
    session: Option<&RepoTabSession>,
    shell: Option<WeakEntity<BetterGitShell>>,
    cx: &App,
) -> Div {
    let app = AppState::global(cx);
    let theme = &app.active_theme;
    let i18n = &app.i18n;
    let Some(session) = session else {
        return render_no_repo_state(i18n, theme);
    };
    let state = &session.changes;
    let composer = &state.composer;
    let draft = composer.draft();
    let snapshot = state.snapshot.as_ref();
    let count = snapshot.map_or(0, |s| s.base.staged.len());
    let can_rewrite = snapshot
        .is_some_and(|s| s.base.head.is_some() && s.previous_message.is_some())
        && state.status_task.is_none()
        && state.status_error.is_none();
    let mut choices = segments(theme);
    for (mode, id) in [
        (CommitMode::New, "commit-new"),
        (CommitMode::Amend, "commit-amend"),
        (CommitMode::Reword, "commit-reword"),
    ] {
        let weak = shell.clone();
        let button = segment(
            id,
            i18n.t(action_key(mode)).to_owned(),
            composer.mode == mode,
            theme,
        )
        .disabled(state.writing || (mode != CommitMode::New && !can_rewrite));
        choices = choices.child(button.on_click(move |_, window, cx| {
            if let Some(weak) = &weak {
                let _ = weak.update(cx, |shell, cx| shell.set_commit_mode(mode, window, cx));
            }
        }));
    }
    let mut pane = v_flex()
        .id("commit-composer")
        .size_full()
        .overflow_y_scroll()
        .p(px(12.))
        .gap(px(8.));
    let caption = || {
        div()
            .text_size(px(theme.typography.caption_size))
            .text_color(to_hsla(theme.colors.fg_secondary))
    };
    let mut tools = h_flex()
        .w_full()
        .gap(px(4.))
        .child(choices)
        .child(div().flex_1());
    let mut rewrite_hint = None;
    if let Some((id, _)) = &composer.target
        && composer.mode != CommitMode::New
    {
        let key = if composer.mode == CommitMode::Reword {
            "composer.message_only"
        } else {
            "composer.include_staged"
        };
        rewrite_hint = Some(caption().child(format!("{} · {}", id.short_hex(), i18n.t(key))));
    }
    let mode = composer.mode;
    if mode == CommitMode::New {
        let busy = state.writing
            || !draft.summary.read(cx).value().is_empty()
            || !draft.body.read(cx).value().is_empty();
        tools = tools
            .child(
                icon_button(
                    "template",
                    IconName::FileText,
                    i18n.t("composer.template").to_owned(),
                )
                .disabled(busy)
                .on_click(|_, w, cx| w.dispatch_action(Box::new(crate::keymap::LoadTemplate), cx)),
            )
            .child(
                icon_button(
                    "recent",
                    IconName::Clock,
                    i18n.t("composer.recent").to_owned(),
                )
                .disabled(busy)
                .on_click(|_, w, cx| {
                    w.dispatch_action(Box::new(crate::keymap::RecentMessages), cx)
                }),
            );
    }
    pane = pane.child(tools).children(rewrite_hint);
    let label = i18n.t(action_key(mode));
    let reason = blocked(state, cx);
    let push_owner = shell.clone();
    pane = pane
        .child(Input::new(&draft.summary).disabled(state.writing))
        .child(
            Textarea::new(&draft.body)
                .h(px(76.))
                .flex_shrink_0()
                .disabled(state.writing),
        )
        .child(
            Checkbox::new("commit-signoff")
                .label(i18n.t("composer.sign_off").to_owned())
                .checked(draft.sign_off)
                .disabled(state.writing)
                .on_change(move |&checked, _, cx| {
                    if let Some(weak) = &shell {
                        let _ = weak.update(cx, |shell, cx| {
                            if let Some(session) = shell.active_session() {
                                session.update(cx, |s, _| {
                                    if !s.changes.writing {
                                        s.changes.composer.draft_mut().sign_off = checked;
                                    }
                                });
                                shell.notify_panels(cx);
                            }
                        });
                    }
                }),
        )
        .child(
            button("submit-commit")
                .h(px(30.))
                .w_full()
                .tooltip("Submit  ⌘Enter")
                .primary()
                .label(if mode == CommitMode::Reword {
                    label.to_owned()
                } else {
                    format!("{label} ({count})")
                })
                .disabled(reason.is_some())
                .on_click(|_, window, cx| window.dispatch_action(Box::new(SubmitCommit), cx)),
        );
    if mode == CommitMode::New {
        pane = pane.child(
            button("submit-and-push")
                .label("Commit & Push…")
                .disabled(reason.is_some())
                .on_click(move |_, w, cx| {
                    if let Some(owner) = &push_owner {
                        let _ = owner.update(cx, |shell, cx| shell.submit_with_review(true, w, cx));
                    }
                }),
        );
    }
    if let Some(error) = &composer.error {
        pane = pane.child(
            caption()
                .id("commit-error")
                .role(gpui_kit::Role::Alert)
                .aria_label(error.clone())
                .text_color(to_hsla(theme.colors.status_danger))
                .child(error.clone()),
        );
    }
    if let Some(key) = reason {
        pane = pane.child(caption().child(i18n.t(key).to_owned()));
    }
    if mode == CommitMode::New {
        let undo = snapshot
            .filter(|s| s.can_commit())
            .and_then(|s| s.undo.as_ref());
        let label = i18n.t("undo.action");
        pane = pane.child(
            button("undo-last-commit")
                .ghost()
                .text_color(to_hsla(theme.colors.fg_secondary))
                .label(undo.map_or_else(
                    || label.to_owned(),
                    |t| format!("{label} · {}", t.head.short_hex()),
                ))
                .disabled(
                    undo.is_none()
                        || app.git_version.is_none()
                        || state.writing
                        || state.status_task.is_some()
                        || state.status_error.is_some(),
                )
                .tooltip(
                    i18n.t(if undo.is_some() {
                        "undo.detail"
                    } else {
                        "undo.unavailable"
                    })
                    .to_owned(),
                )
                .on_click(|_, window, cx| window.dispatch_action(Box::new(UndoLastCommit), cx)),
        );
    }
    div().size_full().child(pane)
}

pub(super) enum Write {
    Stage(Vec<Change>),
    Stash(String),
    SaveStash(app_core::op::stash::SaveStash),
    ManageStash(app_core::op::stash::StashRequest),
    Files(
        app_core::model::CommitBase,
        Vec<(Change, app_core::model::WorktreeStamp)>,
    ),
    Ignore(Option<String>, String),
    Partial(StageSelection),
    Commit(CommitRequest, bool),
    Discard(Box<DiscardRequest>),
    Undo(UndoTarget),
}

impl BetterGitShell {
    pub(super) fn focus_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_welcome || self.shared.workspace_mode.get() != WorkspaceMode::Changes {
            self.set_workspace_mode(WorkspaceMode::Changes, window, cx);
        }
        if let Some(session) = self.active_session() {
            self.focus_area(FocusArea::RightPane, window, cx);
            let summary = session.read(cx).changes.composer.draft().summary.clone();
            summary.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    pub(super) fn toggle_rewrite(
        &mut self,
        mode: CommitMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        let current = session.read(cx).changes.composer.mode;
        self.set_commit_mode(
            if current == mode {
                CommitMode::New
            } else {
                mode
            },
            window,
            cx,
        );
    }

    fn set_commit_mode(&mut self, mode: CommitMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.shared.workspace_mode.get() != WorkspaceMode::Changes {
            return;
        }
        let Some(session) = self.active_session() else {
            return;
        };
        session.update(cx, |s, cx| {
            let state = &mut s.changes;
            if state.writing {
                return;
            }
            let composer = &mut state.composer;
            if mode != CommitMode::New {
                let Some(snapshot) = &state.snapshot else {
                    return;
                };
                let (Some(head), Some(message)) = (snapshot.base.head, &snapshot.previous_message)
                else {
                    return;
                };
                if state.status_task.is_some() || state.status_error.is_some() {
                    return;
                }
                if !composer.same_target(snapshot) {
                    if composer.mode != CommitMode::New {
                        return;
                    }
                    composer.rewrite.reset(message, window, cx);
                    composer.target = Some((head, snapshot.base.branch.clone()));
                }
            }
            composer.mode = mode;
            composer.error = None;
        });
        self.focus_composer(window, cx);
    }

    pub(super) fn submit_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.submit_with_review(false, window, cx);
    }
    fn submit_with_review(&mut self, push: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.shared.workspace_mode.get() != WorkspaceMode::Changes {
            return;
        }
        let Some(session) = self.active_session() else {
            return;
        };
        let state = &session.read(cx).changes;
        if blocked(state, cx).is_some() {
            return;
        }
        let Some(snapshot) = &state.snapshot else {
            return;
        };
        let draft = state.composer.draft();
        let request = CommitRequest {
            base: snapshot.base.clone(),
            mode: state.composer.mode,
            summary: draft.summary.read(cx).value().to_string(),
            description: draft.body.read(cx).value().to_string(),
            sign_off: draft.sign_off,
        };
        self.write_changes(session, Write::Commit(request, push), window, cx);
    }

    pub(super) fn undo_last_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shared.workspace_mode.get() != WorkspaceMode::Changes {
            return;
        }
        let Some(session) = self.active_session() else {
            return;
        };
        let state = &session.read(cx).changes;
        if state.composer.mode != CommitMode::New {
            return;
        }
        let Some(target) = state
            .snapshot
            .as_ref()
            .filter(|s| s.can_commit())
            .and_then(|s| s.undo.clone())
        else {
            return;
        };
        self.write_changes(session, Write::Undo(target), window, cx);
    }

    pub(super) fn write_changes(
        &mut self,
        session: Entity<RepoTabSession>,
        op: Write,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = AppState::global(cx);
        let service = app.changes_service.clone();
        let i18n = app.i18n.clone();
        let state = &session.read(cx).changes;
        if state.writing
            || (!matches!(op, Write::Ignore(..))
                && (app.git_version.is_none()
                    || state.status_task.is_some()
                    || state.status_error.is_some()))
        {
            return;
        }
        let undone_message = if matches!(&op, Write::Undo(_)) {
            state
                .snapshot
                .as_ref()
                .and_then(|s| s.previous_message.clone())
        } else {
            None
        };
        let repo = session.update(cx, |s, _| {
            s.changes.writing = true;
            s.changes.write_error = None;
            s.handle.clone()
        });
        self.notify_panels(cx);
        let confirmation = match &op {
            Write::Files(_, files) => {
                let action = i18n.t("discard.action");
                let paths = files
                    .iter()
                    .map(|(file, _)| {
                        format!(
                            "{}: {:?}",
                            i18n.t(if file.group == ChangeGroup::Untracked {
                                "discard.delete"
                            } else {
                                "discard.whole"
                            }),
                            file.path
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                Some((
                    format!("{action} ({})?", files.len()),
                    format!(
                        "{}\n{}\n\n{}",
                        repo.workdir.display(),
                        paths,
                        i18n.t("discard.batch")
                    ),
                    action,
                ))
            }
            Write::Discard(req) => {
                let untracked = req.file.group == ChangeGroup::Untracked;
                let (action, scope) = match req.selection {
                    None if untracked => (i18n.t("discard.delete"), String::new()),
                    None => (i18n.t("discard.whole"), String::new()),
                    Some(PatchSelection::Hunk(ix)) => {
                        (i18n.t("discard.hunk"), format!(" #{}", ix + 1))
                    }
                    Some(PatchSelection::Lines(a, b) | PatchSelection::UnifiedLines(a, b)) => (
                        i18n.t("discard.lines"),
                        format!(
                            " {} … {}",
                            super::partial::line_label(a),
                            super::partial::line_label(b)
                        ),
                    ),
                };
                let consequence = match (untracked, req.selection.is_some()) {
                    (true, true) => "discard.untracked_partial",
                    (true, false) => "discard.untracked",
                    (false, true) => "discard.selected",
                    (false, false) => "discard.tracked",
                };
                let title = format!("{action}{scope} · {:?}?", req.file.path);
                let detail = format!("{}\n\n{}", repo.workdir.display(), i18n.t(consequence));
                Some((title, detail, action))
            }
            Write::Undo(target) => {
                let action = i18n.t("undo.action");
                let branch = target.branch.trim_start_matches("refs/heads/");
                let title = format!("{action} · {}?", target.head.short_hex());
                let summary = undone_message
                    .as_deref()
                    .and_then(|m| m.lines().next())
                    .unwrap_or("");
                let detail = format!(
                    "{}\n{branch}: {} → {}\n{summary}\n\n{}",
                    repo.workdir.display(),
                    target.head.short_hex(),
                    target.parent.short_hex(),
                    i18n.t("undo.detail")
                );
                Some((title, detail, action))
            }
            Write::Commit(req, _) if req.mode != CommitMode::New => {
                let action = i18n.t(action_key(req.mode));
                let id = req.base.head.map(|id| id.short_hex()).unwrap_or_default();
                let scope = if req.mode == CommitMode::Reword {
                    i18n.t("composer.message_only").to_owned()
                } else {
                    format!(
                        "{} ({})",
                        i18n.t("composer.include_staged"),
                        req.base.staged.len()
                    )
                };
                let detail = format!("{}\n{}\n\n{}", repo.workdir.display(), scope, req.summary);
                Some((format!("{action} {id}?"), detail, action))
            }
            _ => None,
        };
        let confirm = confirmation.map(|(title, detail, action)| {
            window.prompt(
                PromptLevel::Warning,
                &title,
                Some(&detail),
                &[
                    PromptButton::cancel(i18n.t("composer.cancel").to_owned()),
                    PromptButton::new(action.to_owned()),
                ],
                cx,
            )
        });
        let target = session.downgrade();
        let committing = matches!(op, Write::Commit(..));
        let push = matches!(op, Write::Commit(_, true));
        let undoing = matches!(op, Write::Undo(_));
        let stash_success = match &op {
            Write::Stash(_) | Write::SaveStash(_) => Some("Changes saved to stash"),
            Write::ManageStash(req) => Some(match req.action {
                app_core::op::stash::StashAction::Apply => "Stash applied and kept",
                app_core::op::stash::StashAction::Pop => "Stash popped",
                app_core::op::stash::StashAction::Drop => "Stash dropped",
            }),
            _ => None,
        };
        let unsaved = match &op {
            Write::Ignore(_, text) => Some(text.clone()),
            _ => None,
        };
        cx.spawn_in(window, async move |this, cx| {
            if let Some(confirm) = confirm
                && confirm.await != Ok(1)
            {
                let _ = this.update_in(cx, |shell, window, cx| {
                    let Some(target) = target.upgrade() else {
                        return;
                    };
                    target.update(cx, |s, _| s.changes.writing = false);
                    shell.flush_refresh(&target, window, cx);
                    shell.notify_panels(cx);
                });
                return;
            }
            let (result, events) = cx
                .background_spawn(async move {
                    let (tx, rx) = mpsc::channel();
                    let result = match op {
                        Write::Stage(files) => service.toggle_files(&repo, files, &tx),
                        Write::SaveStash(request) => service.save_stash(&repo, request, &tx),
                        Write::ManageStash(req) => service.manage_stash(&repo, req, &tx),
                        Write::Stash(message) => service.stash_unstaged(&repo, message, &tx),
                        Write::Files(base, files) => service.discard_files(&repo, base, files, &tx),
                        Write::Ignore(original, text) => {
                            service.save_ignore(&repo, original, text, &tx)
                        }
                        Write::Partial(req) => service.stage_selection(&repo, req, &tx),
                        Write::Discard(req) => service.discard(&repo, *req, &tx),
                        Write::Undo(target) => service.undo_commit(&repo, target, &tx),
                        Write::Commit(request, _) => service.commit(&repo, request, &tx),
                    };
                    (result, rx.try_iter().collect::<Vec<_>>())
                })
                .await;
            let _ = cx.update(|window, cx| {
                let (Some(shell), Some(target)) = (this.upgrade(), target.upgrade()) else {
                    return;
                };
                shell.update(cx, |shell, cx| {
                    target.update(cx, |s, cx| {
                        s.changes.writing = false;
                        // Keep the command and exit status in Git Output. Lead with
                        // the hook's actual diagnostic in the narrow editor.
                        let mut error = result.as_ref().err().map(|err| match err {
                            app_core::Error::Unsupported { message } => message.clone(),
                            app_core::Error::Git { stderr, .. } if !stderr.trim().is_empty() => {
                                stderr.trim().to_owned()
                            }
                            _ => err.to_string(),
                        });
                        for event in events {
                            if let RepoEvent::CommandExecuted(record) = event {
                                if let Some(message) = &mut error
                                    && stash_success.is_none()
                                    && !record.stdout.is_empty()
                                {
                                    message.push('\n');
                                    message.push_str(&record.stdout);
                                }
                                s.git_output.push_back(record);
                            }
                        }
                        if committing || undoing {
                            let composer = &mut s.changes.composer;
                            composer.error = error;
                            if result.is_ok() {
                                if committing {
                                    composer.draft_mut().reset("", window, cx);
                                } else if let Some(message) = &undone_message
                                    && composer.new.summary.read(cx).value().is_empty()
                                    && composer.new.body.read(cx).value().is_empty()
                                    && !composer.new.sign_off
                                {
                                    composer.new.reset(message, window, cx);
                                }
                                composer.mode = CommitMode::New;
                                composer.target = None;
                            }
                        } else {
                            s.changes.write_error = error;
                            if stash_success.is_some() && result.is_err() {
                                s.changes.reveal_conflict = true;
                            }
                        }
                    });
                    if let (Err(error), Some(text)) = (&result, unsaved) {
                        use gpui_kit::component::WindowExt as _;
                        let editor = cx.new(|cx| {
                            let mut editor = TextareaState::new(window, cx);
                            editor.set_value(text, window, cx);
                            editor
                        });
                        let message = format!("{}: {error}", target.read(cx).record.name);
                        window.open_dialog(cx, move |d, _, _| {
                            d.title("Unsaved .gitignore — copy your edits before closing")
                                .w(px(610.))
                                .child(message.clone())
                                .child(Textarea::new(&editor).readonly(true).h(px(280.)))
                        });
                    }
                    if let Some(message) = stash_success
                        && result.is_ok()
                    {
                        use gpui_kit::component::{WindowExt as _, notification::Notification};
                        window.push_notification(Notification::success(message), cx);
                    }
                    if (committing || undoing) && result.is_ok() {
                        shell.start_history_load(target.clone(), window, cx);
                    }
                    if push && result.is_ok() && shell.active_session().as_ref() == Some(&target) {
                        shell.open_sync(super::sync::Entry::CommitAndPush, window, cx);
                    }
                    shell.refresh_changes(target.clone(), window, cx);
                    shell.flush_refresh(&target, window, cx);
                    shell.panels[4].update(cx, |_, cx| cx.notify());
                });
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prefill_preserves_body_indentation_and_paragraphs() {
        assert_eq!(
            super::split_message("subject\r\n\r\n  code\r\n\r\ntext\r\n"),
            ("subject", "  code\r\n\r\ntext")
        );
        assert_eq!(super::split_message("subject"), ("subject", ""));
        assert_eq!(super::split_message("标题\n正文\n"), ("标题", "正文"));
    }
}
