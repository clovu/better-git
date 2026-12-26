//! Keep one review snapshot per dialog. Neither editing a destination nor the
//! pre-push fetch can silently advance a force/delete lease.
mod view;
use super::*;
use app_core::model::PullStrategy;
use gpui_kit::component::{
    IndexPath,
    input::InputEvent,
    select::{SearchableVec, SelectEvent, SelectState},
};

#[derive(Clone, Copy)]
pub(in crate::shell) enum Entry {
    Toolbar,
    CommitAndPush,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Fetch,
    Pull,
    Push,
    Remotes,
    AddRemote,
}

#[derive(Clone, Copy)]
enum Action {
    Fetch,
    Pull,
    Push,
    Force,
    Tags,
    Delete,
    Add,
    SetUrl,
    Remove,
}

type Picker = SelectState<SearchableVec<String>>;

struct Form {
    shell: WeakEntity<BetterGitShell>,
    session: Entity<RepoTabSession>,
    refs: Vec<Ref>,
    page: Page,
    remote: Entity<Picker>,
    local: Entity<Picker>,
    pull_from: Entity<InputState>,
    push_to: Entity<InputState>,
    new_name: Entity<InputState>,
    new_url: Entity<InputState>,
    replacement_url: Entity<InputState>,
    all: bool,
    prune: bool,
    strategy: PullStrategy,
    track: bool,
    error: Option<&'static str>,
}

fn picker(items: Vec<String>, selected: &str, w: &mut Window, cx: &mut App) -> Entity<Picker> {
    let index = items
        .iter()
        .position(|s| s == selected)
        .map(|ix| IndexPath::default().row(ix));
    let searchable = items.len() > 7;
    cx.new(|cx| SelectState::new(SearchableVec::new(items), index, w, cx).searchable(searchable))
}

fn head(refs: &[Ref]) -> Option<&Ref> {
    refs.iter()
        .find(|r| r.is_head && r.kind == RefKind::LocalBranch)
}

fn destination<'a>(local: &'a Ref, remote: &str) -> &'a str {
    local
        .upstream
        .as_deref()
        .and_then(|u| u.strip_prefix(remote)?.strip_prefix('/'))
        .unwrap_or(&local.short_name)
}

impl Form {
    fn reset_push_target(&self, w: &mut Window, cx: &mut Context<Self>) {
        let target = self
            .local_ref(cx)
            .zip(self.remote.read(cx).selected_value())
            .map_or("", |(local, remote)| destination(local, remote))
            .to_owned();
        self.push_to.update(cx, |f, cx| f.set_value(target, w, cx));
    }

