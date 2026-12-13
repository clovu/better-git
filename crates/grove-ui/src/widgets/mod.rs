//! Reusable UI building blocks shared across Grove views (`docs/02-architecture.md` §4.5).

use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{Div, Keystroke, ParentElement as _, SharedString, Styled as _, div, px};
use grove_theme::Theme;

use crate::theme::to_hsla;

/// Render a keyboard shortcut badge using `gpui-kit`'s `Kbd` when parseable,
/// falling back to a styled monospace pill for composite labels.
pub fn render_shortcut_pill(
    keystroke_spec: &'static str,
    display_fallback: &str,
    theme: &Theme,
) -> Div {
    if !display_fallback.contains('/')
        && let Ok(stroke) = Keystroke::parse(keystroke_spec)
    {
        return div().child(Kbd::new(stroke));
    }

    div()
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(to_hsla(theme.colors.border_default))
        .bg(to_hsla(theme.colors.bg_muted))
        .text_size(px(theme.typography.caption_size))
        .text_color(to_hsla(theme.colors.fg_secondary))
        .child(SharedString::from(display_fallback.to_string()))
}

/// Render a consistent empty-state card with title, subtitle, and optional key hint.
pub fn render_empty_state(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    shortcut_hint: Option<(&'static str, &str)>,
    theme: &Theme,
) -> Div {
    let mut container = v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .p(px(24.0))
        .child(
            div()
                .text_size(px(theme.typography.view_title_size))
                .text_color(to_hsla(theme.colors.fg_primary))
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(460.0))
                .text_size(px(theme.typography.secondary_size))
                .text_color(to_hsla(theme.colors.fg_secondary))
                .child(subtitle.into()),
        );

    if let Some((stroke, display)) = shortcut_hint {
        container = container.child(
            h_flex()
                .pt(px(4.0))
                .gap(px(6.0))
                .items_center()
                .child(render_shortcut_pill(stroke, display, theme)),
        );
    }

    container
}
