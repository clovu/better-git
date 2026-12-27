//! Browse by reflog, but restore by immutable OID. Bind a review to the tab,
//! current branch and HEAD seen when the center was opened.
use super::*;
use app_core::op::{
    history::{RevisionAction, RevisionRequest},
    integration::Integration,
    recovery::{RecoveryImpact, ReflogEntry},
};
use gpui_kit::component::{Disableable as _, WindowExt as _, input::InputState, tooltip::Tooltip};

struct Recovery {
    shell: WeakEntity<BetterGitShell>,
    session: Entity<RepoTabSession>,
    head: Option<CommitId>,
    branch: Option<String>,
    refs: Vec<String>,
    active: usize,
    entries: Vec<ReflogEntry>,
    selected: usize,
    impact: Option<RecoveryImpact>,
    note: String,
    name: Entity<InputState>,
    task: Option<gpui_kit::Task<()>>,
}

impl Recovery {
    fn load(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.active = ix;
        self.entries.clear();
        self.impact = None;
        self.note = "Reading reflog…".into();
        let name = self.refs[ix].clone();
        let history = AppState::global(cx).history_service.clone();
        let repo = self.session.read(cx).handle.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { history.reflog(&repo, &name) })
                .await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(rows) if rows.is_empty() => {
                        view.note = "No reflog entries for this reference.".into()
                    }
                    Ok(rows) => {
                        view.entries = rows;
                        view.preview(0, cx);
                    }
                    Err(e) => view.note = e.to_string(),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn preview(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.selected = ix;
        self.impact = None;
        self.task = None;
        cx.notify();
        let row = &self.entries[ix];
        let Some(head) = self.head else {
            self.note = "No current commit to compare.".into();
            return;
        };
        if row.summary.is_none() {
            self.note = "This commit is no longer available locally.".into();
            return;
        }
        let id = row.id;
        self.note = "Comparing with HEAD…".into();
        let history = AppState::global(cx).history_service.clone();
        let repo = self.session.read(cx).handle.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { history.recovery_impact(&repo, head, id) })
                .await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(impact) => {
                        view.note = if head == id {
                            "Already at this commit.".into()
                        } else {
                            format!(
                                "Only on HEAD: {}   ·   Only on target: {}   ·   Changed paths: {}",
                                impact.removed, impact.added, impact.files
                            )
                        };
                        view.impact = Some(impact);
                    }
                    Err(e) => view.note = e.to_string(),
                }
                cx.notify();
            });
        }));
    }

    fn submit(&self, action: RevisionAction, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(head), Some(row), Some(_)) = (
            self.head,
            self.entries.get(self.selected),
            self.impact.as_ref(),
        ) else {
            return;
        };
        let request = RevisionRequest {
            head,
            branch: self.branch.clone(),
            ids: vec![row.id],
            action,
        };
        let _ = self.shell.update(cx, |shell, cx| {
            if shell.active_session().as_ref() != Some(&self.session)
                || self.session.read(cx).changes.writing
            {
                return;
            }
            shell.integrate(Integration::Revisions(request), w, cx);
        });
    }

    fn ref_item(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let name = &self.refs[ix];
        let label = name
            .strip_prefix("refs/heads/")
            .or_else(|| name.strip_prefix("refs/remotes/"))
            .unwrap_or(name)
            .to_owned();
        let hover = to_hsla(theme.colors.bg_hover);
        let full = name.clone();
        h_flex()
            .id(("reflog-ref", ix))
            .test_support()
            .role(gpui_kit::Role::Button)
            .aria_label(format!("Reflog: {name}"))
            .aria_selected(ix == self.active)
            .cursor_pointer()
            .rounded(px(5.))
            .w_full()
            .h(px(32.))
            .px(px(8.))
            .when(ix == self.active, |d| {
                d.bg(to_hsla(theme.colors.accent_subtle))
            })
            .when(ix != self.active, |d| d.hover(move |s| s.bg(hover)))
            .child(heading(theme).child(label))
            .tooltip(move |w, cx| Tooltip::new(full.clone()).build(w, cx))
            .on_click(cx.listener(move |view, _, _, cx| view.load(ix, cx)))
    }

    fn entry(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let row = &self.entries[ix];
        let summary = row.summary.as_deref().unwrap_or("Commit unavailable");
        let title = match row.action.split_once(": ") {
            Some((action, subject)) if subject == summary => action,
            _ => &row.action,
        };
        let hover = to_hsla(theme.colors.bg_hover);
        let tip = format!("{}\n{}\n{}", row.action, summary, row.id.to_hex());
        v_flex()
            .id(("recovery-entry", ix))
            .test_support()
            .role(gpui_kit::Role::Button)
            .aria_label(format!("{}: {} · {}", row.id.short_hex(), title, summary))
            .aria_selected(ix == self.selected)
            .w_full()
            .h(px(52.))
            .px(px(10.))
            .rounded(px(5.))
            .justify_center()
            .cursor_pointer()
            .when(ix == self.selected, |d| {
                d.bg(to_hsla(theme.colors.accent_subtle))
            })
            .when(ix != self.selected, |d| d.hover(move |s| s.bg(hover)))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(heading(theme).flex_1().child(title.to_owned()))
                    .child(
                        metadata(theme)
                            .child(format_relative_seconds(row.time, now_unix_seconds())),
                    ),
            )
            .child(metadata(theme).truncate().child(format!(
                "{}   {}",
                row.id.short_hex(),
                summary
            )))
            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
            .on_click(cx.listener(move |view, _, _, cx| view.preview(ix, cx)))
    }
}

