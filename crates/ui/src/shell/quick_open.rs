//! A read-only jump list; choosing a ref never switches the worktree.
use super::*;
use crate::util::fuzzy::fuzzy_filter_candidates;
use gpui_kit::component::{
    WindowExt as _,
    command::{Command, CommandItem, CommandState},
};
use std::sync::Arc;

enum Item {
    Reference(Ref),
    File(String),
}
impl Item {
    fn name(&self) -> &str {
        match self {
            Self::Reference(r) => &r.short_name,
            Self::File(path) => path,
        }
    }
    fn label(&self) -> String {
        let kind = match self {
            Self::File(_) => "File",
            Self::Reference(r) => match r.kind {
                RefKind::Tag => "Tag",
                RefKind::RemoteBranch => "Remote",
                _ => "Branch",
            },
        };
        format!("{kind}   ·   {}", self.name())
    }
}
struct Finder {
    shell: WeakEntity<BetterGitShell>,
    session: Entity<RepoTabSession>,
    command: Entity<CommandState>,
    items: Arc<Vec<Item>>,
    visible: Vec<usize>,
    query: String,
    search: Option<gpui_kit::Task<()>>,
}
impl Finder {
    fn filter(&mut self, query: String, cx: &mut Context<Self>) {
        if query == self.query {
            return;
        }
        self.query = query.clone();
        self.visible.clear();
        cx.notify();
        let items = self.items.clone();
        self.search = Some(cx.spawn(async move |this, cx| {
            let indices = cx
                .background_spawn(async move {
                    if query.trim().is_empty() {
                        return (0..items.len().min(60)).collect();
                    }
                    fuzzy_filter_candidates(
                        &query,
                        items.iter().map(|item| (item.name(), &[] as &[&str])),
                    )
                    .into_iter()
                    .take(60)
                    .map(|m| m.index)
                    .collect()
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.visible = indices;
                cx.notify()
            });
        }));
    }
    fn choose(&self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&ix) = self.visible.get(row) else {
            return;
        };
        w.close_dialog(cx);
        let _ = self.shell.update(cx, |shell, cx| {
            if shell.active_session().as_ref() != Some(&self.session) {
                return;
            }
            match &self.items[ix] {
                Item::Reference(r) => {
                    shell.set_graph_scope(GraphScopeMode::Ref(r.full_name.clone()), w, cx)
                }
                Item::File(path) => {
                    let dir = &self.session.read(cx).handle.workdir;
                    let Ok(file) = dir.join(path).canonicalize() else {
                        return shell.show_git_error(
                            app_core::Error::Config {
                                message: "File is no longer present.".into(),
                            },
                            w,
                            cx,
                        );
                    };
                    if !file.starts_with(dir) || !file.is_file() {
                        return shell.show_git_error(
                            app_core::Error::Config {
                                message: "Select a regular file in this worktree.".into(),
                            },
                            w,
                            cx,
                        );
                    }
                    shell.launch_external(file, false, w, cx);
                }
            }
        });
    }
}
impl Render for Finder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = cx.weak_entity();
        let confirm = query.clone();
        Command::new(&self.command)
            .filterable(false)
            .bordered(false)
            .placeholder("Search branches, tags and tracked files…")
            .max_h(px(390.))
            .items(
                self.visible
                    .iter()
                    .map(|&i| CommandItem::new().label(self.items[i].label())),
            )
            .on_query(move |q, _, cx| {
                let _ = query.update(cx, |s, cx| s.filter(q.to_string(), cx));
            })
            .on_confirm(move |path, w, cx| {
                let _ = confirm.update(cx, |s, cx| s.choose(path.row, w, cx));
            })
            .on_cancel(|w, cx| w.close_dialog(cx))
    }
}
impl BetterGitShell {
    pub(super) fn quick_open(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        let service = AppState::global(cx).changes_service.clone();
        let repo = session.read(cx).handle.clone();
        cx.spawn_in(w, async move |this, cx| {
            let items = cx
                .background_spawn(async move {
                    let mut items = service
                        .refs(&repo)?
                        .into_iter()
                        .filter(|r| {
                            matches!(
                                r.kind,
                                RefKind::LocalBranch | RefKind::RemoteBranch | RefKind::Tag
                            )
                        })
                        .map(Item::Reference)
                        .collect::<Vec<_>>();
                    items.extend(service.tracked_files(&repo)?.into_iter().map(Item::File));
                    Ok::<_, app_core::Error>(items)
                })
                .await;
            let _ = this.update_in(cx, |shell, w, cx| {
                if shell.active_session().as_ref() != Some(&session) {
                    return;
                }
                let items = match items {
                    Ok(list) => list,
                    Err(e) => return shell.show_git_error(e, w, cx),
                };
                let owner = cx.weak_entity();
                let view = cx.new(|cx| Finder {
                    shell: owner,
                    session,
                    command: cx.new(|cx| CommandState::new(w, cx)),
                    visible: (0..items.len().min(60)).collect(),
                    items: Arc::new(items),
                    query: String::new(),
                    search: None,
                });
                w.open_dialog(cx, move |d, _, _| {
                    d.title("Quick Open").w(px(640.)).child(view.clone())
                });
            });
        })
        .detach();
    }
}
