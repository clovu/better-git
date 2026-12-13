//! Command Palette dialog powered by `gpui-kit`'s `Command` widget, `nucleo`
//! fuzzy matching, and persisted frecency ranking (`docs/03-ui-design.md` §3.10, `FR-SEARCH-01`).

use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div, px,
};
use grove_core::model::CommandCategory;

use crate::app::AppState;
use crate::app::state::unix_millis_now;
use crate::theme::to_hsla;

/// Stateful entity hosting the fuzzy-filtered command palette inside a `Dialog`.
pub struct CommandPaletteView {
    command_state: Entity<CommandState>,
    query: String,
}

impl CommandPaletteView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let command_state = cx.new(|cx| CommandState::new(window, cx));
        Self {
            command_state,
            query: String::new(),
        }
    }
}

impl Render for CommandPaletteView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = AppState::global(cx);
        let i18n = state.i18n.clone();
        let theme = state.active_theme.clone();
        let registry = state.commands.clone();
        let usage = state.command_usage.clone();
        let now_ms = unix_millis_now();

        let matches = registry.search_with_frecency(&self.query, &i18n, &usage, now_ms);
        let placeholder = SharedString::from(i18n.t("palette.placeholder").to_string());
        let empty_label = SharedString::from(i18n.t("palette.empty").to_string());

        let view_entity = cx.weak_entity();

        let mut command = Command::new(&self.command_state)
            .placeholder(placeholder)
            .filterable(false)
            .bordered(false)
            .max_h(px(380.0))
            .empty(move |_, _, _| {
                div()
                    .py(px(16.0))
                    .text_size(px(theme.typography.secondary_size))
                    .text_color(to_hsla(theme.colors.fg_secondary))
                    .child(empty_label.clone())
            })
            .on_query(move |q, _window, cx| {
                let next = q.to_string();
                let _ = view_entity.update(cx, |this, cx| {
                    if this.query != next {
                        this.query = next;
                        cx.notify();
                    }
                });
            })
            .on_confirm(|_path, window, cx| {
                window.close_dialog(cx);
            })
            .on_cancel(|window, cx| {
                window.close_dialog(cx);
            });

        if self.query.trim().is_empty() {
            for category in [
                CommandCategory::Repository,
                CommandCategory::Navigation,
                CommandCategory::Workspace,
                CommandCategory::Appearance,
                CommandCategory::Help,
            ] {
                let heading = SharedString::from(i18n.t(category.title_key()).to_string());
                let mut group = CommandGroup::new().label(heading);
                for m in matches
                    .iter()
                    .filter(|m| registry.commands()[m.index].descriptor.category == category)
                {
                    let entry = &registry.commands()[m.index];
                    let label = SharedString::from(i18n.t(entry.descriptor.title_key).to_string());
                    group = group.item(
                        CommandItem::new()
                            .label(label)
                            .action(entry.instantiate_action()),
                    );
                }
                command = command.group(group);
            }
        } else {
            for m in matches {
                let entry = &registry.commands()[m.index];
                let label = SharedString::from(i18n.t(entry.descriptor.title_key).to_string());
                command = command.item(
                    CommandItem::new()
                        .label(label)
                        .action(entry.instantiate_action()),
                );
            }
        }

        v_flex().w_full().child(command)
    }
}

/// Open the Command Palette (`⌘⇧P` / `:`) as a modal overlay dialog.
pub fn open_command_palette(window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| CommandPaletteView::new(window, cx));
    window.open_dialog(cx, move |dialog: Dialog, _window, _cx| {
        dialog.w(px(640.0)).child(view.clone())
    });
}
