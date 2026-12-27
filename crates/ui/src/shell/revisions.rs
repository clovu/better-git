//! Commit selection, immutable comparison previews and reviewed history actions.
use super::*;
use app_core::op::{
    history::{Comparison, ResetMode, RevisionAction as Action, RevisionRequest},
    integration::Integration,
};
use gpui_kit::component::{
    WindowExt as _,
    input::{InputState, Textarea, TextareaState},
};

pub(super) fn confirm(r: &RevisionRequest) -> (String, String, &'static str) {
    let (verb, impact) = match &r.action {
        Action::Pick => (
            "Cherry-pick",
            "Apply selected commits in the order below.".into(),
        ),
        Action::Revert => (
            "Revert",
            "Create inverse commits in the order below.".into(),
        ),
        Action::Detach => (
            "Detach HEAD",
            "New commits will not belong to a branch. Create a branch instead to keep your work."
                .into(),
        ),
        Action::Branch(name) => ("Create and switch", format!("New branch: {name}")),
        Action::RecoverBranch(name) => (
            "Create branch",
            format!(
                "Create {name} at the recorded commit. Keep the current checkout and all local changes."
            ),
        ),
        Action::Restore(impact) => (
            "Restore branch",
            format!(
                "Commits removed: {} · Commits restored: {} · Changed paths: {}\nUpdates the index and working files with reset --keep. Requires a clean worktree.",
                impact.removed, impact.added, impact.files
            ),
        ),
        Action::Reset(mode) => ("Reset", format!("{} · {}", mode.flag(), mode.impact())),
    };
    let ids = r
        .ids
        .iter()
        .map(CommitId::short_hex)
        .collect::<Vec<_>>()
        .join(" → ");
    (
        format!(
            "{verb} · {}",
            r.branch
                .as_deref()
                .map(|name| name.strip_prefix("refs/heads/").unwrap_or(name))
                .unwrap_or("Detached HEAD")
        ),
        format!(
            "{impact}\nCurrent HEAD: {}\nTarget: {ids}",
            r.head.short_hex()
        ),
        verb,
    )
}

fn report(comparison: Comparison) -> String {
    let mut lines = Vec::new();
    for (label, rows) in [
        ("Ahead · only on HEAD", comparison.ahead),
        ("Behind · only on target", comparison.behind),
        ("Changed paths · HEAD → target", comparison.files),
    ] {
        lines.push(format!("{label} ({})", rows.len()));
        lines.extend(rows);
        lines.push(String::new());
    }
    lines.join("\n")
}

#[derive(Clone)]
struct Review {
    shell: WeakEntity<BetterGitShell>,
    session: Entity<RepoTabSession>,
    head: CommitId,
    branch: Option<String>,
    ids: Vec<CommitId>,
}
impl Review {
    fn submit(&self, action: Action, w: &mut Window, cx: &mut App) {
        let _ = self.shell.update(cx, |shell, cx| {
            if shell.active_session().as_ref() != Some(&self.session)
                || self.session.read(cx).changes.writing
            {
                return;
            }
            let mut ids = self.ids.clone();
            if action == Action::Pick {
                ids.reverse();
            }
            w.close_dialog(cx);
            shell.integrate(
                Integration::Revisions(RevisionRequest {
                    head: self.head,
                    branch: self.branch.clone(),
                    ids,
                    action,
                }),
                w,
                cx,
            );
        });
    }
    fn action(&self, id: &'static str, label: &'static str, action: Action) -> Button {
        let review = self.clone();
        button(id)
            .label(label)
            .on_click(move |_, w, cx| review.submit(action.clone(), w, cx))
    }
    fn create_branch(&self, name: Entity<InputState>) -> Button {
        let review = self.clone();
        button("branch-at")
            .label("Create and switch…")
            .on_click(move |_, w, cx| {
                let value = name.read(cx).value().trim().to_owned();
                if value.is_empty() {
                    name.read(cx).focus_handle(cx).focus(w, cx);
                } else {
                    review.submit(Action::Branch(value), w, cx);
                }
            })
    }

