//! Welcome screen and recent-repositories manager (`FR-REPO-01`, `FR-REPO-02`, `docs/03-ui-design.md` §2.4).

use crate::widgets::{glyph, icon_button};
use gpui_kit::assets::IconName;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    App, Div, ExternalPaths, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use grove_core::I18n;
use grove_core::model::RecentRepo;
use grove_theme::Theme;

use crate::keymap::OpenRepository;
use crate::theme::to_hsla;
use crate::util::time::{format_relative_millis, now_unix_millis};

pub type OpenPathCallback = Rc<dyn Fn(PathBuf, &mut Window, &mut App)>;
pub type TogglePinCallback = Rc<dyn Fn(i64, bool, &mut Window, &mut App)>;
pub type RemoveRecentCallback = Rc<dyn Fn(i64, &mut Window, &mut App)>;

pub type SetupCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;
pub struct WelcomeCallbacks {
    pub on_setup: SetupCallback,
    pub on_open_path: OpenPathCallback,
    pub on_toggle_pin: TogglePinCallback,
    pub on_remove_recent: RemoveRecentCallback,
}

pub fn render_welcome_screen(
    recent_repos: &[RecentRepo],
    selected_ix: usize,
    error_banner: Option<&str>,
    i18n: &I18n,
    theme: &Theme,
    callbacks: WelcomeCallbacks,
) -> gpui_kit::Stateful<Div> {
    let now_ms = now_unix_millis();
    let on_drop_path = callbacks.on_open_path.clone();

    let open_btn = Button::new("welcome-open-repo")
        .primary()
        .label(SharedString::from(format!(
            "{}  ⌘O",
            i18n.t("welcome.open_repo")
        )))
        .on_click(|_, window, cx| {
            window.dispatch_action(Box::new(OpenRepository), cx);
        });

    let clone = callbacks.on_setup.clone();
    let init = callbacks.on_setup.clone();
    let mut card = v_flex()
        .w(px(640.))
        .max_h(gpui_kit::relative(1.))
        .gap(px(22.))
        .child(
            v_flex()
                .w_full()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(25.))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(i18n.t("welcome.title").to_owned()),
                )
                .child(
                    div()
                        .text_color(to_hsla(theme.colors.fg_secondary))
                        .child(i18n.t("welcome.subtitle").to_owned()),
                )
                .child(
                    h_flex()
                        .gap(px(8.))
                        .pt(px(6.))
                        .child(open_btn.h(px(32.)).icon(glyph(IconName::FolderOpen)))
                        .child(
                            Button::new("welcome-clone")
                                .label("Clone…")
                                .on_click(move |_, w, cx| clone(true, w, cx)),
                        )
                        .child(
                            Button::new("welcome-init")
                                .label("Initialize…")
                                .on_click(move |_, w, cx| init(false, w, cx)),
                        ),
                ),
        );
    if let Some(err_msg) = error_banner {
        card = card.child(
            div()
                .w_full()
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(6.0))
                .bg(to_hsla(theme.colors.bg_muted))
                .border_1()
                .border_color(to_hsla(theme.colors.status_danger))
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.status_danger))
                .child(SharedString::from(err_msg.to_string())),
        );
    }

    let mut recent_section = v_flex().w_full().flex_1().min_h_0().gap(px(8.0)).child(
        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(theme.typography.caption_size))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(to_hsla(theme.colors.fg_secondary))
                    .child(SharedString::from(
                        i18n.t("welcome.recent_title").to_string(),
                    )),
            )
            .child(
                div()
                    .text_size(px(theme.typography.caption_size))
                    .text_color(to_hsla(theme.colors.fg_tertiary))
                    .child(format!("{}", recent_repos.len())),
            ),
    );

    if recent_repos.is_empty() {
        recent_section = recent_section.child(
            div()
                .w_full()
                .p(px(18.0))
                .rounded(px(8.0))
                .bg(to_hsla(theme.colors.bg_muted))
                .border_1()
                .border_color(to_hsla(theme.colors.border_default))
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .child(SharedString::from(
                    i18n.t("welcome.empty_recent").to_string(),
                )),
        );
    } else {
        let mut list = v_flex()
            .id("welcome-recent-scroll")
            .w_full()
            .max_h(px(330.0))
            .overflow_y_scroll()
            .gap(px(4.0));

        for (ix, repo) in recent_repos.iter().enumerate() {
            let is_selected = ix == selected_ix;
            let repo_path = repo.path.clone();
            let reveal_path = repo.path.clone();
            let repo_id = repo.id;
            let next_pinned = !repo.is_pinned;
            let on_open = callbacks.on_open_path.clone();
            let on_pin = callbacks.on_toggle_pin.clone();
            let on_remove = callbacks.on_remove_recent.clone();

            let opened_label = repo
                .last_opened_at
                .map(|ms| format_relative_millis(ms, now_ms))
                .unwrap_or_default();

            let pin_label = if repo.is_pinned {
                i18n.t("welcome.action.unpin")
            } else {
                i18n.t("welcome.action.pin")
            };

            let row_bg = if is_selected {
                to_hsla(theme.colors.accent_subtle)
            } else {
                gpui_kit::Hsla::transparent_black()
            };

            let mut title_row = h_flex().items_center().gap(px(6.0)).child(
                div()
                    .text_size(px(theme.typography.body_size))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(to_hsla(theme.colors.fg_primary))
                    .child(repo.name.clone()),
            );

            if repo.is_pinned {
                title_row = title_row.child(
                    div()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(to_hsla(theme.colors.accent_subtle))
                        .border_1()
                        .border_color(to_hsla(theme.colors.accent_default))
                        .text_size(px(theme.typography.caption_size - 1.0))
                        .text_color(to_hsla(theme.colors.accent_default))
                        .child(SharedString::from(
                            i18n.t("welcome.pinned_badge").to_string(),
                        )),
                );
            }

            let row = h_flex()
                .id(("welcome-recent-row", ix))
                .role(gpui_kit::Role::Button)
                .aria_label(repo.path.display().to_string())
                .aria_selected(is_selected)
                .w_full()
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(7.0))
                .flex_shrink_0()
                .bg(row_bg)
                .hover(|s| s.bg(to_hsla(theme.colors.bg_hover)))
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    on_open(repo_path.clone(), window, cx);
                })
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(title_row.min_w_0().overflow_hidden())
                        .child(
                            div()
                                .w_full()
                                .truncate()
                                .text_size(px(theme.typography.caption_size))
                                .text_color(to_hsla(theme.colors.fg_tertiary))
                                .child(repo.path.display().to_string()),
                        ),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .pr(px(4.0))
                                .text_size(px(theme.typography.caption_size))
                                .text_color(to_hsla(theme.colors.fg_tertiary))
                                .child(opened_label),
                        )
                        .child(
                            icon_button(("recent-pin", ix), IconName::Pin, pin_label.to_owned())
                                .toggled(repo.is_pinned)
                                .on_click(move |_, window, cx| {
                                    cx.stop_propagation();
                                    on_pin(repo_id, next_pinned, window, cx);
                                }),
                        )
                        .child(
                            icon_button(
                                ("recent-reveal", ix),
                                IconName::FolderOpen,
                                i18n.t("welcome.action.reveal").to_owned(),
                            )
                            .on_click(move |_, _window, cx| {
                                cx.stop_propagation();
                                cx.reveal_path(&reveal_path);
                            }),
                        )
                        .child(
                            icon_button(
                                ("recent-remove", ix),
                                IconName::X,
                                i18n.t("welcome.action.remove").to_owned(),
                            )
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                on_remove(repo_id, window, cx);
                            }),
                        ),
                );

            list = list.child(row);
        }

        recent_section = recent_section.child(list);
    }

    card = card.child(recent_section);

    v_flex()
        .id("welcome-drop-surface")
        .size_full()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .bg(to_hsla(theme.colors.bg_card))
        .on_drop(move |paths: &ExternalPaths, window, cx| {
            for p in paths.paths() {
                on_drop_path(p.clone(), window, cx);
            }
        })
        .child(card)
}
