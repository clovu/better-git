//! Commit Details Inspector pane (`FR-HIST-03`, `FR-HIST-04`, `docs/03-ui-design.md` §3.4).

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::{
    App, ClipboardItem, Div, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use grove_core::I18n;
use grove_core::model::{ChangedFile, CommitDetails, CommitId, FileChangeKind};
use grove_theme::Theme;

use crate::shell::session::RepoTabSession;
use crate::theme::to_hsla;
use crate::util::time::{format_relative_seconds, format_utc_timestamp, now_unix_seconds};

pub type SelectFileCallback = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;
pub type SelectParentCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub type JumpCommitCallback = Rc<dyn Fn(CommitId, &mut Window, &mut App)>;

pub struct InspectorCallbacks {
    pub on_select_file: SelectFileCallback,
    pub on_select_parent: SelectParentCallback,
    pub on_jump_commit: JumpCommitCallback,
}

pub fn render_inspector_pane(
    session: Option<&RepoTabSession>,
    row_height: f32,
    i18n: &I18n,
    theme: &Theme,
    callbacks: InspectorCallbacks,
) -> Div {
    let Some(session) = session else {
        return render_empty_inspector(
            i18n.t("inspector.empty.title"),
            i18n.t("inspector.empty.subtitle"),
            theme,
        );
    };

    if session.loading_details && session.commit_details.is_none() {
        return render_empty_inspector(i18n.t("graph.loading"), "", theme);
    }

    let Some(details) = &session.commit_details else {
        return render_empty_inspector(
            i18n.t("inspector.empty.title"),
            i18n.t("inspector.empty.subtitle"),
            theme,
        );
    };

    render_commit_details(
        details,
        session.selected_parent_ix,
        session.selected_file_path.as_deref(),
        row_height,
        i18n,
        theme,
        callbacks,
    )
}

fn render_commit_details(
    details: &CommitDetails,
    selected_parent_ix: usize,
    selected_file_path: Option<&str>,
    row_height: f32,
    i18n: &I18n,
    theme: &Theme,
    callbacks: InspectorCallbacks,
) -> Div {
    let summary = &details.summary_info;
    let full_sha = summary.id.to_hex();
    let short_sha = summary.id.short_hex();
    let sha_for_copy = full_sha.clone();
    let now_secs = now_unix_seconds();

    let author_rel = format_relative_seconds(summary.author_time, now_secs);
    let author_utc = format_utc_timestamp(summary.author_time);
    let committer_utc = format_utc_timestamp(summary.committer_time);

    let copy_btn = Button::new("inspector-copy-sha")
        .xsmall()
        .label(SharedString::from(i18n.t("inspector.copy_sha").to_string()))
        .on_click(move |_, _window, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(sha_for_copy.clone()));
        });

    let mut parents_row = h_flex().items_center().gap(px(6.0)).flex_wrap();
    if summary.parents.is_empty() {
        parents_row = parents_row.child(
            div()
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .child("root commit"),
        );
    } else {
        for (p_ix, parent_id) in summary.parents.iter().copied().enumerate() {
            let is_active_parent = p_ix == selected_parent_ix;
            let on_select_parent = callbacks.on_select_parent.clone();
            let on_jump_commit = callbacks.on_jump_commit.clone();
            let short = parent_id.short_hex();

            let mut chip = h_flex()
                .id(("inspector-parent-chip", p_ix))
                .items_center()
                .gap(px(4.0))
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .border_1()
                .cursor_pointer()
                .text_size(px(theme.typography.caption_size));

            if is_active_parent && summary.parents.len() > 1 {
                chip = chip
                    .bg(to_hsla(theme.colors.accent_subtle))
                    .border_color(to_hsla(theme.colors.accent_default))
                    .text_color(to_hsla(theme.colors.fg_primary));
            } else {
                chip = chip
                    .bg(to_hsla(theme.colors.bg_muted))
                    .border_color(to_hsla(theme.colors.border_default))
                    .text_color(to_hsla(theme.colors.fg_secondary));
            }

            let label = if summary.parents.len() > 1 {
                format!("P{} · {short}", p_ix + 1)
            } else {
                short
            };

            chip = chip.child(label).on_click(move |event, window, cx| {
                if event.modifiers().platform {
                    on_jump_commit(parent_id, window, cx);
                } else {
                    on_select_parent(p_ix, window, cx);
                }
            });
            parents_row = parents_row.child(chip);
        }
    }

    let show_separate_committer = details.committer_name != summary.author_name
        || details.committer_email != summary.author_email;

    let mut meta_card = v_flex()
        .w_full()
        .gap(px(6.0))
        .p(px(10.0))
        .rounded(px(6.0))
        .bg(to_hsla(theme.colors.bg_muted))
        .border_1()
        .border_color(to_hsla(theme.colors.border_default))
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(theme.typography.caption_size))
                                .text_color(to_hsla(theme.colors.fg_tertiary))
                                .child(SharedString::from(
                                    i18n.t("inspector.commit_sha").to_string(),
                                )),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .bg(to_hsla(theme.colors.bg_card))
                                .text_size(px(theme.typography.caption_size))
                                .text_color(to_hsla(theme.colors.fg_primary))
                                .child(format!(
                                    "{short_sha} ({})",
                                    &full_sha[..12.min(full_sha.len())]
                                )),
                        ),
                )
                .child(copy_btn),
        )
        .child(render_meta_row(
            i18n.t("inspector.author"),
            &format!(
                "{} <{}> · {author_rel} ({author_utc})",
                summary.author_name, summary.author_email
            ),
            theme,
        ));

    if show_separate_committer {
        meta_card = meta_card.child(render_meta_row(
            i18n.t("inspector.committer"),
            &format!(
                "{} <{}> · {committer_utc}",
                details.committer_name, details.committer_email
            ),
            theme,
        ));
    }

    meta_card = meta_card.child(
        h_flex()
            .w_full()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .w(px(66.0))
                    .flex_shrink_0()
                    .text_size(px(theme.typography.caption_size))
                    .text_color(to_hsla(theme.colors.fg_tertiary))
                    .child(SharedString::from(i18n.t("inspector.parents").to_string())),
            )
            .child(parents_row),
    );

    // Full commit message card
    let message_text = details.message.trim_end();
    let message_card = v_flex()
        .w_full()
        .p(px(10.0))
        .rounded(px(6.0))
        .bg(to_hsla(theme.colors.bg_muted))
        .border_1()
        .border_color(to_hsla(theme.colors.border_default))
        .child(
            div()
                .w_full()
                .text_size(px(theme.typography.body_size))
                .text_color(to_hsla(theme.colors.fg_primary))
                .child(SharedString::from(message_text.to_string())),
        );

    // Changed files header + list
    let total_adds: u32 = details.files.iter().map(|f| f.additions).sum();
    let total_dels: u32 = details.files.iter().map(|f| f.deletions).sum();
    let on_select_all = callbacks.on_select_file.clone();
    let all_selected = selected_file_path.is_none();

    let files_header = h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .pt(px(4.0))
        .child(
            h_flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(theme.typography.caption_size))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(to_hsla(theme.colors.fg_secondary))
                        .child(format!(
                            "{} ({})",
                            i18n.t("inspector.changed_files"),
                            details.files.len()
                        )),
                )
                .child(
                    div()
                        .text_size(px(theme.typography.caption_size))
                        .text_color(to_hsla(theme.colors.git_added))
                        .child(format!("+{total_adds}")),
                )
                .child(
                    div()
                        .text_size(px(theme.typography.caption_size))
                        .text_color(to_hsla(theme.colors.git_deleted))
                        .child(format!("-{total_dels}")),
                ),
        )
        .child({
            let btn = Button::new("inspector-all-files")
                .xsmall()
                .label(SharedString::from("All Files"));
            let btn = if all_selected { btn.primary() } else { btn };
            btn.on_click(move |_, window, cx| {
                on_select_all(None, window, cx);
            })
        });

    let mut files_list = v_flex().w_full().gap(px(2.0));
    if details.files.is_empty() {
        files_list = files_list.child(
            div()
                .py(px(8.0))
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .child(SharedString::from(i18n.t("inspector.no_files").to_string())),
        );
    } else {
        for (ix, file) in details.files.iter().enumerate() {
            let is_selected = selected_file_path == Some(file.path.as_str());
            let path_clone = file.path.clone();
            let on_select = callbacks.on_select_file.clone();
            files_list = files_list.child(render_changed_file_row(
                ix,
                file,
                is_selected,
                row_height,
                theme,
                move |window, cx| {
                    if is_selected {
                        on_select(None, window, cx);
                    } else {
                        on_select(Some(path_clone.clone()), window, cx);
                    }
                },
            ));
        }
    }

    div().size_full().child(
        v_flex()
            .id("inspector-scroll-container")
            .size_full()
            .overflow_y_scroll()
            .p(px(10.0))
            .gap(px(8.0))
            .child(meta_card)
            .child(message_card)
            .child(files_header)
            .child(files_list),
    )
}

