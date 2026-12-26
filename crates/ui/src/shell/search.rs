//! Repository-wide commit search, independent of the visible graph scope.
use super::*;
use app_core::op::history::SearchHit;
use gpui_kit::component::{
    WindowExt as _,
    command::{Command, CommandItem, CommandState},
};

struct CommitSearch {
    shell: WeakEntity<BetterGitShell>,
    session: Entity<RepoTabSession>,
    command: Entity<CommandState>,
    query: Option<String>,
    status: String,
    started: Option<Instant>,
    hits: Vec<SearchHit>,
    task: Option<gpui_kit::Task<()>>,
}
impl CommitSearch {
    fn filter(&mut self, query: String, cx: &mut Context<Self>) {
        if self.query.as_ref() == Some(&query) {
            return;
        }
        self.started = Some(Instant::now());
        self.query = Some(query.clone());
        self.hits.clear();
        self.status = "Searching…".into();
        cx.notify();
        let service = AppState::global(cx).history_service.clone();
        let repo = self.session.read(cx).handle.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            smol::Timer::after(std::time::Duration::from_millis(100)).await;
            let result = cx
                .background_spawn(async move { service.search_commits(&repo, &query) })
                .await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(hits) => {
                        view.status = match hits.len() {
                            0 => "No matching commits".into(),
                            1 => "1 match".into(),
                            60 => "Showing the first 60 matches · refine your search".into(),
                            n => format!("{n} matches"),
                        };
                        view.hits = hits;
                    }
                    Err(app_core::Error::Config { message }) => view.status = message,
                    Err(error) => view.status = error.to_string(),
                }
                cx.notify();
            });
        }));
    }
    fn choose(&self, row: usize, w: &mut Window, cx: &mut App) {
        let Some(hit) = self.hits.get(row) else {
            return;
        };
        w.close_dialog(cx);
        let _ = self.shell.update(cx, |shell, cx| {
            if shell.active_session().as_ref() == Some(&self.session) {
                shell.reveal_commit(hit.id, w, cx);
            }
        });
    }
}
impl Render for CommitSearch {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.status.clone();
        if !self.hits.is_empty()
            && let Some(start) = self.started.take()
        {
            let rows = self.hits.len();
            w.on_next_frame(move |_, _| {
                tracing::debug!(
                    elapsed_ms = start.elapsed().as_millis(),
                    rows,
                    "commit search results rendered"
                );
            });
        }
        let query = cx.weak_entity();
        let confirm = query.clone();
        v_flex()
            .gap(px(8.))
            .child("Combine filters: author:Alex  path:src  since:2025-01-01  until:2025-12-31")
            .child(
                Command::new(&self.command)
                    .filterable(false)
                    .bordered(false)
                    .empty(move |_, _, _| div().p_3().child(status.clone()))
                    .placeholder("Message or SHA · quote values containing spaces")
                    .max_h(px(345.))
                    .items(self.hits.iter().map(|hit| {
                        CommandItem::new().label(format!(
                            "{}   {}   ·   {}   ·   {}",
                            hit.id.short_hex(),
                            hit.subject,
                            hit.author,
                            hit.date
                        ))
                    }))
                    .on_query(move |q, _, cx| {
                        let _ = query.update(cx, |view, cx| view.filter(q.to_string(), cx));
                    })
                    .on_confirm(move |path, w, cx| {
                        let _ = confirm.update(cx, |view, cx| view.choose(path.row, w, cx));
                    })
                    .on_cancel(|w, cx| w.close_dialog(cx)),
            )
            .when(!self.hits.is_empty(), |v| v.child(self.status.clone()))
    }
}
impl BetterGitShell {
    pub(super) fn search_commits(&self, w: &mut Window, cx: &mut Context<Self>) {
        if w.has_active_dialog(cx) {
            return;
        }
        let Some(session) = self.active_session() else {
            return;
        };
        let shell = cx.weak_entity();
        let view = cx.new(|cx| {
            let mut view = CommitSearch {
                shell,
                session,
                command: cx.new(|cx| CommandState::new(w, cx)),
                query: None,
                status: String::new(),
                started: None,
                hits: Vec::new(),
                task: None,
            };
            view.filter(String::new(), cx);
            view
        });
        let focus = view.read(cx).command.clone();
        w.open_dialog(cx, move |d, w, _| {
            d.title("Search commits · All branches")
                .w((w.viewport_size().width - px(48.)).min(px(720.)))
                .child(view.clone())
        });
        w.on_next_frame(move |w, cx| focus.update(cx, |state, cx| state.focus(w, cx)));
    }
    pub(super) fn reveal_commit(&mut self, id: CommitId, w: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        self.set_workspace_mode(WorkspaceMode::History, w, cx);
        let index = session.update(cx, |s, _| {
            s.marked_commits.clear();
            s.oid_to_index.get(&id).copied()
        });
        if let Some(ix) = index {
            self.select_commit_for_session(session.clone(), ix, true, w, cx);
            session
                .read(cx)
                .graph_scroll
                .scroll_to_item(ix, ScrollStrategy::Nearest);
            self.notify_panels(cx);
        } else {
            // Anchor at the immutable commit when a branch filter excludes the result.
            session.update(cx, |s, _| {
                s.details_task = None;
                s.diff_task = None;
                s.loading_details = false;
                s.selected_commit_ix = None;
                s.selected_commit_id = Some(id);
                s.graph_scroll.scroll_to_item(0, ScrollStrategy::Nearest);
            });
            self.set_graph_scope(GraphScopeMode::Ref(id.to_hex()), w, cx);
        }
    }
}
