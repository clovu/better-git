//! Changes-only actions. Hunk navigation uses the Git patch's hunk boundaries,
//! not the presentation widget's smaller groups of contiguous changes.
use crate::widgets::{button, icon_button};
use app_core::model::{
    DiffScopePreference as Scope, FileChangeKind, WhitespaceMode, WorkspaceMode,
};
use app_core::op::{DiscardRequest, PatchSelection, SourceLine, StageSelection};
use gpui_kit::assets::IconName;
use gpui_kit::component::diff::{DiffEvent, DiffLinePosition, DiffLineRange, DiffMode, DiffSide};
use gpui_kit::component::{Disableable as _, h_flex};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, ParentElement as _, Styled as _, WeakEntity,
    Window, div, px,
};

use super::BetterGitShell;
use super::composer::Write;
use super::session::{ChangesState, RepoTabSession};
use crate::app::AppState;

fn line(side: DiffSide, n: usize) -> SourceLine {
    match side {
        DiffSide::Original => SourceLine::Old(n),
        DiffSide::Modified => SourceLine::New(n),
    }
}

fn line_selection(range: &DiffLineRange, mode: DiffMode) -> PatchSelection {
    let a = line(range.side(), range.start());
    let b = line(range.end_side(), range.end());
    if mode == DiffMode::Unified {
        PatchSelection::UnifiedLines(a, b)
    } else {
        PatchSelection::Lines(a, b)
    }
}

fn target(state: &ChangesState, cx: &App) -> Result<PatchSelection, &'static str> {
    if state.scope == Scope::All {
        return Err("changes.partial_scope");
    }
    if state.whitespace != WhitespaceMode::None {
        return Err("changes.partial_filter");
    }
    let unsupported = "changes.partial_file";
    let [file] = state.diff.as_ref().ok_or(unsupported)?.files.as_slice() else {
        return Err(unsupported);
    };
    let widget = state.diff_state.read(cx);
    let [rendered] = widget.files() else {
        return Err(unsupported);
    };
    if state
        .preview_file()
        .is_none_or(|f| f.scope() != state.scope)
        || file.hint.is_some()
        || state.force_large
        || file.hunks.get(state.hunk).is_none()
        || !matches!(
            file.file.kind,
            FileChangeKind::Added
                | FileChangeKind::Deleted
                | FileChangeKind::Renamed
                | FileChangeKind::Modified
        )
    {
        return Err(unsupported);
    }
    match widget.selected_lines() {
        Some(range) if range.path() == rendered.path() => Ok(line_selection(&range, widget.mode())),
        Some(_) => Err(unsupported),
        None => Ok(PatchSelection::Hunk(state.hunk)),
    }
}

pub(super) fn line_label(pos: SourceLine) -> String {
    match pos {
        SourceLine::Old(n) => format!("−{n}"),
        SourceLine::New(n) => format!("+{n}"),
    }
}

pub(super) fn controls(
    state: &ChangesState,
    shell: Option<WeakEntity<BetterGitShell>>,
    cx: &App,
) -> Div {
    let app = AppState::global(cx);
    let i18n = &app.i18n;
    let mut row = h_flex().gap(px(6.)).min_w_0().flex_wrap();
    if state.diff.as_ref().is_none_or(|d| d.files.is_empty()) {
        return row;
    }
    let selection = match target(state, cx) {
        Ok(s) => s,
        Err(key) => return row.child(div().text_size(px(12.)).child(i18n.t(key).to_owned())),
    };
    let unstage = state.scope == Scope::Staged;
    let (key, location) = match selection {
        PatchSelection::Hunk(ix) => {
            let hunks = &state.diff.as_ref().unwrap().files[0].hunks;
            let key = if unstage {
                "changes.unstage_hunk"
            } else {
                "changes.stage_hunk"
            };
            (key, format!("{}/{}", ix + 1, hunks.len()))
        }
        PatchSelection::Lines(a, b) | PatchSelection::UnifiedLines(a, b) => {
            let key = if unstage {
                "changes.unstage_lines"
            } else {
                "changes.stage_lines"
            };
            let span = if a == b {
                line_label(a)
            } else {
                format!("{} … {}", line_label(a), line_label(b))
            };
            (key, span)
        }
    };
    let weak = shell.clone();
    row = row.child(
        button("partial-action")
            .label(format!("{} {location}", i18n.t(key)))
            .tooltip(i18n.t("changes.partial_hint").to_owned())
            .disabled(
                app.git_version.is_none()
                    || state.writing
                    || state.diff_task.is_some()
                    || state.status_task.is_some()
                    || state.status_error.is_some(),
            )
            .on_click(move |_, window, cx| {
                if let Some(weak) = &weak {
                    let _ = weak.update(cx, |shell, cx| {
                        shell.stage_partial(Some(selection), window, cx)
                    });
                }
            }),
    );
    if !unstage {
        let weak = shell.clone();
        row = row.child(
            icon_button(
                "discard-selection",
                IconName::Undo2,
                i18n.t(if matches!(selection, PatchSelection::Hunk(_)) {
                    "discard.hunk"
                } else {
                    "discard.lines"
                })
                .to_owned(),
            )
            .disabled(app.git_version.is_none() || !state.can_discard(true))
            .on_click(move |_, window, cx| {
                if let Some(weak) = &weak {
                    let _ = weak.update(cx, |shell, cx| {
                        shell.discard_change(true, Some(selection), window, cx)
                    });
                }
            }),
        );
    }
    if !matches!(selection, PatchSelection::Hunk(_)) {
        let ix = state.hunk;
        row = row.child(
            icon_button(
                "clear-lines",
                IconName::X,
                i18n.t("changes.clear_lines").to_owned(),
            )
            .on_click(move |_, _, cx| {
                if let Some(weak) = &shell {
                    let _ = weak.update(cx, |shell, cx| shell.goto_hunk(ix, cx));
                }
            }),
        );
    }
    row
}

