//! Command registry bridging `grove_core::model::CommandDescriptor` with GPUI `Action`s
//! (`docs/02-architecture.md` §4.5, `FR-SEARCH-01`).

use gpui_kit::Action;
use grove_core::I18n;
use grove_core::model::{CommandCategory, CommandDescriptor};

use crate::keymap::{
    FocusArea1, FocusArea2, FocusArea3, FocusArea4, FocusArea5, OpenSettings,
    SetDensityComfortable, SetDensityCompact, SetThemeDark, SetThemeLight, SetThemeSystem,
    ShowCommandPalette, ShowShortcuts, SwitchToChanges, SwitchToHistory, ToggleBottomDock,
    ToggleLeftDock, ToggleRightDock, ToggleTranslucency, ZoomIn, ZoomOut, ZoomReset,
};
use crate::util::fuzzy::{FuzzyMatch, fuzzy_filter_candidates};

/// A registered UI command pairing static metadata with an action factory.
pub struct RegisteredCommand {
    pub descriptor: CommandDescriptor,
    make_action: fn() -> Box<dyn Action>,
}

impl RegisteredCommand {
    pub fn instantiate_action(&self) -> Box<dyn Action> {
        (self.make_action)()
    }
}

/// Registry of all user-invocable commands shown in the Command Palette.
pub struct CommandRegistry {
    commands: Vec<RegisteredCommand>,
}

impl Default for CommandRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandRegistry {
    pub fn new() -> Self {
        let commands = vec![
            cmd(
                "workspace.history",
                "cmd.switch_history",
                CommandCategory::Workspace,
                &["history", "graph", "log", "commits"],
                || Box::new(SwitchToHistory),
            ),
            cmd(
                "workspace.changes",
                "cmd.switch_changes",
                CommandCategory::Workspace,
                &["changes", "stage", "commit", "status"],
                || Box::new(SwitchToChanges),
            ),
            cmd(
                "focus.area1",
                "cmd.focus_area_1",
                CommandCategory::Workspace,
                &["sidebar", "branches", "panel", "1"],
                || Box::new(FocusArea1),
            ),
            cmd(
                "focus.area2",
                "cmd.focus_area_2",
                CommandCategory::Workspace,
                &["graph", "files", "main", "2"],
                || Box::new(FocusArea2),
            ),
            cmd(
                "focus.area3",
                "cmd.focus_area_3",
                CommandCategory::Workspace,
                &["inspector", "composer", "right", "3"],
                || Box::new(FocusArea3),
            ),
            cmd(
                "focus.area4",
                "cmd.focus_area_4",
                CommandCategory::Workspace,
                &["diff", "bottom", "4"],
                || Box::new(FocusArea4),
            ),
            cmd(
                "focus.area5",
                "cmd.focus_area_5",
                CommandCategory::Workspace,
                &["git", "output", "commands", "log", "5"],
                || Box::new(FocusArea5),
            ),
            cmd(
                "dock.toggle_left",
                "cmd.toggle_left_dock",
                CommandCategory::Workspace,
                &["sidebar", "collapse", "expand", "dock"],
                || Box::new(ToggleLeftDock),
            ),
            cmd(
                "dock.toggle_right",
                "cmd.toggle_right_dock",
                CommandCategory::Workspace,
                &["inspector", "collapse", "expand", "dock"],
                || Box::new(ToggleRightDock),
            ),
            cmd(
                "dock.toggle_bottom",
                "cmd.toggle_bottom_dock",
                CommandCategory::Workspace,
                &["diff", "output", "collapse", "expand", "dock"],
                || Box::new(ToggleBottomDock),
            ),
            cmd(
                "appearance.mode_system",
                "cmd.theme_system",
                CommandCategory::Appearance,
                &["theme", "system", "auto", "appearance"],
                || Box::new(SetThemeSystem),
            ),
            cmd(
                "appearance.mode_light",
                "cmd.theme_light",
                CommandCategory::Appearance,
                &["theme", "light", "day", "appearance"],
                || Box::new(SetThemeLight),
            ),
            cmd(
                "appearance.mode_dark",
                "cmd.theme_dark",
                CommandCategory::Appearance,
                &["theme", "dark", "night", "appearance"],
                || Box::new(SetThemeDark),
            ),
            cmd(
                "appearance.density_comfortable",
                "cmd.density_comfortable",
                CommandCategory::Appearance,
                &["density", "spacing", "comfortable"],
                || Box::new(SetDensityComfortable),
            ),
            cmd(
                "appearance.density_compact",
                "cmd.density_compact",
                CommandCategory::Appearance,
                &["density", "spacing", "compact"],
                || Box::new(SetDensityCompact),
            ),
            cmd(
                "appearance.toggle_translucency",
                "cmd.toggle_translucency",
                CommandCategory::Appearance,
                &["blur", "vibrancy", "translucent", "opaque"],
                || Box::new(ToggleTranslucency),
            ),
            cmd(
                "appearance.zoom_in",
                "cmd.zoom_in",
                CommandCategory::Appearance,
                &["zoom", "scale", "font", "larger"],
                || Box::new(ZoomIn),
            ),
            cmd(
                "appearance.zoom_out",
                "cmd.zoom_out",
                CommandCategory::Appearance,
                &["zoom", "scale", "font", "smaller"],
                || Box::new(ZoomOut),
            ),
            cmd(
                "appearance.zoom_reset",
                "cmd.zoom_reset",
                CommandCategory::Appearance,
                &["zoom", "scale", "default", "100%"],
                || Box::new(ZoomReset),
            ),
            cmd(
                "help.settings",
                "cmd.open_settings",
                CommandCategory::Help,
                &["preferences", "settings", "config", "appearance"],
                || Box::new(OpenSettings),
            ),
            cmd(
                "help.shortcuts",
                "cmd.show_shortcuts",
                CommandCategory::Help,
                &["keyboard", "shortcuts", "keymap", "bindings", "help"],
                || Box::new(ShowShortcuts),
            ),
            cmd(
                "help.command_palette",
                "cmd.show_command_palette",
                CommandCategory::Help,
                &["palette", "commands", "search"],
                || Box::new(ShowCommandPalette),
            ),
        ];

        Self { commands }
    }