fn render_meta_row(label: &str, value: &str, theme: &Theme) -> Div {
    h_flex()
        .w_full()
        .items_start()
        .gap(px(8.0))
        .child(
            div()
                .w(px(66.0))
                .flex_shrink_0()
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .child(SharedString::from(label.to_string())),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_secondary))
                .child(SharedString::from(value.to_string())),
        )
}

fn render_changed_file_row(
    ix: usize,
    file: &ChangedFile,
    is_selected: bool,
    row_height: f32,
    theme: &Theme,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui_kit::Stateful<Div> {
    let badge_color = match file.kind {
        FileChangeKind::Added => theme.colors.git_added,
        FileChangeKind::Modified | FileChangeKind::TypeChange => theme.colors.git_modified,
        FileChangeKind::Deleted => theme.colors.git_deleted,
        FileChangeKind::Renamed | FileChangeKind::Copied => theme.colors.git_renamed,
        FileChangeKind::Submodule => theme.colors.accent_default,
    };

    let display_path = if let Some(old) = &file.old_path
        && old != &file.path
    {
        format!("{old} → {}", file.path)
    } else {
        file.path.clone()
    };

    let bg = if is_selected {
        to_hsla(theme.colors.accent_subtle)
    } else {
        gpui_kit::Hsla::transparent_black()
    };

    h_flex()
        .id(("inspector-file-row", ix))
        .w_full()
        .min_h(px((row_height - 2.0).max(22.0)))
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(5.0))
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .bg(bg)
        .hover(|s| s.bg(to_hsla(theme.colors.bg_hover)))
        .cursor_pointer()
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .w(px(16.0))
                        .h(px(16.0))
                        .flex_shrink_0()
                        .rounded(px(3.0))
                        .bg(to_hsla(theme.colors.bg_muted))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(theme.typography.caption_size - 0.5))
                        .font_weight(gpui_kit::FontWeight::BOLD)
                        .text_color(to_hsla(badge_color))
                        .child(file.kind.badge_letter()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(theme.typography.body_size - 0.5))
                        .text_color(to_hsla(theme.colors.fg_primary))
                        .child(display_path),
                ),
        )
        .child(
            h_flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(4.0))
                .text_size(px(theme.typography.caption_size))
                .child(if file.is_binary {
                    div()
                        .text_color(to_hsla(theme.colors.fg_tertiary))
                        .child("BIN")
                } else {
                    h_flex()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_color(to_hsla(theme.colors.git_added))
                                .child(format!("+{}", file.additions)),
                        )
                        .child(
                            div()
                                .text_color(to_hsla(theme.colors.git_deleted))
                                .child(format!("-{}", file.deletions)),
                        )
                }),
        )
}

fn render_empty_inspector(title: &str, subtitle: &str, theme: &Theme) -> Div {
    v_flex()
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
                .max_w(px(260.0))
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_secondary))
                .child(SharedString::from(subtitle.to_string())),
        )
}
