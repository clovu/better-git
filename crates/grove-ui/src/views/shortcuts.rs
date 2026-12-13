//! `?` Keyboard Shortcuts cheat-sheet dialog (`docs/03-ui-design.md` §3.11, `FR-KBD-02`).

use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::{App, ParentElement as _, SharedString, Styled as _, Window, div, px};

use crate::app::AppState;
use crate::keymap::DEFAULT_SHORTCUTS;
use crate::theme::to_hsla;
use crate::widgets::render_shortcut_pill;

const GROUP_KEYS: &[&str] = &[
    "shortcuts.group.global",
    "shortcuts.group.focus",
    "shortcuts.group.navigation",
];

/// Open the Keyboard Shortcuts cheat-sheet modal dialog.
pub fn open_shortcuts_dialog(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, |dialog: Dialog, _window, cx| {
        let state = AppState::global(cx);
        let i18n = state.i18n.clone();
        let theme = state.active_theme.clone();

        let mut groups_col = v_flex().gap(px(16.0)).w_full();

        for &group_key in GROUP_KEYS {
            let heading = SharedString::from(i18n.t(group_key).to_string());
            let mut rows = v_flex().gap(px(6.0)).w_full();

            for entry in DEFAULT_SHORTCUTS
                .iter()
                .filter(|e| e.group_key == group_key)
            {
                let label = SharedString::from(i18n.t(entry.label_key).to_string());
                rows = rows.child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(6.0))
                        .bg(to_hsla(theme.colors.bg_muted))
                        .child(
                            div()
                                .text_size(px(theme.typography.body_size))
                                .text_color(to_hsla(theme.colors.fg_primary))
                                .child(label),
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
                    .gap(px(6.0))
                    .w_full()
                    .child(
                        div()
                            .text_size(px(theme.typography.caption_size))
                            .text_color(to_hsla(theme.colors.fg_secondary))
                            .child(heading),
                    )
                    .child(rows),
            );
        }

        let title = SharedString::from(i18n.t("shortcuts.title").to_string());
        let subtitle = SharedString::from(i18n.t("shortcuts.subtitle").to_string());

        dialog.title(title).w(px(560.0)).child(
            v_flex()
                .gap(px(12.0))
                .w_full()
                .child(
                    div()
                        .text_size(px(theme.typography.secondary_size))
                        .text_color(to_hsla(theme.colors.fg_secondary))
                        .child(subtitle),
                )
                .child(groups_col),
        )
    });
}