    fn bind(&self, w: &mut Window, cx: &mut Context<Self>) {
        // Pull always updates HEAD. Push may publish an entirely different local
        // branch. Neither destination nor a replacement URL belongs to another remote.
        cx.subscribe_in(&self.remote, w, |form, _, _: &SelectEvent<_>, w, cx| {
            let branch = head(&form.refs)
                .zip(form.remote.read(cx).selected_value())
                .map_or("", |(current, remote)| destination(current, remote))
                .to_owned();
            form.pull_from
                .update(cx, |f, cx| f.set_value(branch, w, cx));
            form.reset_push_target(w, cx);
            form.replacement_url
                .update(cx, |f, cx| f.set_value("", w, cx));
            form.track = false;
            form.error = None;
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&self.local, w, |form, _, _: &SelectEvent<_>, w, cx| {
            form.reset_push_target(w, cx);
            form.track = false;
            form.error = None;
            cx.notify();
        })
        .detach();
        for field in [
            &self.pull_from,
            &self.push_to,
            &self.new_name,
            &self.new_url,
            &self.replacement_url,
        ] {
            cx.subscribe(field, |form, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    form.error = None;
                    cx.notify();
                }
            })
            .detach();
        }
    }

    fn local_ref(&self, cx: &App) -> Option<&Ref> {
        let name = self.local.read(cx).selected_value()?;
        self.refs
            .iter()
            .find(|r| r.kind == RefKind::LocalBranch && &r.short_name == name)
    }

    // Use exactly the tracking ref shown in the Push preview for the lease.
    fn tracking_tip(&self, dest: &str) -> Option<CommitId> {
        self.refs
            .iter()
            .find(|r| r.kind == RefKind::RemoteBranch && r.short_name == dest)
            .map(|r| r.target)
    }

    fn request(&self, action: Action, cx: &App) -> Result<(Sync, Option<String>), &'static str> {
        let read = |f: &Entity<InputState>| f.read(cx).value().trim().to_owned();
        let remote = match action {
            Action::Add => read(&self.new_name),
            _ => self
                .remote
                .read(cx)
                .selected_value()
                .cloned()
                .ok_or("sync.need_remote")?,
        };
        let target = |input| {
            let branch = read(input);
            if branch.is_empty() {
                return Err("sync.need_branch");
            }
            let dest = format!("{remote}/{branch}");
            Ok((branch, dest))
        };
        Ok(match action {
            Action::Fetch => (
                Sync::Fetch {
                    remote: (!self.all).then_some(remote),
                    prune: self.prune,
                },
                None,
            ),
            Action::Pull => {
                let (branch, dest) = target(&self.pull_from)?;
                let current = head(&self.refs).ok_or("sync.need_head")?.clone();
                let strategy = self.strategy;
                let method = AppState::global(cx).i18n.t(strategy_label(strategy));
                let title = format!("Pull {dest} into {} · {method}?", current.short_name);
                (
                    Sync::Pull {
                        remote,
                        branch,
                        current,
                        strategy,
                    },
                    Some(title),
                )
            }
            Action::Push | Action::Force => {
                let (branch, dest) = target(&self.push_to)?;
                let local = self.local_ref(cx).ok_or("sync.need_local")?.clone();
                let name = &local.short_name;
                let lease = if matches!(action, Action::Force) {
                    Some(self.tracking_tip(&dest).ok_or("sync.need_tip")?)
                } else {
                    None
                };
                let verb = lease
                    .map(|id| format!("Replace {} with", id.short_hex()))
                    .unwrap_or_else(|| "Push".into());
                let track = self.track;
                let suffix = if track { " and set upstream" } else { "" };
                let title = format!(
                    "{verb} {name} ({}) → {dest}{suffix}?",
                    local.target.short_hex()
                );
                (
                    Sync::Push {
                        remote,
                        branch,
                        local,
                        lease,
                        track,
                    },
                    Some(title),
                )
            }
            Action::Tags => {
                let title = format!("Push all local tags to {remote}?");
                (Sync::Tags(remote), Some(title))
            }
            Action::Delete => {
                let (branch, dest) = target(&self.push_to)?;
                let expected = self.tracking_tip(&dest).ok_or("sync.need_tip")?;
                (
                    Sync::Delete {
                        remote,
                        branch,
                        expected,
                    },
                    Some(format!(
                        "Delete remote branch {dest} at {}?",
                        expected.short_hex()
                    )),
                )
            }
            Action::SetUrl => {
                let url = read(&self.replacement_url);
                if url.is_empty() {
                    return Err("sync.need_url");
                }
                let title = format!("Change the URL for {remote}?");
                (Sync::SetUrl(remote, url), Some(title))
            }
            Action::Remove => {
                let title = format!("Remove {remote} and its tracking refs?");
                (Sync::Remove(remote), Some(title))
            }
            Action::Add => {
                let url = read(&self.new_url);
                if remote.is_empty() || url.is_empty() {
                    return Err("sync.need_address");
                }
                (Sync::Add(remote, url), None)
            }
        })
    }

    fn submit(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let (request, review) = match self.request(action, cx) {
            Ok(request) => request,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        let _ = self.shell.update(cx, |shell, cx| {
            if shell.active_session().as_ref() != Some(&self.session)
                || self.session.read(cx).changes.writing
            {
                return;
            }
            w.close_dialog(cx);
            shell.run_sync(self.session.clone(), request, review, w, cx);
        });
    }
}

