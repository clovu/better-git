//! Branch actions are bound to the tab and ref shown when the dialog opens.
use gpui_kit::Focusable;
mod execution;

use super::{AppState, BetterGitShell, RepoTabSession};
use crate::widgets::button;
use app_core::model::{Ref, RefKind};
use app_core::op::{BranchAction, BranchRequest};
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    WindowExt as _, h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, WeakEntity,
    Window, div, px,
};

pub(super) fn trigger(
    source: &Ref,
    shell: WeakEntity<BetterGitShell>,
    label: &str,
) -> impl IntoElement {
    let source = source.clone();
    div()
        .id(SharedString::from(format!(
            "branch-actions-{}",
            source.full_name
        )))
        .test_support()
        .role(gpui_kit::Role::Button)
        .aria_label(format!("{label}: {}", source.short_name))
        .flex_shrink_0()
        .px(px(4.))
        .cursor_pointer()
        .child("⋯")
        .on_click(move |_, w, cx| {
            cx.stop_propagation();
            let _ = shell.update(cx, |shell, cx| {
                shell.open_branch_actions(source.clone(), w, cx)
            });
        })
}

#[derive(Clone)]
struct Actions {
    shell: WeakEntity<BetterGitShell>,
    session: Entity<RepoTabSession>,
    source: Ref,
    name: Entity<InputState>,
}

impl Actions {
    fn submit(&self, action: BranchAction, window: &mut Window, cx: &mut App) {
        let _ = self.shell.update(cx, |shell, cx| {
            if shell.active_session().as_ref() != Some(&self.session)
                || self.session.read(cx).changes.writing
            {
                return;
            }
            window.close_dialog(cx);
            shell.run_branch(
                self.session.clone(),
                BranchRequest {
                    source: self.source.clone(),
                    action,
                },
                window,
                cx,
            );
        });
    }

    fn action(&self, id: &'static str, label: String, action: BranchAction) -> impl IntoElement {
        let actions = self.clone();
        button(id)
            .label(label)
            .on_click(move |_, w, cx| actions.submit(action.clone(), w, cx))
    }

    fn named(
        &self,
        id: &'static str,
        label: &str,
        action: fn(String) -> BranchAction,
    ) -> impl IntoElement {
        let actions = self.clone();
        button(id)
            .label(label.to_owned())
            .on_click(move |_, w, cx| {
                let name = actions.name.read(cx).value().trim().to_string();
                if name.is_empty() {
                    actions.name.read(cx).focus_handle(cx).focus(w, cx);
                    return;
                }
                actions.submit(action(name), w, cx);
            })
    }

    fn rename_remote(&self, w: &mut Window, cx: &mut App) {
        let Some((remote, branch)) = self.source.short_name.split_once('/') else {
            return;
        };
        let new = self.name.read(cx).value().trim().to_owned();
        if new.is_empty() || new == branch {
            self.name.read(cx).focus_handle(cx).focus(w, cx);
            return;
        }
        let _ = self.shell.update(cx, |shell, cx| {
            if shell.active_session().as_ref() != Some(&self.session) {
                return;
            }
            let tip = self.source.target.short_hex();
            let review = format!(
                "Rename {remote}/{branch} at {tip} to {remote}/{new}? Local upstream settings will not change."
            );
            let request = app_core::op::sync::Sync::Rename {
                remote: remote.into(),
                branch: branch.into(),
                new,
                expected: self.source.target,
            };
            w.close_dialog(cx);
            shell.run_sync(self.session.clone(), request, Some(review), w, cx);
        });
    }

