//! IDEA-style Read-Only Diff Viewer (`FR-DIFF-01..05, 10, 11`, `docs/03-ui-design.md` §3.6).

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{Diff, DiffLinePosition, DiffMode, DiffSide};
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::{
    App, Div, Entity, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use grove_core::I18n;
use grove_core::model::{
    Diff as DiffData, FileDiff, FileSpecialHint, RulerMarkKind, WhitespaceMode,
};
use grove_theme::Theme;

use crate::keymap::{NextHunk, PreviousHunk, ToggleDiffMode, ToggleIgnoreWhitespace};
use crate::shell::session::RepoTabSession;
use crate::theme::to_hsla;

pub type DiffActionCallback = Rc<dyn Fn(&mut Window, &mut App)>;

pub type HunkCallback = Rc<dyn Fn(usize, &mut App)>;

pub struct DiffPaneCallbacks {
    pub on_hunk: Option<HunkCallback>,
    pub on_force_large_diff: DiffActionCallback,
    pub on_clear_file_scope: DiffActionCallback,
}

pub struct DiffPaneData<'a> {
    pub loading: bool,
    pub diff: Option<&'a DiffData>,
    pub path: Option<&'a str>,
    pub state: &'a Entity<gpui_kit::component::diff::DiffState>,
    pub whitespace: WhitespaceMode,
}

impl<'a> From<&'a RepoTabSession> for DiffPaneData<'a> {
    fn from(session: &'a RepoTabSession) -> Self {
        Self {
            loading: session.loading_diff,
            diff: session.current_diff.as_ref(),
            path: session.selected_file_path.as_deref(),
            state: &session.diff_state,
            whitespace: session.whitespace_mode,
        }
    }
}