impl ChangesState {
    pub(super) fn can_discard(&self, partial: bool) -> bool {
        if !partial && self.marks.len() > 1 {
            return !self.writing
                && self.status_task.is_none()
                && self.status_error.is_none()
                && self.snapshot.as_ref().is_some_and(|s| s.can_commit())
                && self.selection().iter().all(|f| f.is_discardable());
        }
        if self.writing
            || self.status_task.is_some()
            || self.status_error.is_some()
            || self.diff_task.is_some()
            || self.scope != Scope::Unstaged
            || self.whitespace != WhitespaceMode::None
            || !self.snapshot.as_ref().is_some_and(|s| s.can_commit())
        {
            return false;
        }
        let Some(file) = self.preview_file() else {
            return false;
        };
        // Backspace in the file list must never act on the other row of a
        // partially staged path just because the diff scope was switched.
        if !partial && self.selected.and_then(|ix| self.rows().get(ix)) != Some(file) {
            return false;
        }
        file.is_discardable()
            && self
                .diff
                .as_ref()
                .and_then(|d| d.worktree.as_ref())
                .is_some_and(|stamp| stamp.path == file.path)
    }
}

// Use a single index across files, matching the order of the change ruler.
fn hunks(
    diff: &app_core::model::Diff,
) -> impl Iterator<Item = (&str, &app_core::model::DiffHunkSummary)> {
    diff.files
        .iter()
        .flat_map(|f| f.hunks.iter().map(|h| (f.file.path.as_str(), h)))
}

