//! Serialize with Changes writes and refresh the originating tab even if a
//! hook failed after moving HEAD. The watcher may be unavailable or delayed.
use super::{AppState, BetterGitShell, BranchAction, BranchRequest, RepoTabSession};
use app_core::{event::RepoEvent, model::GraphScopeMode};
use gpui_kit::{AppContext as _, Context, Entity, PromptButton, PromptLevel, Window};
use std::sync::mpsc;

fn update_scope(scope: &mut GraphScopeMode, request: &BranchRequest) {
    let selected = matches!(scope,GraphScopeMode::Ref(name) if *name==request.source.full_name);
    match &request.action {
        BranchAction::Rename(new) if selected => {
            *scope = GraphScopeMode::Ref(format!("refs/heads/{new}"))
        }
        BranchAction::Delete if selected => *scope = GraphScopeMode::CurrentBranch,
        BranchAction::Switch | BranchAction::Track(_) => *scope = GraphScopeMode::CurrentBranch,
        _ => {}
    }
}

impl BetterGitShell {
    pub(super) fn run_branch(
        &mut self,
        session: Entity<RepoTabSession>,
        request: BranchRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = AppState::global(cx);
        let service = app.changes_service.clone();
        let i18n = app.i18n.clone();
        let repo = session.update(cx, |s, _| {
            s.changes.writing = true;
            s.handle.clone()
        });
        self.notify_panels(cx);
        let confirm = matches!(request.action, BranchAction::Delete).then(|| {
            window.prompt(
                PromptLevel::Warning,
                &format!(
                    "{} {}?",
                    i18n.t("branch.delete_confirm"),
                    request.source.short_name
                ),
                Some(&format!(
                    "{} · {}",
                    request.source.target.short_hex(),
                    i18n.t("branch.merged")
                )),
                &[
                    PromptButton::cancel(i18n.t("composer.cancel").to_owned()),
                    PromptButton::new(i18n.t("branch.delete_confirm").to_owned()),
                ],
                cx,
            )
        });
        let target = session.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let mut review_changes = false;
            let mut proceed = if let Some(confirm) = confirm {
                confirm.await == Ok(1)
            } else {
                true
            };
            if matches!(request.action, BranchAction::Switch | BranchAction::Track(_)) {
                let check = service.clone();
                let handle = repo.clone();
                let status = cx.background_spawn(async move { check.status(&handle) }).await;
                if !matches!(&status, Ok(files) if files.is_empty()) {
                    let prompt = this.update_in(cx, |shell, w, cx| {
                        if shell.active_session().as_ref() != Some(&session) {
                            return None;
                        }
                        if let Err(e) = status {
                            shell.show_git_error(e, w, cx);
                            return None;
                        }
                        Some(w.prompt(
                            PromptLevel::Warning,
                            "Switch with uncommitted changes?",
                            Some("Git will carry compatible edits across and refuse to overwrite conflicting files."),
                            &[
                                PromptButton::cancel("Cancel"),
                                PromptButton::new("Review Changes"),
                                PromptButton::new("Keep Changes"),
                            ],
                            cx,
                        ))
                    });
                    let answer = if let Ok(Some(prompt)) = prompt {
                        prompt.await.ok()
                    } else {
                        None
                    };
                    review_changes = answer == Some(1);
                    proceed = answer == Some(2);
                }
            }
            if !proceed {
                let _ = this.update_in(cx, |shell, w, cx| {
                    if let Some(session) = target.upgrade() {
                        session.update(cx, |s, _| s.changes.writing = false);
                        if review_changes && shell.active_session().as_ref() == Some(&session) {
                            shell.set_workspace_mode(app_core::model::WorkspaceMode::Changes, w, cx);
                        }
                        shell.flush_refresh(&session, w, cx);
                        shell.notify_panels(cx);
                    }
                });
                return;
            }
            let op = request.clone();
            let (result, events) = cx
                .background_spawn(async move {
                    let (tx, rx) = mpsc::channel();
                    let result = service.branch(&repo, op, &tx);
                    (result, rx)
                })
                .await;
            let _ = this.update_in(cx, |shell, w, cx| {
                let Some(session) = target.upgrade() else {
                    return;
                };
                session.update(cx, |s, _| {
                    s.changes.writing = false;
                    for event in events.try_iter() {
                        if let RepoEvent::CommandExecuted(record) = event {
                            s.git_output.push_back(record);
                        }
                    }
                    if result.is_ok() {
                        update_scope(&mut s.filter.mode, &request);
                    }
                    s.watch.pending.changes |=
                        s.changes.snapshot.is_some() || s.changes.status_task.is_some();
                });
                if let Err(error) = result {
                    let title = format!(
                        "{} · {}",
                        session.read(cx).record.name,
                        request.source.short_name
                    );
                    let message = match error {
                        app_core::Error::Git { stderr, .. } if !stderr.is_empty() => stderr,
                        other => other.to_string(),
                    };
                    let warning = w.prompt(
                        PromptLevel::Warning,
                        &title,
                        Some(&message),
                        &[PromptButton::new("OK")],
                        cx,
                    );
                    cx.spawn(async move |_, _| {
                        let _ = warning.await;
                    })
                    .detach();
                } else {
                    shell.persist_repo_ui_state(&session, cx);
                }
                shell.start_history_load(session.clone(), w, cx);
                shell.flush_refresh(&session, w, cx);
                shell.notify_panels(cx);
            });
        })
        .detach();
    }
}
