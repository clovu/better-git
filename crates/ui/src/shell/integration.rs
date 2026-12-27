//! History writes and the cross-workspace recovery strip.
use super::*;
use app_core::{
    event::RepoEvent,
    op::integration::{Control, Integration, Sequence, Strategy},
};
use gpui_kit::{PromptButton, PromptLevel, component::Disableable as _};
use std::sync::mpsc;

fn prompt(request: &Integration) -> Option<(String, String, &'static str)> {
    match request {
        Integration::Revisions(req) => Some(super::revisions::confirm(req)),
        Integration::Resolve(..) => None,
        Integration::Start {
            current,
            incoming,
            strategy,
        } => {
            let (label, detail) = match strategy {
                Strategy::FastForward => (
                    "Fast-forward",
                    "Move the current tip only if it has not diverged.",
                ),
                Strategy::MergeCommit => (
                    "Merge",
                    "Create a merge commit, even when a fast-forward is possible.",
                ),
                Strategy::Squash => ("Squash", "Stage the combined changes without committing."),
                Strategy::Rebase => (
                    "Rebase",
                    "Replay current commits on the selected branch. This rewrites history.",
                ),
            };
            Some((
                format!(
                    "{label} · {} {} {}",
                    current.short_name,
                    if *strategy == Strategy::Rebase {
                        "onto"
                    } else {
                        "←"
                    },
                    incoming.short_name
                ),
                format!(
                    "{} · {}\n{detail}",
                    current.target.short_hex(),
                    incoming.target.short_hex()
                ),
                label,
            ))
        }
        Integration::Control(p, Control::Abort) => Some((
            format!("Abort {}?", p.sequence.command()),
            "Discard conflict resolutions and return to the pre-operation state.".into(),
            "Abort",
        )),
        Integration::Control(_, Control::Skip) => Some((
            "Skip this commit?".into(),
            "This drops the current step and its conflict resolutions.".into(),
            "Skip",
        )),
        Integration::Control(_, Control::Continue) => None,
    }
}

