//! Commit & Push and the toolbar both use the same fresh, reviewable snapshot.
use super::*;
use grove_core::model::PullStrategy;

#[derive(Clone)]
struct Form {
    shell: WeakEntity<GroveShell>,
    session: Entity<RepoTabSession>,
    refs: Rc<Vec<Ref>>,
    remote: Entity<InputState>,
    local: Entity<InputState>,
    branch: Entity<InputState>,
    url: Entity<InputState>,
}
#[derive(Clone, Copy)]
enum Action {
    Fetch(bool, bool),
    Pull(PullStrategy),
    Push(bool, bool),
    Tags,
    Delete,
    Add,
    SetUrl,
    Remove,
}
impl Form {
    fn request(&self, action: Action, cx: &App) -> Result<(Sync, Option<String>), &'static str> {
        let read = |f: &Entity<InputState>| f.read(cx).value().trim().to_owned();
        let remote = read(&self.remote);
        let branch = read(&self.branch);
        let dest = format!("{remote}/{branch}");
        let expected = || {
            self.refs
                .iter()
                .find(|r| r.kind == RefKind::RemoteBranch && r.short_name == dest)
                .map(|r| r.target)
                .ok_or("Fetch and review the remote branch first.")
        };
        Ok(match action {
            Action::Fetch(all, prune) => (
                Sync::Fetch {
                    remote: (!all).then_some(remote),
                    prune,
                },
                None,
            ),
            Action::Pull(strategy) => {
                let current = self
                    .refs
                    .iter()
                    .find(|r| r.kind == RefKind::LocalBranch && r.is_head)
                    .ok_or("Check out a local branch before pulling.")?
                    .clone();
                let title = format!("Pull {dest} into {} · {strategy:?}?", current.short_name);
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
            Action::Push(force, track) => {
                let name = read(&self.local);
                let local = self
                    .refs
                    .iter()
                    .find(|r| r.kind == RefKind::LocalBranch && r.short_name == name)
                    .ok_or("Enter an existing local branch.")?
                    .clone();
                let lease = force.then(expected).transpose()?;
                let verb = lease
                    .map(|id| format!("Replace {} with", id.short_hex()))
                    .unwrap_or_else(|| "Push".into());
                let title = format!("{verb} {name} ({}) → {dest}?", local.target.short_hex());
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
                let expected = expected()?;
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
            Action::Add => (Sync::Add(remote, read(&self.url)), None),
            Action::SetUrl => {
                let title = format!("Change the URL for {remote}?");
                (Sync::SetUrl(remote, read(&self.url)), Some(title))
            }
            Action::Remove => {
                let title = format!("Remove {remote} and its tracking refs?");
                (Sync::Remove(remote), Some(title))
            }
        })
    }
    fn action(&self, id: &'static str, label: &'static str, action: Action) -> impl IntoElement {
        let form = self.clone();
        button(id).label(label).on_click(move |_, w, cx| {
            let _ = form.shell.update(cx, |shell, cx| {
                if shell.active_session().as_ref() != Some(&form.session) {
                    return;
                }
                match form.request(action, cx) {
                    Ok((request, review)) => {
                        w.close_dialog(cx);
                        shell.run_sync(form.session.clone(), request, review, w, cx);
                    }
                    Err(msg) => shell.show_git_error(
                        grove_core::Error::Config {
                            message: msg.into(),
                        },
                        w,
                        cx,
                    ),
                }
            });
        })
    }
    fn render(&self, prefs: &grove_core::model::GitPreferences) -> impl IntoElement {
        use Action::*;
        let row = || h_flex().gap(px(8.));
        let prune = prefs.prune_on_fetch;
        let mut pull = row().child("Pull into HEAD");
        let mut strategies = [
            ("pull-merge", "Merge…", PullStrategy::Merge),
            ("pull-rebase", "Rebase…", PullStrategy::Rebase),
            ("pull-ff", "FF only…", PullStrategy::FfOnly),
        ];
        strategies.sort_by_key(|(_, _, strategy)| *strategy != prefs.default_pull);
        for (id, label, strategy) in strategies {
            pull = pull.child(self.action(id, label, Pull(strategy)));
        }
        v_flex()
            .gap(px(10.))
            .child("Remote")
            .child(Input::new(&self.remote))
            .child(
                row()
                    .child(self.action(
                        "fetch",
                        if prune { "Fetch + prune" } else { "Fetch" },
                        Fetch(false, prune),
                    ))
                    .child(self.action(
                        "fetch-alt",
                        if prune { "Fetch" } else { "Fetch + prune" },
                        Fetch(false, !prune),
                    ))
                    .child(self.action("fetch-all", "Fetch all", Fetch(true, false)))
                    .child(self.action("fetch-prune-all", "Fetch all + prune", Fetch(true, true))),
            )
            .child("Local branch (push source)  →  Remote branch (push or pull)")
            .child(
                row()
                    .child(div().flex_1().child(Input::new(&self.local)))
                    .child(div().flex_1().child(Input::new(&self.branch))),
            )
            .child(pull)
            .child(
                row()
                    .child(self.action("push", "Push…", Push(false, false)))
                    .child(self.action("publish", "Push & track…", Push(false, true)))
                    .child(self.action("push-tags", "Push tags…", Tags)),
            )
            .child(
                row()
                    .child(self.action("lease", "Force with lease…", Push(true, false)))
                    .child(self.action("delete-remote-branch", "Delete remote branch…", Delete)),
            )
            .child("Manage remote · use the name above")
            .child(Input::new(&self.url))
            .child(
                row()
                    .child(self.action("remote-add", "Add", Add))
                    .child(self.action("remote-url", "Change URL…", SetUrl))
                    .child(self.action("remote-remove", "Remove…", Remove)),
            )
    }
}
impl GroveShell {
    pub(in crate::shell) fn open_sync(&mut self, w: &mut Window, cx: &mut Context<Self>) {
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
                {
                    return;
                }
                let (remotes, refs) = match snapshot {
                    Ok(x) => x,
                    Err(e) => return shell.show_git_error(e, w, cx),
                };
                let current = refs
                    .iter()
                    .find(|r| r.is_head && r.kind == RefKind::LocalBranch);
                let name = current.map_or("", |r| r.short_name.as_str());
                let (remote, branch) = current
                    .and_then(|r| r.upstream.as_deref())
                    .and_then(|u| u.split_once('/'))
                    .unwrap_or_else(|| {
                        (
                            remotes
                                .iter()
                                .find(|n| *n == "origin")
                                .or(remotes.first())
                                .map_or("origin", String::as_str),
                            name,
                        )
                    });
                let form = Form {
                    shell: cx.weak_entity(),
                    session,
                    remote: field(remote, "Remote name", w, cx),
                    local: field(name, "Local branch", w, cx),
                    branch: field(branch, "Remote branch", w, cx),
                    url: field("", "SSH / HTTPS URL or local path", w, cx),
                    refs: Rc::new(refs),
                };
                let title = format!(
                    "Sync · {}",
                    if remotes.is_empty() {
                        "Add a remote".into()
                    } else {
                        remotes.join(", ")
                    }
                );
                w.open_dialog(cx, move |d, _, cx| {
                    d.title(title.clone())
                        .w(px(525.))
                        .child(form.render(&AppState::global(cx).prefs.git))
                });
            });
        })
        .detach();
    }
}
