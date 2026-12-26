//! A subscription belongs to the original tab, never to the active-tab index.
use std::sync::Arc;

use app_core::event::{EventSink, RepoEvent};
use gpui_kit::{AppContext as _, Context, Entity, Task, Window};
use smol::channel;

use super::{AppState, BetterGitShell, RepoTabSession};

#[derive(Default)]
pub(super) struct WatchState {
    pub task: Option<Task<()>>,
    pub ready: bool,
    pub failed: bool,
    pub pending: Refresh,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Refresh {
    pub history: bool,
    pub changes: bool,
}

impl Refresh {
    fn record(&mut self, event: RepoEvent) {
        match event {
            RepoEvent::HeadChanged | RepoEvent::RefsChanged => {
                self.history = true;
                self.changes = true;
            }
            RepoEvent::IndexChanged | RepoEvent::WorktreeChanged => self.changes = true,
            RepoEvent::CommandExecuted(_) | RepoEvent::WatchFailed(_) => {}
        }
    }

    fn take_ready(&mut self, writing: bool, history_busy: bool, changes_busy: bool) -> Self {
        Self {
            history: !writing && !history_busy && std::mem::take(&mut self.history),
            changes: !writing && !changes_busy && std::mem::take(&mut self.changes),
        }
    }
}

struct TabSink(channel::Sender<Vec<RepoEvent>>);

impl EventSink for TabSink {
    fn emit(&self, event: RepoEvent) {
        self.emit_batch(vec![event]);
    }

    fn emit_batch(&self, events: Vec<RepoEvent>) {
        let _ = self.0.try_send(events);
    }
}

impl BetterGitShell {
    pub(super) fn watch_repository(
        &mut self,
        session: &Entity<RepoTabSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let service = AppState::global(cx).repo_service.clone();
        let repo = session.read(cx).handle.clone();
        let target = session.downgrade();
        let (tx, rx) = channel::unbounded();
        let task = cx.spawn_in(window, async move |this, cx| {
            // Register before the first read so a checkout during startup isn't missed.
            let guard = cx
                .background_spawn(async move { service.watch(&repo, Arc::new(TabSink(tx))) })
                .await;
            let _ = this.update_in(cx, |shell, window, cx| {
                let Some(session) = target.upgrade() else {
                    return;
                };
                session.update(cx, |s, _| {
                    s.watch.ready = true;
                    if let Err(error) = &guard {
                        tracing::warn!(%error, "repository auto-refresh unavailable");
                        s.watch.failed = true;
                    }
                    s.watch.pending.history = true;
                });
                shell.flush_refresh(&session, window, cx);
                cx.notify();
            });
            let Ok(_guard) = guard else { return };
            while let Ok(batch) = rx.recv().await {
                let _ = this.update_in(cx, |shell, window, cx| {
                    let Some(session) = target.upgrade() else {
                        return;
                    };
                    session.update(cx, |s, _| {
                        for event in batch
                            .into_iter()
                            .chain(std::iter::from_fn(|| rx.try_recv().ok()).flatten())
                        {
                            if let RepoEvent::WatchFailed(error) = event {
                                tracing::warn!(%error, "repository watcher error");
                                s.watch.failed = true;
                            } else {
                                if s.progress.is_some() && matches!(event, RepoEvent::IndexChanged)
                                {
                                    s.watch.pending.history = true;
                                }
                                s.watch.pending.record(event);
                            }
                        }
                        // Keep status lazy for tabs that have never opened Changes.
                        if s.changes.snapshot.is_none()
                            && s.changes.status_task.is_none()
                            && s.changes.status_error.is_none()
                        {
                            s.watch.pending.changes = false;
                        }
                    });
                    shell.flush_refresh(&session, window, cx);
                    if session.read(cx).watch.failed {
                        cx.notify();
                    }
                });
            }
        });
        session.update(cx, |s, _| s.watch.task = Some(task));
    }

    /// Coalesce invalidations received during reads, writes or a confirmation
    /// dialog. Finish the current operation before scheduling one follow-up.
    pub(super) fn flush_refresh(
        &mut self,
        session: &Entity<RepoTabSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ready = session.update(cx, |s, _| {
            s.watch.pending.take_ready(
                s.changes.writing,
                s.history_task.is_some(),
                s.changes.status_task.is_some() || s.changes.diff_task.is_some(),
            )
        });
        if ready.history {
            self.start_history_load(session.clone(), window, cx);
        }
        if ready.changes {
            self.refresh_changes(session.clone(), window, cx);
        }
    }

    pub(super) fn finish_history(
        &mut self,
        session: &Entity<RepoTabSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        session.update(cx, |s, _| s.history_task = None);
        self.flush_refresh(session, window, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_and_stage_do_not_restart_history() {
        let mut pending = Refresh::default();
        pending.record(RepoEvent::WorktreeChanged);
        pending.record(RepoEvent::IndexChanged);
        assert_eq!(
            pending.take_ready(false, false, false),
            Refresh {
                changes: true,
                history: false
            }
        );
        assert_eq!(pending, Refresh::default());
    }

    #[test]
    fn busy_tab_replays_each_invalidation_once() {
        let mut pending = Refresh::default();
        pending.record(RepoEvent::HeadChanged);
        pending.record(RepoEvent::RefsChanged);
        assert_eq!(pending.take_ready(true, false, false), Refresh::default());
        assert_eq!(pending.take_ready(false, true, true), Refresh::default());
        assert_eq!(
            pending.take_ready(false, true, false),
            Refresh {
                changes: true,
                history: false
            }
        );
        assert_eq!(
            pending.take_ready(false, false, true),
            Refresh {
                changes: false,
                history: true
            }
        );
        assert_eq!(pending, Refresh::default());
    }
}
