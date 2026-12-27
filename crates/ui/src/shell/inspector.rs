//! Commit Details Inspector pane (`FR-HIST-03`, `FR-HIST-04`, `docs/03-ui-design.md` §3.3).

use std::rc::Rc;

use crate::widgets::{button, file_badge, heading, icon_button, metadata, toolbar};
use app_core::I18n;
use app_core::model::{ChangedFile, CommitDetails, CommitId};
use app_theme::Theme;
use gpui_kit::TestSupportExt as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    App, ClipboardItem, Div, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::shell::session::RepoTabSession;
use crate::theme::to_hsla;
use crate::util::time::{format_relative_seconds, format_utc_timestamp, now_unix_seconds};

pub type SelectFileCallback = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;
pub type SelectParentCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub type JumpCommitCallback = Rc<dyn Fn(CommitId, &mut Window, &mut App)>;
pub type FileHistoryCallback = Rc<dyn Fn(CommitId, String, &mut Window, &mut App)>;

pub struct InspectorCallbacks {
    pub on_history: FileHistoryCallback,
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

    let summary = &details.summary_info;
    let full_sha = summary.id.to_hex();

    let sha_for_copy = full_sha.clone();
    let copy_btn = icon_button(
        "inspector-copy-sha",
        IconName::Copy,
        i18n.t("inspector.copy_sha").to_owned(),
    )
    .on_click(move |_, _window, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(sha_for_copy.clone()));
    });

    let header = toolbar(theme)
        .child(
            h_flex()
                .flex_1()
                .child(super::avatars::AvatarStack::new(
                    summary,
                    &session.remote_host,
                ))
                .child(heading(theme).child("Commit")),
        )
        .child(
            metadata(theme)
                .font_family(theme.typography.mono_font_family.clone())
                .child(full_sha[..12].to_owned()),
        )
        .child(copy_btn);
    // Keep the message and file rows in a single scroll surface. GPUI can
    // request an item more than once while measuring a variable-height list.
    let selected_parent = session.selected_parent_ix;
    let selected_file = session.selected_file_path.clone();
    let totals = session.file_totals;
    let details = details.clone();
    let theme = theme.clone();
    let i18n = i18n.clone();
    let content = gpui_kit::list(session.inspector_scroll.clone(), move |ix, _, _| {
        if ix == 0 {
            return render_summary(
                &details,
                selected_parent,
                selected_file.is_none(),
                totals,
                &i18n,
                &theme,
                &callbacks,
            )
            .into_any_element();
        }
        let file = &details.files[ix - 1];
        let selected = selected_file.as_ref() == Some(&file.path);
        let path = file.path.clone();
        let on_select = callbacks.on_select_file.clone();
        let history = callbacks.on_history.clone();
        let at = details.summary_info.id;
        let target = path.clone();
        h_flex()
            .w_full()
            .pb(px(2.))
            .child(div().flex_1().min_w_0().child(render_changed_file_row(
                ix - 1,
                file,
                selected,
                row_height,
                &theme,
                move |window, cx| on_select((!selected).then(|| path.clone()), window, cx),
            )))
            .child(
                icon_button(("file-history", ix), IconName::Clock, "File History")
                    .on_click(move |_, w, cx| history(at, target.clone(), w, cx)),
            )
            .into_any_element()
    })
    .w_full()
    .flex_1()
    .min_h_0()
    .p(px(14.));
    v_flex().size_full().child(header).child(content)
}

fn render_summary(
    details: &CommitDetails,
    selected_parent_ix: usize,
    all_selected: bool,
    (total_adds, total_dels): (u32, u32),
    i18n: &I18n,
    theme: &Theme,
    callbacks: &InspectorCallbacks,
) -> Div {
    let summary = &details.summary_info;
    let now_secs = now_unix_seconds();
    let author_rel = format_relative_seconds(summary.author_time, now_secs);
    let author_utc = format_utc_timestamp(summary.author_time);
    let committer_utc = format_utc_timestamp(summary.committer_time);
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

            chip = chip
                .tooltip(|w, cx| Tooltip::new("Compare with parent · ⌘-click to jump").build(w, cx))
                .role(gpui_kit::Role::Button)
                .aria_label(label.clone())
                .aria_selected(is_active_parent)
                .child(label)
                .on_click(move |event, window, cx| {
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

    let mut meta_card = v_flex().w_full().gap(px(8.)).child(render_meta_row(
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

    let message = details.message.trim_end();
    let (subject, body) = message.split_once('\n').unwrap_or((message, ""));
    let mut message_card = v_flex().w_full().gap(px(6.)).child(
        div()
            .text_size(px(theme.typography.view_title_size))
            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            .child(subject.to_owned()),
    );
    if !body.trim().is_empty() {
        message_card = message_card.child(
            div()
                .text_size(px(theme.typography.secondary_size))
                .child(body.trim().to_owned()),
        );
    }

    // Changed files header + list
    let on_select_all = callbacks.on_select_file.clone();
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
            let btn = button("inspector-all-files")
                .ghost()
                .label("All Files")
                .toggled(all_selected)
                .text_color(to_hsla(if all_selected {
                    theme.colors.fg_secondary
                } else {
                    theme.colors.accent_default
                }));
            btn.on_click(move |_, window, cx| {
                on_select_all(None, window, cx);
            })
        });

    let mut content = v_flex()
        .w_full()
        .gap(px(12.))
        .pb(px(12.))
        .child(message_card)
        .child(meta_card)
        .child(
            div()
                .h(px(1.))
                .w_full()
                .bg(to_hsla(theme.colors.border_default)),
        )
        .child(files_header);
    if details.files.is_empty() {
        content = content.child(metadata(theme).child(i18n.t("inspector.no_files").to_owned()));
    }
    content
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
) -> impl gpui_kit::IntoElement {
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
        .test_support()
        .role(gpui_kit::Role::Button)
        .aria_label(display_path.clone())
        .aria_selected(is_selected)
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
                .child(file_badge(file.kind, file.kind.badge_letter(), theme))
                .child(
                    div()
                        .min_w_0()
                        .max_w(gpui_kit::relative(0.72))
                        .truncate()
                        .text_size(px(theme.typography.secondary_size))
                        .child(file.path.rsplit('/').next().unwrap_or_default().to_owned()),
                )
                .children(file.path.rsplit_once('/').map(|(folder, _)| {
                    metadata(theme)
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .child(folder.to_owned())
                })),
        )
        .tooltip(move |w, cx| Tooltip::new(display_path.clone()).build(w, cx))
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
    crate::widgets::render_empty_state(title.to_owned(), subtitle.to_owned(), None, theme)
}