pub fn render_diff_pane(
    data: Option<DiffPaneData<'_>>,
    i18n: &I18n,
    theme: &Theme,
    callbacks: DiffPaneCallbacks,
    cx: &App,
) -> Div {
    let Some(data) = data else {
        return render_empty_diff(
            i18n.t("diff.empty.title"),
            i18n.t("diff.empty.subtitle"),
            theme,
        );
    };

    if data.loading && data.diff.is_none() {
        return render_empty_diff(i18n.t("graph.loading"), "", theme);
    }

    let Some(diff_data) = data.diff else {
        return render_empty_diff(
            i18n.t("diff.empty.title"),
            i18n.t("diff.empty.subtitle"),
            theme,
        );
    };

    if diff_data.files.is_empty() {
        return render_empty_diff(
            i18n.t("inspector.no_files"),
            i18n.t("diff.identical.subtitle"),
            theme,
        );
    }

    let current_mode = data.state.read(cx).mode();
    let ignoring_ws = data.whitespace != WhitespaceMode::None;
    let active_file = match data.path {
        Some(path) => diff_data
            .files
            .iter()
            .find(|f| f.file.path == path || f.file.old_path.as_deref() == Some(path)),
        None => diff_data.files.first(),
    };

    let (header_label, adds, dels, hunk_count) = if let Some(scoped_path) = data.path
        && let Some(fd) = active_file
    {
        (
            scoped_path.to_owned(),
            fd.file.additions,
            fd.file.deletions,
            fd.hunks.len(),
        )
    } else {
        let hunks: usize = diff_data.files.iter().map(|f| f.hunks.len()).sum();
        (
            format!("{} files", diff_data.files.len()),
            diff_data.total_additions,
            diff_data.total_deletions,
            hunks,
        )
    };

    let split_btn = {
        let btn = Button::new("diff-mode-split")
            .xsmall()
            .label(SharedString::from(i18n.t("diff.mode.split").to_string()));
        let btn = if current_mode == DiffMode::Split {
            btn.primary()
        } else {
            btn
        };
        btn.on_click(move |_, window, cx| {
            if current_mode != DiffMode::Split {
                window.dispatch_action(Box::new(ToggleDiffMode), cx);
            }
        })
    };

    let unified_btn = {
        let btn = Button::new("diff-mode-unified")
            .xsmall()
            .label(SharedString::from(i18n.t("diff.mode.unified").to_string()));
        let btn = if current_mode == DiffMode::Unified {
            btn.primary()
        } else {
            btn
        };
        btn.on_click(move |_, window, cx| {
            if current_mode != DiffMode::Unified {
                window.dispatch_action(Box::new(ToggleDiffMode), cx);
            }
        })
    };

    let ws_label = if ignoring_ws {
        i18n.t("diff.whitespace.ignore")
    } else {
        i18n.t("diff.whitespace.show")
    };
    let ws_btn = {
        let btn = Button::new("diff-toggle-ws")
            .xsmall()
            .label(SharedString::from(ws_label.to_string()));
        let btn = if ignoring_ws { btn.primary() } else { btn };
        btn.on_click(|_, window, cx| {
            window.dispatch_action(Box::new(ToggleIgnoreWhitespace), cx);
        })
    };

    let prev_btn = Button::new("diff-prev-hunk")
        .xsmall()
        .label(SharedString::from(format!(
            "↑ {} (⇧F7)",
            i18n.t("diff.hunk.prev")
        )))
        .on_click(|_, window, cx| {
            window.dispatch_action(Box::new(PreviousHunk), cx);
        });

    let next_btn = Button::new("diff-next-hunk")
        .xsmall()
        .label(SharedString::from(format!(
            "↓ {} (F7)",
            i18n.t("diff.hunk.next")
        )))
        .on_click(|_, window, cx| {
            window.dispatch_action(Box::new(NextHunk), cx);
        });

    let mut left_info = h_flex()
        .items_center()
        .gap(px(8.0))
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_size(px(theme.typography.caption_size))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(to_hsla(theme.colors.fg_primary))
                .child(header_label),
        )
        .child(
            div()
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.git_added))
                .child(format!("+{adds}")),
        )
        .child(
            div()
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.git_deleted))
                .child(format!("-{dels}")),
        )
        .child(
            div()
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .child(format!("{hunk_count} hunks")),
        );

    if data.path.is_some() && diff_data.files.len() > 1 {
        let on_clear = callbacks.on_clear_file_scope.clone();
        left_info = left_info.child(
            Button::new("diff-show-all-files")
                .xsmall()
                .label(SharedString::from(format!(
                    "All {} files",
                    diff_data.files.len()
                )))
                .on_click(move |_, window, cx| on_clear(window, cx)),
        );
    }

    let toolbar = h_flex()
        .w_full()
        .px(px(10.0))
        .py(px(5.0))
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .bg(to_hsla(theme.colors.bg_muted))
        .border_b_1()
        .border_color(to_hsla(theme.colors.border_default))
        .child(left_info)
        .child(
            h_flex()
                .items_center()
                .gap(px(4.0))
                .flex_shrink_0()
                .child(split_btn)
                .child(unified_btn)
                .child(ws_btn)
                .child(prev_btn)
                .child(next_btn),
        );

    // Check if the scoped single file (or sole file in commit) has a special hint or empty patch.
    let single_target: Option<&FileDiff> = if data.path.is_some() {
        active_file
    } else if diff_data.files.len() == 1 {
        diff_data.files.first()
    } else {
        None
    };

    let body = if let Some(fd) = single_target
        && let Some(hint) = &fd.hint
    {
        render_special_hint_card(fd, hint, i18n, theme, callbacks.on_force_large_diff)
    } else if let Some(fd) = single_target
        && fd.patch.trim().is_empty()
    {
        render_empty_diff(
            i18n.t("diff.identical.title"),
            i18n.t("diff.identical.subtitle"),
            theme,
        )
    } else {
        let diff_entity = data.state.clone();
        let ruler = render_change_ruler(active_file, diff_entity.clone(), theme, callbacks.on_hunk);
        h_flex()
            .flex_1()
            .w_full()
            .min_h_0()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .child(Diff::new(&diff_entity).size_full()),
            )
            .child(ruler)
    };

    v_flex().size_full().min_h_0().child(toolbar).child(body)
}

