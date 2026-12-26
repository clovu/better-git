//! Reusable UI building blocks shared across Better Git views (`docs/02-architecture.md` §4.5).

use app_theme::Theme;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{Div, Keystroke, ParentElement as _, SharedString, Styled as _, div, px};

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

use app_core::model::FileChangeKind;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{ElementId, FontWeight};

/// Shared control geometry, independent of the list density setting.
pub const CONTROL: f32 = 26.;
pub const INSET: f32 = 12.;

pub fn glyph(name: IconName) -> Icon {
    Icon::new(name).with_size(px(15.)).flex_shrink_0()
}

pub fn button(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .small()
        .h(px(CONTROL))
        .px(px(9.))
        .text_size(px(12.))
}

pub fn icon_button(
    id: impl Into<ElementId>,
    name: IconName,
    label: impl Into<SharedString>,
) -> Button {
    let label = label.into();
    Button::new(id)
        .ghost()
        .small()
        .size(px(CONTROL))
        .icon(glyph(name))
        .accessibility_label(label.clone())
        .tooltip(label)
}

pub fn segments(theme: &Theme) -> Div {
    h_flex()
        .flex_shrink_0()
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(theme.metrics.control_radius + 2.))
        .bg(to_hsla(theme.colors.bg_active))
}

pub fn segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    theme: &Theme,
) -> Button {
    let b = button(id).ghost().toggled(active).label(label).h(px(24.));
    if active {
        b.bg(to_hsla(theme.colors.bg_elevated))
            .text_color(to_hsla(theme.colors.fg_primary))
            .font_weight(FontWeight::SEMIBOLD)
    } else {
        b.text_color(to_hsla(theme.colors.fg_secondary))
    }
}

pub fn toolbar(theme: &Theme) -> Div {
    h_flex()
        .w_full()
        .flex_shrink_0()
        .min_h(px(theme.metrics.toolbar_height))
        .px(px(INSET))
        .py(px(6.))
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(to_hsla(theme.colors.border_default))
}

pub fn heading(theme: &Theme) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(px(theme.typography.body_size))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(to_hsla(theme.colors.fg_primary))
}

pub fn metadata(theme: &Theme) -> Div {
    div()
        .text_size(px(theme.typography.caption_size))
        .text_color(to_hsla(theme.colors.fg_secondary))
}

pub fn file_badge(kind: FileChangeKind, letter: &'static str, theme: &Theme) -> Div {
    let c = &theme.colors;
    let color = match letter {
        "!" => c.git_conflict,
        "?" => c.git_untracked,
        _ => match kind {
            FileChangeKind::Added => c.git_added,
            FileChangeKind::Modified | FileChangeKind::TypeChange => c.git_modified,
            FileChangeKind::Deleted => c.git_deleted,
            FileChangeKind::Renamed | FileChangeKind::Copied => c.git_renamed,
            FileChangeKind::Submodule => c.accent_default,
        },
    };
    let color = to_hsla(color);
    h_flex()
        .size(px(18.))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .bg(color.opacity(0.12))
        .text_color(color)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(theme.typography.caption_size))
        .child(letter)
}
