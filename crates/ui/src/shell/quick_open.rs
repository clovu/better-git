//! A read-only jump list; choosing a ref never switches the worktree.
use super::*;
use crate::util::fuzzy::fuzzy_filter_candidates;
use gpui_kit::component::{
    WindowExt as _,
    command::{Command, CommandItem, CommandState},
};
use std::sync::Arc;

#[derive(Clone)]
enum Item {
    Reference(Ref),
    File(String),
    Repository(String, PathBuf),
    Commit(CommitId, String),
}
impl Item {
    fn name(&self) -> &str {
        match self {
            Self::Reference(r) => &r.short_name,
            Self::File(path) => path,
            Self::Repository(name, _) | Self::Commit(_, name) => name,
        }
    }
    fn label(&self) -> String {
        let kind = match self {
            Self::Repository(name, path) => {
                return format!("Repository   ·   {name}   ·   {}", path.display());
            }
            Self::Commit(id, title) => return format!("Commit   ·   {}   {title}", id.short_hex()),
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
    session: Option<Entity<RepoTabSession>>,
    cancel: CancellationToken,
    loading: bool,
    error: Option<String>,
    command: Entity<CommandState>,
    items: Arc<Vec<Item>>,
    commits: Arc<Vec<Item>>,
    visible: Vec<usize>,
    query: String,
    search: Option<gpui_kit::Task<()>>,
}
impl Drop for Finder {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

fn ranked(items: &[Item], query: &str) -> Vec<usize> {
    let query = query.trim();
    if query.is_empty() {
        return (0..items.len().min(60)).collect();
    }
    let mut hits = Vec::new();
    if (4..=64).contains(&query.len()) && query.bytes().all(|b| b.is_ascii_hexdigit()) {
        let prefix = query.to_ascii_lowercase();
        hits.extend(
            items
                .iter()
                .enumerate()
                .filter_map(|(ix, item)| match item {
                    Item::Commit(id, _) if id.to_hex().starts_with(&prefix) => Some(ix),
                    _ => None,
                })
                .take(60),
        );
    }
    for m in fuzzy_filter_candidates(
        query,
        items.iter().map(|item| (item.name(), &[] as &[&str])),
    ) {
        if hits.len() == 60 {
            break;
        }
        if !hits.contains(&m.index) {
            hits.push(m.index);
        }
    }
    hits
}

impl Finder {
    fn item(&self, ix: usize) -> &Item {
        self.items
            .get(ix)
            .unwrap_or_else(|| &self.commits[ix - self.items.len()])
    }

    fn filter(&mut self, query: String, cx: &mut Context<Self>) {
        self.query = query.clone();
        let items = self.items.clone();
        let commits = self.commits.clone();
        self.visible.clear();
        self.search = Some(cx.spawn(async move |this, cx| {
            // Publish repository and worktree matches before scoring history.
            let offset = items.len();
            let term = query.clone();
            let indices = cx
                .background_spawn(async move { ranked(&items, &term) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.visible = indices;
                cx.notify();
            });
            let extra = cx
                .background_spawn(async move { ranked(&commits, &query) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.visible.extend(extra.into_iter().map(|i| offset + i));
                view.search = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &self.session else { return };
        let state = AppState::global(cx);
        let changes = state.changes_service.clone();
        let history = state.history_service.clone();
        let repo = session.read(cx).handle.clone();
        let cancel = self.cancel.clone();
        self.loading = true;
        cx.spawn(async move |this, cx| {
            let handle = repo.clone();
            let files = cx
                .background_spawn(async move {
                    let mut items = changes
                        .refs(&handle)?
                        .into_iter()
                        .filter(|r| {
                            matches!(
                                r.kind,
                                RefKind::LocalBranch | RefKind::RemoteBranch | RefKind::Tag
                            )
                        })
                        .map(Item::Reference)
                        .collect::<Vec<_>>();
                    items.extend(changes.tracked_files(&handle)?.into_iter().map(Item::File));
                    Ok::<_, app_core::Error>(items)
                })
                .await;
            if this
                .update(cx, |view, cx| {
                    match files {
                        Ok(items) => Arc::make_mut(&mut view.items).extend(items),
                        Err(e) => view.error = Some(e.to_string()),
                    }
                    view.filter(view.query.clone(), cx);
                })
                .is_err()
            {
                return;
            }
            let titles = cx
                .background_spawn(async move {
                    history.commit_titles(&repo, cancel).map(|rows| {
                        rows.into_iter()
                            .map(|(id, title)| Item::Commit(id, title))
                            .collect()
                    })
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.loading = false;
                match titles {
                    Ok(commits) => view.commits = Arc::new(commits),
                    Err(e) => view.error = Some(e.to_string()),
                }
                view.filter(view.query.clone(), cx);
            });
        })
        .detach();
    }
    fn choose(&self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&ix) = self.visible.get(row) else {
            return;
        };
        w.close_dialog(cx);
        let _ = self.shell.update(cx, |shell, cx| {
            if shell.active_session() != self.session {
                return;
            }
            match self.item(ix) {
                Item::Repository(_, path) => {
                    shell.open_repository_path(path.clone(), w, cx);
                    if let Some(message) = shell.welcome_error.take() {
                        shell.show_git_error(app_core::Error::Config { message }, w, cx);
                    }
                }
                Item::Commit(id, _) => shell.reveal_commit(*id, w, cx),
                Item::Reference(r) => {
                    shell.set_graph_scope(GraphScopeMode::Ref(r.full_name.clone()), w, cx)
                }
                Item::File(path) => {
                    let Some(session) = &self.session else {
                        return;
                    };
                    let dir = &session.read(cx).handle.workdir;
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
        let empty = if self.loading {
            "Loading files and commits…"
        } else if self.search.is_some() {
            "Searching…"
        } else {
            "No results found."
        };
        let placeholder = if self.session.is_some() {
            "Search branches, tags, files, commits or repositories…"
        } else {
            "Search recent repositories…"
        };
        v_flex()
            .child(
                Command::new(&self.command)
                    .filterable(false)
                    .bordered(false)
                    .placeholder(placeholder)
                    .empty(move |_, _, _| div().p_3().child(empty))
                    .max_h(px(390.))
                    .items(
                        self.visible
                            .iter()
                            .map(|&i| CommandItem::new().label(self.item(i).label())),
                    )
                    .on_query(move |q, _, cx| {
                        let _ = query.update(cx, |s, cx| s.filter(q.to_string(), cx));
                    })
                    .on_confirm(move |path, w, cx| {
                        let _ = confirm.update(cx, |s, cx| s.choose(path.row, w, cx));
                    })
                    .on_cancel(|w, cx| w.close_dialog(cx)),
            )
            .children(self.error.clone())
    }
}
impl BetterGitShell {
    pub(super) fn quick_open(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if w.has_active_dialog(cx) {
            return;
        }
        let session = self.active_session();
        let items: Vec<_> = AppState::global(cx)
            .recent_repos
            .iter()
            .map(|r| Item::Repository(r.name.clone(), r.path.clone()))
            .collect();
        let shell = cx.weak_entity();
        let view = cx.new(|cx| {
            let mut finder = Finder {
                shell,
                session,
                command: cx.new(|cx| CommandState::new(w, cx)),
                visible: ranked(&items, ""),
                items: Arc::new(items),
                commits: Arc::default(),
                query: String::new(),
                search: None,
                cancel: CancellationToken::new(),
                loading: false,
                error: None,
            };
            finder.load(cx);
            finder
        });
        let focus = view.read(cx).command.clone();
        w.open_dialog(cx, move |d, w, _| {
            d.title("Quick Open")
                .w((w.viewport_size().width - px(48.)).min(px(680.)))
                .child(view.clone())
        });
        w.on_next_frame(move |w, cx| focus.update(cx, |state, cx| state.focus(w, cx)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_titles_and_prioritize_sha_prefixes_without_duplicate_rows() {
        let id = CommitId::from_bytes(&[0xab; 20]).unwrap();
        let other = CommitId::from_bytes(&[0xcd; 20]).unwrap();
        let items = [
            Item::Commit(other, "ABAB in the title".into()),
            Item::Commit(id, "Add second line ABAB".into()),
        ];
        assert_eq!(ranked(&items, "scln"), [1]);
        assert_eq!(ranked(&items, "ABAB"), [1, 0]);
        assert_eq!(ranked(&items, &other.to_hex()), [0]);
    }

    #[test]
    fn match_recent_repositories_and_tracked_files() {
        let items = [
            Item::Repository("demo".into(), PathBuf::from("/tmp/demo")),
            Item::File("sample.txt".into()),
        ];
        assert_eq!(ranked(&items, "dmo"), [0]);
        assert_eq!(ranked(&items, "smptxt"), [1]);
        assert!(ranked(&items, "absent").is_empty());
    }
}