impl BetterGitShell {
    pub(super) fn review_conflicts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        session.update(cx, |tab, _| tab.changes.reveal_conflict = true);
        if self.shared.workspace_mode.get() == WorkspaceMode::Changes {
            self.show_diff(window, cx);
            self.focus_area(FocusArea::MainList, window, cx);
            self.refresh_changes(session, window, cx);
        } else {
            self.set_workspace_mode(WorkspaceMode::Changes, window, cx);
        }
    }

    pub(super) fn operation_bar(&self, cx: &Context<Self>) -> Option<Div> {
        let session = self.active_session()?;
        let s = session.read(cx);
        let p = s.progress.as_ref()?;
        let mut title = format!("{} in progress", p.sequence.command());
        if let Some((step, total)) = p.step {
            title.push_str(&format!(" · {step}/{total}"));
        }
        let mut bar = toolbar(&AppState::global(cx).active_theme)
            .child(heading(&AppState::global(cx).active_theme).child(title));
        let weak = cx.weak_entity();
        if !p.conflicts.is_empty() {
            bar = bar.child(
                button("review-conflicts")
                    .label(format!(
                        "{} · Review",
                        if p.conflicts.len() == 1 {
                            "1 conflict".to_string()
                        } else {
                            format!("{} conflicts", p.conflicts.len())
                        }
                    ))
                    .on_click(move |_, w, cx| {
                        let _ = weak.update(cx, |shell, cx| shell.review_conflicts(w, cx));
                    }),
            );
        }
        bar = bar.child(div().flex_1());
        for (id, label, action) in [
            ("op-continue", "Continue", Control::Continue),
            ("op-skip", "Skip", Control::Skip),
            ("op-abort", "Abort…", Control::Abort),
        ] {
            if action == Control::Skip && p.sequence == Sequence::Merge {
                continue;
            }
            let weak = cx.weak_entity();
            let progress = p.clone();
            bar = bar.child(
                button(id)
                    .label(label)
                    .disabled(
                        s.changes.writing
                            || (action == Control::Continue && !p.conflicts.is_empty()),
                    )
                    .on_click(move |_, w, cx| {
                        let _ = weak.update(cx, |shell, cx| {
                            shell.integrate(Integration::Control(progress.clone(), action), w, cx)
                        });
                    }),
            );
        }
        Some(bar)
    }

    pub(super) fn integrate(
        &mut self,
        request: Integration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        if session.read(cx).changes.writing {
            return;
        }
        let service = AppState::global(cx).changes_service.clone();
        let repo = session.update(cx, |s, _| {
            s.changes.writing = true;
            s.handle.clone()
        });
        let confirm = prompt(&request).map(|(title, detail, label)| {
            window.prompt(
                PromptLevel::Warning,
                &title,
                Some(&detail),
                &[PromptButton::cancel("Cancel"), PromptButton::new(label)],
                cx,
            )
        });
        self.notify_panels(cx);
        cx.notify();
        let target = session.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let cancelled = if let Some(confirm) = confirm {
                confirm.await != Ok(1)
            } else {
                false
            };
            // Keep the timeline, target and typed branch name on Cancel.
            if !cancelled && let Integration::Revisions(revision) = &request {
                use app_core::op::history::RevisionAction;
                use gpui_kit::component::WindowExt as _;
                if matches!(
                    revision.action,
                    RevisionAction::RecoverBranch(_) | RevisionAction::Restore(_)
                ) {
                    let _ = cx.update(|w, cx| w.close_dialog(cx));
                }
            }
            let squash = matches!(
                request,
                Integration::Start {
                    strategy: Strategy::Squash,
                    ..
                }
            );
            let resolving = matches!(request, Integration::Resolve(..));
            let outcome = if cancelled {
                None
            } else {
                Some(
                    cx.background_spawn(async move {
                        let (tx, rx) = mpsc::channel();
                        let result = service.integrate(&repo, request, &tx);
                        (result, service.progress(&repo).ok().flatten(), rx)
                    })
                    .await,
                )
            };
            let _ = this.update_in(cx, |shell, w, cx| {
                let Some(session) = target.upgrade() else {
                    return;
                };
                session.update(cx, |s, _| s.changes.writing = false);
                if let Some((result, progress, rx)) = outcome {
                    let conflicted = progress.as_ref().is_some_and(|p| !p.conflicts.is_empty());
                    session.update(cx, |s, _| {
                        s.marked_commits.clear();
                        s.progress = progress;
                        for event in rx.try_iter() {
                            if let RepoEvent::CommandExecuted(record) = event {
                                s.git_output.push_back(record);
                            }
                        }
                        s.watch.pending.changes = true;
                    });
                    if shell.active_session().as_ref() == Some(&session) {
                        if conflicted && (!resolving || result.is_ok()) {
                            shell.review_conflicts(w, cx);
                        } else if squash {
                            shell.set_workspace_mode(WorkspaceMode::Changes, w, cx);
                        }
                    }
                    if resolving
                        && result.is_ok()
                        && shell.active_session().as_ref() == Some(&session)
                    {
                        use gpui_kit::component::WindowExt as _;
                        w.close_dialog(cx);
                    }
                    if let Err(err) = result
                        && (!conflicted || resolving)
                    {
                        shell.show_git_error(err, w, cx);
                    }
                    shell.start_history_load(session.clone(), w, cx);
                }
                shell.flush_refresh(&session, w, cx);
                shell.notify_panels(cx);
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn show_git_error(
        &self,
        err: app_core::Error,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let message = match err {
            app_core::Error::Git { stderr, .. } if !stderr.is_empty() => stderr,
            other => other.to_string(),
        };
        let warning = w.prompt(
            PromptLevel::Warning,
            "Git operation failed",
            Some(&message),
            &[PromptButton::new("OK")],
            cx,
        );
        cx.spawn(async move |_, _| {
            let _ = warning.await;
        })
        .detach();
    }
}