impl Render for Recovery {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = AppState::global(cx).active_theme.clone();
        let owner = cx.entity();
        let refs = gpui_kit::uniform_list("log-refs", self.refs.len(), move |range, _, cx| {
            let theme = AppState::global(cx).active_theme.clone();
            owner.update(cx, |v, cx| {
                range
                    .map(|ix| v.ref_item(ix, &theme, cx).into_any_element())
                    .collect()
            })
        })
        .size_full();
        let owner = cx.entity();
        let entries = gpui_kit::uniform_list(
            ("reflog", self.active),
            self.entries.len(),
            move |range, _, cx| {
                let theme = AppState::global(cx).active_theme.clone();
                owner.update(cx, |v, cx| {
                    range
                        .map(|ix| v.entry(ix, &theme, cx).into_any_element())
                        .collect()
                })
            },
        )
        .size_full();
        let height = (w.viewport_size().height - px(340.)).clamp(
            px(145.),
            px((self.entries.len() * 52).clamp(170, 365) as f32),
        );
        let target = self.entries.get(self.selected).map(|row| row.id);
        let branch = self
            .branch
            .as_deref()
            .and_then(|b| b.strip_prefix("refs/heads/"))
            .unwrap_or("Detached HEAD");
        let mut footer = h_flex().gap(px(10.));
        if let (Some(head), Some(id)) = (self.head, target) {
            footer = footer.child(heading(&theme).truncate().child(format!(
                "{branch} · {} → {}",
                head.short_hex(),
                id.short_hex()
            )));
        }
        let explanation = "Select a recorded commit. Creating a branch keeps your current checkout and local changes.";
        let browser = h_flex()
            .gap(px(10.))
            .h(height)
            .child(div().w(px(180.)).h_full().child(refs))
            .child(div().flex_1().min_w_0().h_full().child(entries));
        v_flex()
            .gap(px(10.))
            .child(metadata(&theme).child(explanation))
            .child(browser)
            .child(footer.child(metadata(&theme).child(self.note.clone())))
            .when_some(self.impact.as_ref().and_then(|i| i.blocked_path.as_ref()), |d,path| {
                d.child(metadata(&theme).text_color(to_hsla(theme.colors.status_warning)).truncate()
                    .child(format!("Restore blocked. Move the local file aside and reselect the entry: {path}")))
            })
            .child(self.controls(target, cx))
    }
}

impl Recovery {
    fn create_branch(&self, w: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.name.read(cx).focus_handle(cx).focus(w, cx);
            return;
        }
        self.submit(RevisionAction::RecoverBranch(name), w, cx);
    }

    fn controls(&self, target: Option<CommitId>, cx: &mut Context<Self>) -> Div {
        let enabled = self.impact.is_some() && !self.session.read(cx).changes.writing;
        let input = Input::new(&self.name).accessibility_id("recovery-name");
        let create = button("recover-branch")
            .primary()
            .label("Create branch here…")
            .disabled(!enabled)
            .on_click(cx.listener(|view, _, w, cx| view.create_branch(w, cx)));
        let blocked = self
            .impact
            .as_ref()
            .is_some_and(|i| i.blocked_path.is_some());
        let restore = button("restore-branch")
            .label("Restore current branch…")
            .disabled(!enabled || blocked || self.branch.is_none() || target == self.head)
            .on_click(cx.listener(|view, _, w, cx| {
                if let Some(impact) = view.impact.clone() {
                    view.submit(RevisionAction::Restore(impact), w, cx);
                }
            }));
        h_flex()
            .gap(px(8.))
            .child(div().flex_1().child(input))
            .child(create)
            .child(restore)
    }
}

impl BetterGitShell {
    pub(super) fn open_recovery(&self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        if w.has_active_dialog(cx) {
            return;
        }
        let tab = session.read(cx);
        let branch = tab
            .refs
            .iter()
            .find(|r| r.kind == RefKind::LocalBranch && r.is_head)
            .map(|r| r.full_name.clone());
        let head = tab.head_oid;
        let mut refs = vec!["HEAD".into()];
        refs.extend(
            tab.refs
                .iter()
                .filter(|r| matches!(r.kind, RefKind::LocalBranch | RefKind::RemoteBranch))
                .map(|r| r.full_name.clone()),
        );
        let shell = cx.weak_entity();
        let name = cx.new(|cx| InputState::new(w, cx).placeholder("New branch name"));
        let view = cx.new(|cx| {
            let mut view = Recovery {
                shell,
                session,
                head,
                branch,
                refs,
                active: 0,
                entries: Vec::new(),
                selected: 0,
                impact: None,
                note: String::new(),
                name,
                task: None,
            };
            view.load(0, cx);
            view
        });
        w.open_dialog(cx, move |d, w, _| {
            let confirm = view.clone();
            d.title("Recovery Center")
                .on_ok(move |_, w, cx| {
                    confirm.update(cx, |v, cx| v.create_branch(w, cx));
                    false
                })
                .w((w.viewport_size().width - px(48.)).min(px(850.)))
                .child(view.clone())
        });
    }
}