    pub fn commands(&self) -> &[RegisteredCommand] {
        &self.commands
    }

    /// Fuzzy-search registered commands using localized titles and keywords.
    pub fn search(&self, query: &str, i18n: &I18n) -> Vec<FuzzyMatch> {
        let candidates: Vec<(&str, &[&str])> = self
            .commands
            .iter()
            .map(|c| (i18n.t(c.descriptor.title_key), c.descriptor.keywords))
            .collect();
        fuzzy_filter_candidates(query, candidates)
    }
}

fn cmd(
    id: &'static str,
    title_key: &'static str,
    category: CommandCategory,
    keywords: &'static [&'static str],
    make_action: fn() -> Box<dyn Action>,
) -> RegisteredCommand {
    RegisteredCommand {
        descriptor: CommandDescriptor {
            id,
            title_key,
            category,
            keywords,
        },
        make_action,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_registered_command_titles_exist_in_i18n_catalog() {
        let reg = CommandRegistry::new();
        let i18n = I18n::default();
        for entry in reg.commands() {
            assert!(
                i18n.contains_key(entry.descriptor.title_key),
                "missing i18n key `{}` for command `{}`",
                entry.descriptor.title_key,
                entry.descriptor.id
            );
        }
    }

    #[test]
    fn fuzzy_search_finds_dark_theme_command() {
        let reg = CommandRegistry::new();
        let i18n = I18n::default();
        let results = reg.search("dark", &i18n);
        assert!(!results.is_empty());
        let top = &reg.commands()[results[0].index];
        assert_eq!(top.descriptor.id, "appearance.mode_dark");
    }
}