    fn controls(&self, name: Entity<InputState>) -> Div {
        let mut panel = v_flex().gap(px(10.)).child(
            h_flex()
                .gap(px(8.))
                .child(self.action("pick", "Cherry-pick…", Action::Pick))
                .child(self.action("revert", "Revert…", Action::Revert)),
        );
        if let &[right, left] = self.ids.as_slice() {
            let session = self.session.clone();
            return panel.child(button("compare-pair").label("Compare commits…").on_click(
                move |_, w, cx| {
                    w.close_dialog(cx);
                    comparison::open(session.clone(), left, right, w, cx);
                },
            ));
        }
        if self.ids.len() != 1 {
            return panel;
        }
        panel = panel.child(
            h_flex()
                .gap(px(8.))
                .child(self.action("detach", "Detach HEAD…", Action::Detach))
                .child(div().flex_1().child(Input::new(&name)))
                .child(self.create_branch(name)),
        );
        let mut reset = h_flex().gap(px(8.)).child("Reset to target");
        for (id, label, mode) in [
            ("reset-soft", "Soft", ResetMode::Soft),
            ("reset-mixed", "Mixed", ResetMode::Mixed),
            ("reset-keep", "Keep", ResetMode::Keep),
            ("reset-hard", "Hard", ResetMode::Hard),
        ] {
            reset = reset.child(
                self.action(id, label, Action::Reset(mode))
                    .tooltip(mode.impact()),
            );
        }
        panel.child(reset)
    }
}
impl BetterGitShell {
    /// Branch from the actual detached tip, never the selected graph row.
    pub(super) fn keep_detached_head(&self, tip: CommitId, w: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        if session.read(cx).detached_tip() != Some(tip) {
            return;
        }
        let review = Review {
            shell: cx.weak_entity(),
            session,
            head: tip,
            branch: None,
            ids: vec![tip],
        };
        let i = AppState::global(cx).i18n.clone();
        let name = cx.new(|cx| InputState::new(w, cx).placeholder(i.t("branch.name").to_owned()));
        let input = name.clone();
        w.open_dialog(cx, move |d, _, _| {
            d.title(format!("Detached HEAD · {}", tip.short_hex()))
                .w(px(440.))
                .child(
                    v_flex()
                        .gap(px(10.))
                        .child(i.t("branch.detached_hint").to_owned())
                        .child(Input::new(&input).accessibility_id("keep-head-name"))
                        .child(review.create_branch(input.clone())),
                )
        });
        name.read(cx).focus_handle(cx).focus(w, cx);
    }

    pub(super) fn mark_commit(
        &mut self,
        ix: usize,
        extend: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        let changed = session.update(cx, |s, _| {
            if !extend {
                return !std::mem::take(&mut s.marked_commits).is_empty();
            }
            let Some(id) = s.entries.get(ix).map(|e| e.commit.id) else {
                return false;
            };
            if s.marked_commits.is_empty()
                && let Some(selected) = s.selected_commit_id
            {
                s.marked_commits.insert(selected);
            }
            if !s.marked_commits.insert(id) {
                s.marked_commits.remove(&id);
            }
            true
        });
        if !extend {
            self.select_commit_index(ix, false, w, cx);
        }
        if changed {
            self.panels[1].update(cx, |_, cx| cx.notify());
        }
    }
    pub(super) fn review_revisions(
        &mut self,
        compare: Option<Ref>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        let s = session.read(cx);
        let Some(head) = s.head_oid else { return };
        let ids = if let Some(r) = &compare {
            vec![r.target]
        } else if s.marked_commits.is_empty() {
            s.selected_commit_id.into_iter().collect()
        } else {
            s.entries
                .iter()
                .map(|e| e.commit.id)
                .filter(|id| s.marked_commits.contains(id))
                .collect()
        };
        if ids.is_empty() {
            return;
        }
        let target = ids[0];
        let single = ids.len() == 1;
        let title = match &compare {
            Some(r) => format!("Compare · {} → {}", s.current_branch_label(), r.short_name),
            None if single => format!(
                "Commit actions · {} → {}",
                head.short_hex(),
                target.short_hex()
            ),
            None => format!("{} commits · graph order", ids.len()),
        };
        let repo = s.handle.clone();
        let service = AppState::global(cx).history_service.clone();
        let review = Review {
            shell: cx.weak_entity(),
            session: session.clone(),
            head,
            branch: s
                .refs
                .iter()
                .find(|r| r.is_head && r.kind == RefKind::LocalBranch)
                .map(|r| r.full_name.clone()),
            ids,
        };
        let selected = review
            .ids
            .iter()
            .map(CommitId::short_hex)
            .collect::<Vec<_>>()
            .join("\n");
        cx.spawn_in(w, async move |this, cx| {
            let preview = if single {
                cx.background_spawn(async move { service.compare(&repo, head, target).map(report) })
                    .await
            } else {
                Ok(selected)
            };
            let _ = this.update_in(cx, |shell, w, cx| {
                if shell.active_session().as_ref() != Some(&session) {
                    return;
                }
                let preview = match preview {
                    Ok(text) => text,
                    Err(e) => return shell.show_git_error(e, w, cx),
                };
                let text = cx.new(|cx| {
                    let mut field = TextareaState::new(w, cx);
                    field.set_value(preview, w, cx);
                    field
                });
                let name = cx.new(|cx| InputState::new(w, cx).placeholder("New branch name"));
                w.open_dialog(cx, move |d, _, _| {
                    d.title(title.clone())
                        .w(px(630.))
                        .child(Textarea::new(&text).readonly(true).h(px(235.)))
                        .children(compare.is_none().then(|| review.controls(name.clone())))
                });
            });
        })
        .detach();
    }
}
