//! Transfers live on their originating tab. Creation lives on the window.
mod dialog;
mod setup;
use super::*;
pub(super) use dialog::Entry;
use gpui_kit::{
    PromptButton, PromptLevel,
    component::{WindowExt as _, input::InputState},
};
use grove_core::{
    event::RepoEvent,
    op::sync::{Sync, Transfer},
};
use std::sync::mpsc;

fn field(
    value: &str,
    hint: &'static str,
    w: &mut Window,
    cx: &mut Context<GroveShell>,
) -> Entity<InputState> {
    cx.new(|cx| {
        let mut input = InputState::new(w, cx).placeholder(hint);
        input.set_value(value.to_owned(), w, cx);
        input
    })
}
impl GroveShell {
    pub(super) fn transfer_bar(&self, w: &mut Window, cx: &App) -> Option<impl IntoElement> {
        let session = self.active_session();
        let job = session
            .as_ref()
            .and_then(|s| s.read(cx).transfer.clone())
            .or_else(|| self.creating.clone())?;
        w.request_animation_frame();
        Some(
            h_flex().px(px(12.)).gap(px(12.)).child(job.status()).child(
                button("cancel-transfer")
                    .label(if job.cancel.is_cancelled() {
                        "Cancelling…"
                    } else {
                        "Cancel"
                    })
                    .on_click(move |_, _, _| job.cancel.cancel()),
            ),
        )
    }
    pub(super) fn fetch_on_open(
        &mut self,
        session: Entity<RepoTabSession>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prefs = &AppState::global(cx).prefs.git;
        if !prefs.fetch_on_open {
            return;
        }
        let prune = prefs.prune_on_fetch;
        let service = AppState::global(cx).changes_service.clone();
        let handle = session.read(cx).handle.clone();
        cx.spawn_in(w, async move |this, cx| {
            let any = cx
                .background_spawn(
                    async move { service.remotes(&handle).is_ok_and(|r| !r.is_empty()) },
                )
                .await;
            if any {
                let _ = this.update_in(cx, |shell, w, cx| {
                    if shell.tabs.contains(&session) {
                        shell.run_sync(
                            session,
                            Sync::Fetch {
                                remote: None,
                                prune,
                            },
                            None,
                            w,
                            cx,
                        );
                    }
                });
            }
        })
        .detach();
    }
    pub(super) fn run_sync(
        &mut self,
        session: Entity<RepoTabSession>,
        request: Sync,
        review: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if session.read(cx).changes.writing {
            return;
        }
        let confirm = review.map(|title| {
            w.prompt(
                PromptLevel::Warning,
                &title,
                None,
                &[PromptButton::cancel("Cancel"), PromptButton::new("Proceed")],
                cx,
            )
        });
        let service = AppState::global(cx).changes_service.clone();
        let handle = session.update(cx, |s, _| {
            s.changes.writing = true;
            s.handle.clone()
        });
        let job = Transfer::default();
        job.report("Connecting…");
        self.notify_panels(cx);
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let approved = if let Some(p) = confirm {
                p.await == Ok(1)
            } else {
                true
            };
            let outcome = if approved {
                let task = job.clone();
                if this
                    .update_in(cx, |_, _, cx| {
                        session.update(cx, |s, _| s.transfer = Some(task));
                        cx.notify()
                    })
                    .is_err()
                {
                    return;
                }
                Some(
                    cx.background_spawn(async move {
                        let (tx, rx) = mpsc::channel();
                        let result = service.sync(&handle, &request, &job, &tx);
                        (result, service.progress(&handle).ok().flatten(), rx)
                    })
                    .await,
                )
            } else {
                None
            };
            let _ = this.update_in(cx, |shell, w, cx| {
                session.update(cx, |s, _| {
                    s.transfer = None;
                    s.changes.writing = false;
                });
                if let Some((result, progress, rx)) = outcome {
                    let conflicts = progress.as_ref().is_some_and(|p| !p.conflicts.is_empty());
                    session.update(cx, |s, _| {
                        s.progress = progress;
                        for event in rx.try_iter() {
                            if let RepoEvent::CommandExecuted(record) = event {
                                s.git_output.push_back(record);
                            }
                        }
                        s.watch.pending.history = true;
                        s.watch.pending.changes = true;
                    });
                    if shell.active_session().as_ref() == Some(&session) {
                        if conflicts {
                            shell.set_workspace_mode(WorkspaceMode::Changes, w, cx);
                        } else if let Err(err) = result
                            && !matches!(err, grove_core::Error::Cancelled)
                        {
                            shell.show_git_error(err, w, cx);
                        }
                    }
                }
                shell.flush_refresh(&session, w, cx);
                shell.notify_panels(cx);
                cx.notify();
            });
        })
        .detach();
    }
}