impl BetterGitShell {
    pub(super) fn observe_changes_diff(
        &self,
        session: &Entity<RepoTabSession>,
        cx: &mut Context<Self>,
    ) {
        let diff = session.read(cx).changes.diff_state.clone();
        let weak = session.downgrade();
        cx.subscribe(&diff, move |shell, widget, event: &DiffEvent, cx| {
            let Some(session) = weak.upgrade() else {
                return;
            };
            let pos = match event {
                DiffEvent::SelectionChanged(range) => range
                    .as_ref()
                    .map(|r| (r.path().clone(), r.side(), r.start())),
                DiffEvent::Scrolled => {
                    let diff = widget.read(cx);
                    diff.top_visible_line(DiffSide::Modified)
                        .or_else(|| diff.top_visible_line(DiffSide::Original))
                        .map(|p| (p.path().clone(), p.side(), p.line()))
                }
                _ => return,
            };
            if let Some((path, side, n)) = pos {
                session.update(cx, |s, _| {
                    let state = &mut s.changes;
                    let Some(diff) = &state.diff else {
                        return;
                    };
                    if let Some(ix) = hunks(diff).position(|(file, h)| {
                        if file != path.as_str() {
                            return false;
                        }
                        let (start, count) = if side == DiffSide::Original {
                            (h.old_start, h.old_lines)
                        } else {
                            (h.new_start, h.new_lines)
                        };
                        (start as usize..(start + count) as usize).contains(&n)
                    }) {
                        state.hunk = ix;
                    }
                });
            }
            shell.panels[3].update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub(super) fn step_hunk(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        let state = &session.read(cx).changes;
        let Some(diff) = &state.diff else {
            return;
        };
        let count: usize = diff.files.iter().map(|file| file.hunks.len()).sum();
        if count > 0 {
            self.goto_hunk(
                if forward {
                    (state.hunk + 1) % count
                } else {
                    (state.hunk + count - 1) % count
                },
                cx,
            );
        }
    }

    pub(super) fn goto_hunk(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        session.update(cx, |s, cx| {
            let state = &mut s.changes;
            let Some((path, h)) = state.diff.as_ref().and_then(|d| hunks(d).nth(ix)) else {
                return;
            };
            let (side, n) = if h.new_lines == 0 {
                (DiffSide::Original, h.old_start)
            } else {
                (DiffSide::Modified, h.new_start)
            };
            state.hunk = ix;
            state.diff_state.update(cx, |widget, cx| {
                widget.set_selected_lines(None, cx);
                widget.scroll_to_line(
                    DiffLinePosition::new(path.to_owned(), side, n.max(1) as usize),
                    cx,
                );
            });
        });
        self.panels[3].update(cx, |_, cx| cx.notify());
    }

    pub(super) fn review_discard(
        &mut self,
        session: Entity<RepoTabSession>,
        files: Vec<app_core::model::Change>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = &session.read(cx).changes;
        if state.writing || !state.snapshot.as_ref().is_some_and(|s| s.can_commit()) {
            return;
        }

        let base = state.snapshot.as_ref().unwrap().base.clone();
        let repo = session.read(cx).handle.clone();
        let service = AppState::global(cx).changes_service.clone();
        session.update(cx, |s, _| s.changes.writing = true);
        self.notify_panels(cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { service.review_files(&repo, files) })
                .await;
            let _ = this.update_in(cx, |shell, window, cx| {
                session.update(cx, |s, _| s.changes.writing = false);
                if shell.active_session().as_ref() == Some(&session) {
                    match result {
                        Ok(files) => shell.write_changes(
                            session.clone(),
                            Write::Files(base, files),
                            window,
                            cx,
                        ),
                        Err(e) => {
                            session.update(cx, |s, _| s.changes.write_error = Some(e.to_string()))
                        }
                    }
                }
                shell.flush_refresh(&session, window, cx);
                shell.notify_panels(cx);
            });
        })
        .detach();
    }

    pub(super) fn discard_change(
        &mut self,
        partial: bool,
        expected: Option<PatchSelection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shared.workspace_mode.get() != WorkspaceMode::Changes {
            return;
        }
        let Some(session) = self.active_session() else {
            return;
        };
        let state = &session.read(cx).changes;
        if !state.can_discard(partial) {
            return;
        }
        if !partial && state.marks.len() > 1 {
            self.review_discard(session.clone(), state.selection(), window, cx);
            return;
        }
        let (Some(file), Some(diff), Some(snapshot)) = (
            state.preview_file(),
            state.diff.as_ref(),
            state.snapshot.as_ref(),
        ) else {
            return;
        };
        let Some(worktree) = diff.worktree.clone() else {
            return;
        };
        let (selection, reviewed_patch) = if partial {
            let Ok(selected) = target(state, cx) else {
                return;
            };
            if expected.is_some_and(|s| s != selected) {
                return;
            }
            (Some(selected), diff.files[0].patch.clone())
        } else {
            (None, String::new())
        };
        let request = DiscardRequest {
            file: file.clone(),
            base: snapshot.base.clone(),
            worktree,
            selection,
            context_lines: state.context_lines,
            reviewed_patch,
        };
        self.write_changes(session, Write::Discard(Box::new(request)), window, cx);
    }

    pub(super) fn stage_partial(
        &mut self,
        expected: Option<PatchSelection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shared.workspace_mode.get() != WorkspaceMode::Changes {
            return;
        }
        let Some(session) = self.active_session() else {
            return;
        };
        let state = &session.read(cx).changes;
        if state.diff_task.is_some() {
            return;
        }
        let Ok(selection) = target(state, cx) else {
            return;
        };
        if expected.is_some_and(|s| s != selection) {
            return;
        }
        let Some(file) = state.preview_file() else {
            return;
        };
        let Some(diff) = state.diff.as_ref().and_then(|d| d.files.first()) else {
            return;
        };
        let request = StageSelection {
            file: file.clone(),
            scope: state.scope,
            context_lines: state.context_lines,
            reviewed_patch: diff.patch.clone(),
            selection,
        };
        self.write_changes(session, Write::Partial(request), window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SourceLine::{New, Old};

    #[test]
    fn gutter_selection_keeps_side_and_layout() {
        let range = DiffLineRange::new("file", DiffSide::Original, 2, 5);
        assert_eq!(
            line_selection(&range, DiffMode::Split),
            PatchSelection::Lines(Old(2), Old(5))
        );
        let range = range.with_end_side(DiffSide::Modified);
        assert_eq!(
            line_selection(&range, DiffMode::Unified),
            PatchSelection::UnifiedLines(Old(2), New(5))
        );
    }
}
