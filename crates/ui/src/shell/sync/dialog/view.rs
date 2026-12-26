use super::*;
use crate::widgets::{segment, segments};
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    Disableable as _,
    checkbox::Checkbox,
    menu::{DropdownMenu as _, PopupMenuItem},
    select::Select,
};

fn labeled(label: String, control: impl IntoElement, theme: &Theme) -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(5.))
        .child(metadata(theme).child(label))
        .child(control)
}

impl Form {
    fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.error = None;
        cx.notify();
    }

    fn more(&self, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let i = AppState::global(cx).i18n.clone();
        button("sync-more")
            .ghost()
            .dropdown_caret(true)
            .label(i.t("sync.more").to_owned())
            .dropdown_menu(move |menu, _, _| {
                let item = |key, action| {
                    let owner = owner.clone();
                    PopupMenuItem::new(i.t(key).to_owned()).on_click(move |_, w, cx| {
                        let _ = owner.update(cx, |form, cx| form.submit(action, w, cx));
                    })
                };
                menu.item(item("sync.tags", Action::Tags))
                    .separator()
                    .item(item("sync.force", Action::Force).danger())
                    .item(item("sync.delete", Action::Delete).danger())
            })
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        let app = AppState::global(cx);
        let t = &app.active_theme;
        let text = |key| app.i18n.t(key).to_owned();
        let (id, label, action, disabled) = match self.page {
            Page::Fetch => (
                "fetch",
                if self.all {
                    "sync.fetch_all"
                } else {
                    "sync.fetch"
                },
                Action::Fetch,
                false,
            ),
            Page::Pull => (
                "pull",
                "sync.pull_review",
                Action::Pull,
                head(&self.refs).is_none() || self.pull_from.read(cx).value().trim().is_empty(),
            ),
            Page::Push => (
                "push",
                if self.track {
                    "sync.publish"
                } else {
                    "sync.push_review"
                },
                Action::Push,
                self.local.read(cx).selected_value().is_none()
                    || self.push_to.read(cx).value().trim().is_empty(),
            ),
            Page::Remotes => (
                "remote-url",
                "sync.change_url",
                Action::SetUrl,
                self.replacement_url.read(cx).value().trim().is_empty(),
            ),
            Page::AddRemote => (
                "remote-add",
                "sync.add",
                Action::Add,
                self.new_name.read(cx).value().trim().is_empty()
                    || self.new_url.read(cx).value().trim().is_empty(),
            ),
        };
        let mut row = h_flex()
            .gap(px(8.))
            .border_t_1()
            .border_color(to_hsla(t.colors.border_default))
            .pt(px(14.));
        match self.page {
            Page::Push => row = row.child(self.more(cx)),
            Page::Remotes => {
                row = row.child(
                    button("remote-remove")
                        .ghost()
                        .text_color(to_hsla(t.colors.status_danger))
                        .label(text("sync.remove"))
                        .on_click(cx.listener(|form, _, w, cx| form.submit(Action::Remove, w, cx))),
                )
            }
            _ => (),
        }
        row.child(div().flex_1())
            .child(
                button("sync-cancel")
                    .label(text("composer.cancel"))
                    .on_click(|_, w, cx| w.close_dialog(cx)),
            )
            .child(
                button(id)
                    .primary()
                    .min_w(px(85.))
                    .label(text(label))
                    .disabled(disabled)
                    .on_click(cx.listener(move |form, _, w, cx| form.submit(action, w, cx))),
            )
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = AppState::global(cx);
        let t = &app.active_theme;
        let text = |key| app.i18n.t(key).to_owned();
        let mut body = v_flex()
            .w_full()
            .gap(px(16.))
            .pt(px(6.))
            .text_size(px(t.typography.body_size));
        let mut fields = v_flex().gap(px(14.));
        let has_remote = self.remote.read(cx).selected_value().is_some();
        if has_remote {
            let mut tabs = segments(t).w_full();
            for (id, key, page, icon) in [
                (
                    "sync-fetch",
                    "sync.fetch",
                    Page::Fetch,
                    IconName::CloudDownload,
                ),
                (
                    "sync-pull",
                    "sync.pull",
                    Page::Pull,
                    IconName::ArrowDownToLine,
                ),
                (
                    "sync-push",
                    "sync.push",
                    Page::Push,
                    IconName::ArrowUpFromLine,
                ),
                (
                    "sync-remotes",
                    "sidebar.section.remotes",
                    Page::Remotes,
                    IconName::Server,
                ),
            ] {
                let active =
                    self.page == page || (self.page == Page::AddRemote && page == Page::Remotes);
                tabs = tabs.child(
                    segment(id, text(key), active, t)
                        .flex_1()
                        .icon(glyph(icon))
                        .on_click(cx.listener(move |form, _, _, cx| form.navigate(page, cx))),
                );
            }
            body = body.child(tabs);
        }
        if self.page == Page::AddRemote {
            fields = fields
                .child(if has_remote {
                    h_flex().child(
                        button("sync-back")
                            .ghost()
                            .icon(glyph(IconName::ChevronLeft))
                            .label(text("sidebar.section.remotes"))
                            .on_click(
                                cx.listener(|form, _, _, cx| form.navigate(Page::Remotes, cx)),
                            ),
                    )
                } else {
                    metadata(t).child(text("sync.empty"))
                })
                .child(labeled(
                    text("sync.name"),
                    Input::new(&self.new_name).accessibility_id("sync-name"),
                    t,
                ));
        } else {
            let mut row = h_flex().items_end().gap(px(10.)).child(labeled(
                text("sync.remote"),
                Select::new(&self.remote)
                    .id("sync-remote")
                    .accessibility_label(text("sync.remote"))
                    .menu_max_h(px(190.))
                    .disabled(self.page == Page::Fetch && self.all),
                t,
            ));
            if self.page == Page::Remotes {
                row = row.child(
                    button("sync-add")
                        .icon(glyph(IconName::Plus))
                        .label(text("sync.add"))
                        .on_click(cx.listener(|form, _, _, cx| form.navigate(Page::AddRemote, cx))),
                );
            }
            fields = fields.child(row);
        }
        let branches = || h_flex().items_end().gap(px(10.));
        let arrow = || {
            div()
                .pb(px(8.))
                .text_color(to_hsla(t.colors.fg_secondary))
                .child(glyph(IconName::ArrowRight))
        };
        let hint = match self.page {
            Page::Fetch => {
                fields = fields
                    .child(
                        Checkbox::new("fetch-all")
                            .small()
                            .label(text("sync.all"))
                            .checked(self.all)
                            .on_change(cx.listener(|form, &value, _, cx| {
                                form.all = value;
                                cx.notify();
                            })),
                    )
                    .child(
                        Checkbox::new("fetch-prune")
                            .small()
                            .label(text("sync.prune"))
                            .checked(self.prune)
                            .on_change(cx.listener(|form, &value, _, cx| {
                                form.prune = value;
                                cx.notify();
                            })),
                    );
                Some(if self.prune {
                    "sync.prune_hint"
                } else {
                    "sync.fetch_hint"
                })
            }
            Page::Pull => {
                let current = head(&self.refs);
                let target = h_flex()
                    .gap(px(6.))
                    .h(px(crate::widgets::CONTROL))
                    .child(glyph(IconName::GitBranch))
                    .child(heading(t).child(
                        current.map_or_else(|| text("sync.no_branch"), |r| r.short_name.clone()),
                    ));
                fields = fields.child(
                    branches()
                        .child(labeled(
                            text("sync.remote_branch"),
                            Input::new(&self.pull_from).accessibility_id("pull-from"),
                            t,
                        ))
                        .child(arrow())
                        .child(labeled(text("sync.current"), target, t)),
                );
                let mut methods = segments(t).w_full();
                for (id, strategy) in [
                    ("pull-merge", PullStrategy::Merge),
                    ("pull-rebase", PullStrategy::Rebase),
                    ("pull-ff", PullStrategy::FfOnly),
                ] {
                    methods = methods.child(
                        segment(
                            id,
                            text(strategy_label(strategy)),
                            self.strategy == strategy,
                            t,
                        )
                        .flex_1()
                        .on_click(cx.listener(move |form, _, _, cx| {
                            form.strategy = strategy;
                            cx.notify();
                        })),
                    );
                }
                fields = fields.child(labeled(text("sync.strategy"), methods, t));
                current.is_none().then_some("sync.need_head")
            }
            Page::Push => {
                fields = fields
                    .child(
                        branches()
                            .child(labeled(
                                text("sync.local"),
                                Select::new(&self.local)
                                    .id("push-from")
                                    .accessibility_label(text("sync.local"))
                                    .menu_max_h(px(190.))
                                    .placeholder(text("sync.choose")),
                                t,
                            ))
                            .child(arrow())
                            .child(labeled(
                                text("sync.remote_branch"),
                                Input::new(&self.push_to).accessibility_id("push-to"),
                                t,
                            )),
                    )
                    .child(
                        Checkbox::new("push-track")
                            .small()
                            .label(text("sync.track"))
                            .checked(self.track)
                            .on_change(cx.listener(|form, &value, _, cx| {
                                form.track = value;
                                cx.notify();
                            })),
                    );
                if let Some(local) = self.local_ref(cx) {
                    let remote = self
                        .remote
                        .read(cx)
                        .selected_value()
                        .map_or("", String::as_str);
                    let branch = self.push_to.read(cx).value();
                    let tip = self.tracking_tip(&format!("{remote}/{}", branch.trim()));
                    let last_seen = tip.map_or_else(|| text("sync.unknown"), |id| id.short_hex());
                    fields = fields.child(metadata(t).child(format!(
                        "{} {}    ·    {} {}",
                        text("sync.local_tip"),
                        local.target.short_hex(),
                        text("sync.remote_tip"),
                        last_seen
                    )));
                    None
                } else {
                    Some("sync.need_local")
                }
            }
            Page::Remotes | Page::AddRemote => {
                let (key, input) = if self.page == Page::Remotes {
                    ("sync.new_url", &self.replacement_url)
                } else {
                    ("sync.url", &self.new_url)
                };
                fields = fields.child(labeled(
                    text(key),
                    div()
                        .id("sync-url")
                        .test_support()
                        .child(Input::new(input).accessibility_id("sync-url")),
                    t,
                ));
                Some("sync.url_hint")
            }
        };
        if let Some(key) = self.error.or(hint) {
            fields = fields.child(
                metadata(t)
                    .when(self.error.is_some(), |e| {
                        e.text_color(to_hsla(t.colors.status_danger))
                    })
                    .child(text(key)),
            );
        }
        body.child(fields.min_h(px(181.))).child(self.footer(cx))
    }
}