fn render_change_ruler(
    file_diff: Option<&FileDiff>,
    diff_state: gpui_kit::Entity<gpui_kit::component::diff::DiffState>,
    theme: &Theme,
    on_hunk: Option<HunkCallback>,
) -> Div {
    let mut strip = div()
        .w(px(12.0))
        .h_full()
        .flex_shrink_0()
        .relative()
        .bg(to_hsla(theme.colors.bg_muted))
        .border_l_1()
        .border_color(to_hsla(theme.colors.border_default));

    let Some(fd) = file_diff else {
        return strip;
    };

    for (ix, mark) in fd.ruler_marks.iter().copied().enumerate() {
        let color = match mark.kind {
            RulerMarkKind::Added => theme.colors.git_added,
            RulerMarkKind::Deleted => theme.colors.git_deleted,
            RulerMarkKind::Modified => theme.colors.git_modified,
        };
        let top_pct = (mark.start_ratio * 100.0).clamp(0.0, 98.5);
        let height_pct = ((mark.end_ratio - mark.start_ratio) * 100.0).clamp(1.5, 100.0 - top_pct);
        let target_line = fd
            .hunks
            .get(mark.hunk_index)
            .map(|h| h.new_start.max(1) as usize)
            .unwrap_or(1);
        let path_str = fd.file.path.clone();
        let state_for_click = diff_state.clone();
        let on_hunk = on_hunk.clone();

        strip = strip.child(
            div()
                .id(("diff-ruler-mark", ix))
                .absolute()
                .left(px(2.0))
                .right(px(2.0))
                .top(gpui_kit::relative(top_pct / 100.0))
                .h(gpui_kit::relative(height_pct / 100.0))
                .min_h(px(4.0))
                .rounded(px(2.0))
                .bg(to_hsla(color))
                .cursor_pointer()
                .on_click(move |_, _window, cx| {
                    if let Some(handler) = &on_hunk {
                        handler(mark.hunk_index, cx);
                        return;
                    }
                    let pos = DiffLinePosition::new(
                        SharedString::from(path_str.clone()),
                        DiffSide::Modified,
                        target_line,
                    );
                    state_for_click.update(cx, |s, cx| {
                        s.scroll_to_line(pos, cx);
                    });
                }),
        );
    }

    strip
}

fn render_special_hint_card(
    fd: &FileDiff,
    hint: &FileSpecialHint,
    i18n: &I18n,
    theme: &Theme,
    on_force_large: DiffActionCallback,
) -> Div {
    match hint {
        FileSpecialHint::Binary { old_size, new_size } => {
            let detail = format!(
                "{} · old: {} B → new: {} B",
                i18n.t("diff.binary.subtitle"),
                old_size
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "—".to_string()),
                new_size
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "—".to_string()),
            );
            render_empty_diff(i18n.t("diff.binary.title"), &detail, theme)
        }
        FileSpecialHint::TooLarge {
            byte_size,
            limit_bytes,
        } => {
            let kb = *byte_size / 1024;
            let limit_kb = *limit_bytes / 1024;
            v_flex()
                .flex_1()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .p(px(24.0))
                .child(
                    div()
                        .text_size(px(theme.typography.view_title_size))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(to_hsla(theme.colors.fg_primary))
                        .child(SharedString::from(i18n.t("diff.large.title").to_string())),
                )
                .child(
                    div()
                        .text_size(px(theme.typography.caption_size))
                        .text_color(to_hsla(theme.colors.fg_secondary))
                        .child(format!(
                            "{} is {kb} KiB (threshold: {limit_kb} KiB).",
                            fd.file.path
                        )),
                )
                .child(
                    Button::new("diff-load-large-anyway")
                        .small()
                        .primary()
                        .label(SharedString::from(
                            i18n.t("diff.large.load_anyway").to_string(),
                        ))
                        .on_click(move |_, window, cx| on_force_large(window, cx)),
                )
        }
        FileSpecialHint::SubmodulePointer { old_oid, new_oid } => {
            let old_label = old_oid
                .map(|id| id.short_hex())
                .unwrap_or_else(|| "(none)".to_string());
            let new_label = new_oid
                .map(|id| id.short_hex())
                .unwrap_or_else(|| "(removed)".to_string());
            render_empty_diff(
                i18n.t("diff.submodule.title"),
                &format!("{}: {old_label} → {new_label}", fd.file.path),
                theme,
            )
        }
    }
}

fn render_empty_diff(title: &str, subtitle: &str, theme: &Theme) -> Div {
    v_flex()
        .flex_1()
        .size_full()
        .items_center()
        .justify_center()
        .p(px(20.0))
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(theme.typography.view_title_size))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(to_hsla(theme.colors.fg_primary))
                .child(SharedString::from(title.to_string())),
        )
        .child(
            div()
                .max_w(px(360.0))
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_secondary))
                .child(SharedString::from(subtitle.to_string())),
        )
}