    fn content(&self, current: Option<&Ref>, cx: &App) -> impl IntoElement {
        let i18n = &AppState::global(cx).i18n;
        let mut panel = v_flex().gap(px(12.)).child(Input::new(&self.name));
        if self.source.kind == RefKind::LocalBranch {
            panel = panel.child(
                h_flex()
                    .gap(px(8.))
                    .child(self.named(
                        "branch-create",
                        i18n.t("branch.create"),
                        BranchAction::Create,
                    ))
                    .child(self.named(
                        "branch-rename",
                        i18n.t("branch.rename"),
                        BranchAction::Rename,
                    )),
            );
            if !self.source.is_head {
                panel = panel.child(
                    h_flex()
                        .gap(px(8.))
                        .child(self.action(
                            "branch-switch",
                            i18n.t("branch.switch").into(),
                            BranchAction::Switch,
                        ))
                        .child(self.action(
                            "branch-delete",
                            i18n.t("branch.delete").into(),
                            BranchAction::Delete,
                        )),
                );
            }
        } else {
            let actions = self.clone();
            panel = panel.child(
                h_flex()
                    .gap(px(8.))
                    .child(self.named("branch-track", i18n.t("branch.track"), BranchAction::Track))
                    .child(
                        button("rename-remote")
                            .label("Rename remote branch…")
                            .on_click(move |_, w, cx| actions.rename_remote(w, cx)),
                    ),
            );
            if let Some(local) = current {
                panel = panel.child(self.action(
                    "branch-upstream",
                    format!("{} {}", i18n.t("branch.upstream"), local.short_name),
                    BranchAction::SetUpstream(Box::new(local.clone())),
                ));
            }
        }
        if !self.source.is_head
            && let Some(current) = current
        {
            use app_core::op::integration::{Integration, Strategy};
            let actions = self.clone();
            panel = panel.child(
                button("branch-compare")
                    .label(format!("Compare with {}…", current.short_name))
                    .on_click(move |_, w, cx| {
                        let _ = actions.shell.update(cx, |shell, cx| {
                            if shell.active_session().as_ref() == Some(&actions.session) {
                                w.close_dialog(cx);
                                shell.review_revisions(Some(actions.source.clone()), w, cx);
                            }
                        });
                    }),
            );
            let mut buttons = h_flex().gap(px(6.));
            for (id, label, strategy) in [
                ("merge-ff", "FF only", Strategy::FastForward),
                ("merge-commit", "Merge…", Strategy::MergeCommit),
                ("merge-squash", "Squash…", Strategy::Squash),
                ("branch-rebase", "Rebase…", Strategy::Rebase),
            ] {
                let actions = self.clone();
                let current = current.clone();
                buttons = buttons.child(button(id).label(label).on_click(move |_, w, cx| {
                    let _ = actions.shell.update(cx, |shell, cx| {
                        if shell.active_session().as_ref() != Some(&actions.session) {
                            return;
                        }
                        w.close_dialog(cx);
                        shell.integrate(
                            Integration::Start {
                                current: Box::new(current.clone()),
                                incoming: Box::new(actions.source.clone()),
                                strategy,
                            },
                            w,
                            cx,
                        );
                    });
                }));
            }
            panel = panel
                .child(format!("Current branch · {}", current.short_name))
                .child(buttons);
        }
        if !self.source.is_head {
            panel = panel.child(i18n.t("branch.keep").to_owned());
        }
        panel
    }
}

impl BetterGitShell {
    fn open_branch_actions(&mut self, source: Ref, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        let s = session.read(cx);
        if s.changes.writing || !s.refs.contains(&source) {
            return;
        }
        let current = s
            .refs
            .iter()
            .find(|r| r.kind == RefKind::LocalBranch && r.is_head)
            .cloned();
        let placeholder = AppState::global(cx).i18n.t("branch.name").to_owned();
        let name = cx.new(|cx| {
            let mut field = InputState::new(window, cx).placeholder(placeholder);
            if source.kind == RefKind::RemoteBranch
                && let Some((_, suggestion)) = source.short_name.split_once('/')
            {
                field.set_value(suggestion.to_owned(), window, cx);
            }
            field
        });
        let actions = Actions {
            shell: cx.weak_entity(),
            session,
            source,
            name: name.clone(),
        };
        window.open_dialog(cx, move |d, _, cx| {
            d.w(px(450.))
                .title(format!(
                    "{} · {}",
                    actions.source.short_name,
                    actions.source.target.short_hex()
                ))
                .child(actions.content(current.as_ref(), cx))
        });
        name.read(cx).focus_handle(cx).focus(window, cx);
    }
}
