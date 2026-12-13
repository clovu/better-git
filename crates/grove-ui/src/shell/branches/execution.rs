//! Serialize with Changes writes and refresh the originating tab even if a
//! hook failed after moving HEAD. The watcher may be unavailable or delayed.
use super::{AppState, BranchAction, BranchRequest, GroveShell, RepoTabSession};
use gpui_kit::{AppContext as _, Context, Entity, PromptButton, PromptLevel, Window};
use grove_core::{event::RepoEvent, model::GraphScopeMode};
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

impl GroveShell {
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
            if let Some(confirm) = confirm
                && confirm.await != Ok(1)
            {
                let _ = this.update_in(cx, |shell, w, cx| {
                    if let Some(session) = target.upgrade() {
                        session.update(cx, |s, _| s.changes.writing = false);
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
                        grove_core::Error::Git { stderr, .. } if !stderr.is_empty() => stderr,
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
