//! `?` Keyboard Shortcuts cheat-sheet dialog (`docs/03-ui-design.md` §3.11, `FR-KBD-02`).

use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::{
    App, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::app::AppState;
use crate::keymap::DEFAULT_SHORTCUTS;
use crate::theme::to_hsla;
use crate::widgets::render_shortcut_pill;

const GROUP_KEYS: &[&str] = &[
    "shortcuts.group.global",
    "shortcuts.group.repository",
    "shortcuts.group.focus",
    "shortcuts.group.navigation",
    "shortcuts.group.changes",
    "shortcuts.group.diff",
];

/// Open the Keyboard Shortcuts cheat sheet dialog.
pub fn open_shortcuts_dialog(window: &mut Window, cx: &mut App) {
    let state = AppState::global(cx);
    let i18n = state.i18n.clone();
    let theme = state.active_theme.clone();

    let title = SharedString::from(i18n.t("shortcuts.title").to_string());
    let subtitle = SharedString::from(i18n.t("shortcuts.subtitle").to_string());

    window.open_dialog(cx, move |dialog: Dialog, _window, _cx| {
        let mut groups_col = v_flex().w_full().gap(px(14.0));

        for &group_key in GROUP_KEYS {
            let entries: Vec<_> = DEFAULT_SHORTCUTS
                .iter()
                .filter(|e| e.group_key == group_key)
                .collect();
            if entries.is_empty() {
                continue;
            }

            let mut rows = v_flex().w_full().gap(px(6.0));
            for entry in entries {
                rows = rows.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .py(px(3.0))
                        .px(px(6.0))
                        .rounded(px(theme.metrics.control_radius))
                        .bg(to_hsla(theme.colors.bg_muted))
                        .child(
                            div()
                                .text_size(px(theme.typography.body_size))
                                .text_color(to_hsla(theme.colors.fg_primary))
                                .child(SharedString::from(i18n.t(entry.label_key).to_string())),
                        )
                        .child(render_shortcut_pill(
                            entry.keystroke,
                            entry.keys_display,
                            &theme,
                        )),
                );
            }

            groups_col = groups_col.child(
                v_flex()
                    .w_full()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(theme.typography.caption_size))
                            .text_color(to_hsla(theme.colors.fg_secondary))
                            .child(SharedString::from(i18n.t(group_key).to_string())),
                    )
                    .child(rows),
            );
        }

        dialog.title(title.clone()).w(px(580.0)).child(
            v_flex()
                .id("shortcuts-scroll")
                .w_full()
                .max_h(px(480.0))
                .overflow_y_scroll()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(theme.typography.caption_size))
                        .text_color(to_hsla(theme.colors.fg_tertiary))
                        .child(subtitle.clone()),
                )
                .child(groups_col),
        )
    });
}