fn strategy_label(strategy: PullStrategy) -> &'static str {
    match strategy {
        PullStrategy::Merge => "sync.merge",
        PullStrategy::Rebase => "sync.rebase",
        PullStrategy::FfOnly => "sync.ff_only",
    }
}

impl BetterGitShell {
    pub(in crate::shell) fn open_sync(
        &mut self,
        entry: Entry,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        if session.read(cx).changes.writing {
            return;
        }
        let service = AppState::global(cx).changes_service.clone();
        let handle = session.read(cx).handle.clone();
        cx.spawn_in(w, async move |this, cx| {
            let snapshot = cx
                .background_spawn(async move {
                    service
                        .remotes(&handle)
                        .and_then(|r| Ok((r, service.refs(&handle)?)))
                })
                .await;
            let _ = this.update_in(cx, |shell, w, cx| {
                if shell.active_session().as_ref() != Some(&session)
                    || session.read(cx).changes.writing
                    || w.has_active_dialog(cx)
                {
                    return;
                }
                let (remotes, refs) = match snapshot {
                    Ok(x) => x,
                    Err(e) => return shell.show_git_error(e, w, cx),
                };
                let current = head(&refs);
                let upstream = current.and_then(|r| r.upstream.as_deref());
                let remote = remotes
                    .iter()
                    .filter(|n| {
                        upstream.is_some_and(|u| {
                            u.strip_prefix(n.as_str())
                                .is_some_and(|b| b.starts_with('/'))
                        })
                    })
                    .max_by_key(|n| n.len())
                    .or_else(|| remotes.iter().find(|n| *n == "origin"))
                    .or(remotes.first())
                    .cloned()
                    .unwrap_or_default();
                let branch = current.map_or("", |r| destination(r, &remote));
                let page = if remotes.is_empty() {
                    Page::AddRemote
                } else {
                    match entry {
                        Entry::Toolbar => Page::Fetch,
                        Entry::CommitAndPush => Page::Push,
                    }
                };
                let locals = refs
                    .iter()
                    .filter(|r| r.kind == RefKind::LocalBranch)
                    .map(|r| r.short_name.clone())
                    .collect();
                let local = picker(locals, current.map_or("", |r| &r.short_name), w, cx);
                let pull_from = field(branch, "Remote branch", w, cx);
                let push_to = field(branch, "Remote branch", w, cx);
                let remote = picker(remotes, &remote, w, cx);
                let new_name = field(
                    if page == Page::AddRemote {
                        "origin"
                    } else {
                        ""
                    },
                    "Remote name",
                    w,
                    cx,
                );
                let new_url = field("", "SSH / HTTPS URL or local path", w, cx);
                let replacement_url = field("", "SSH / HTTPS URL or local path", w, cx);
                let prefs = &AppState::global(cx).prefs.git;
                let (prune, strategy) = (prefs.prune_on_fetch, prefs.default_pull);
                let title = session.read(cx).record.name.clone();
                let shell = cx.weak_entity();
                let form = cx.new(|cx| {
                    let form = Form {
                        shell,
                        session,
                        refs,
                        page,
                        remote,
                        local,
                        pull_from,
                        push_to,
                        new_name,
                        new_url,
                        replacement_url,
                        all: false,
                        prune,
                        strategy,
                        track: false,
                        error: None,
                    };
                    form.bind(w, cx);
                    form
                });
                w.open_dialog(cx, move |d, _, cx| {
                    let app = AppState::global(cx);
                    d.centered()
                        .w(px(516.))
                        .p(px(20.))
                        .title(
                            h_flex()
                                .gap(px(10.))
                                .pr(px(30.))
                                .child(app.i18n.t("sync.title").to_owned())
                                .child(metadata(&app.active_theme).truncate().child(title.clone())),
                        )
                        .child(form.clone())
                });
            });
        })
        .detach();
    }
}
