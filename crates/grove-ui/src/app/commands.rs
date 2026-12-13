//! Command registry bridging `grove_core::model::CommandDescriptor` with GPUI `Action`s
//! (`docs/02-architecture.md` §4.5, `FR-SEARCH-01`).

use std::cmp::Reverse;
use std::collections::HashMap;

use gpui_kit::Action;
use grove_core::I18n;
use grove_core::model::{CommandCategory, CommandDescriptor, CommandUsage};
use grove_core::service::command_frecency_bonus;

use crate::keymap::{
    CloseRepositoryTab, CopyCommitSha, FocusArea1, FocusArea2, FocusArea3, FocusArea4, FocusArea5,
    FocusComposer, FocusRefFilter, NextHunk, NextRepositoryTab, OpenRepository, OpenSettings,
    PreviousHunk, PreviousRepositoryTab, RefreshRepository, RevealInFinder, SetDensityComfortable,
    SetDensityCompact, SetThemeDark, SetThemeLight, SetThemeSystem, ShowCommandPalette,
    ShowShortcuts, ShowWelcome, SwitchToChanges, SwitchToHistory, ToggleBottomDock, ToggleDiffMode,
    ToggleFirstParent, ToggleIgnoreWhitespace, ToggleLeftDock, ToggleRemoteRefs, ToggleRightDock,
    ToggleTranslucency, ZoomIn, ZoomOut, ZoomReset,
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
                "repo.terminal",
                "repo.terminal",
                CommandCategory::Repository,
                &["OpenTerminal"],
                || Box::new(crate::keymap::OpenTerminal),
            ),
            cmd(
                "repo.editor",
                "repo.editor",
                CommandCategory::Repository,
                &["OpenEditor"],
                || Box::new(crate::keymap::OpenEditor),
            ),
            cmd(
                "repo.path",
                "repo.path",
                CommandCategory::Repository,
                &["CopyRepoPath"],
                || Box::new(crate::keymap::CopyRepoPath),
            ),
            cmd(
                "repo.ignore",
                "repo.ignore",
                CommandCategory::Repository,
                &["EditIgnore"],
                || Box::new(crate::keymap::EditIgnore),
            ),
            cmd(
                "changes.ignore",
                "changes.ignore",
                CommandCategory::Workspace,
                &["IgnoreSelected"],
                || Box::new(crate::keymap::IgnoreSelected),
            ),
            cmd(
                "changes.toggle_tree",
                "changes.toggle_tree",
                CommandCategory::Workspace,
                &["ToggleFileTree"],
                || Box::new(crate::keymap::ToggleFileTree),
            ),
            cmd(
                "composer.template",
                "composer.template",
                CommandCategory::Workspace,
                &["LoadTemplate"],
                || Box::new(crate::keymap::LoadTemplate),
            ),
            cmd(
                "composer.recent",
                "composer.recent",
                CommandCategory::Workspace,
                &["RecentMessages"],
                || Box::new(crate::keymap::RecentMessages),
            ),
            cmd(
                "changes.stage_files",
                "changes.stage_files",
                CommandCategory::Workspace,
                &["ToggleFileStaging"],
                || Box::new(crate::keymap::ToggleFileStaging),
            ),
            cmd(
                "changes.partial_action",
                "changes.partial_action",
                CommandCategory::Workspace,
                &["TogglePartialStaging"],
                || Box::new(crate::keymap::TogglePartialStaging),
            ),
            cmd(
                "changes.discard_files",
                "changes.discard_files",
                CommandCategory::Workspace,
                &["DiscardFile"],
                || Box::new(crate::keymap::DiscardFile),
            ),
            cmd(
                "changes.discard_lines",
                "changes.discard_lines",
                CommandCategory::Workspace,
                &["DiscardSelection"],
                || Box::new(crate::keymap::DiscardSelection),
            ),
            cmd(
                "changes.undo_commit",
                "changes.undo_commit",
                CommandCategory::Workspace,
                &["UndoLastCommit"],
                || Box::new(crate::keymap::UndoLastCommit),
            ),
            cmd(
                "changes.submit",
                "changes.submit",
                CommandCategory::Workspace,
                &["SubmitCommit"],
                || Box::new(crate::keymap::SubmitCommit),
            ),
            cmd(
                "changes.amend",
                "changes.amend",
                CommandCategory::Workspace,
                &["ToggleAmend"],
                || Box::new(crate::keymap::ToggleAmend),
            ),
            // Repository
            cmd(
                "repo.open",
                "cmd.open_repo",
                CommandCategory::Repository,
                &["open", "repository", "folder", "project", "repo"],
                || Box::new(OpenRepository),
            ),
            cmd(
                "repo.close_tab",
                "cmd.close_repo_tab",
                CommandCategory::Repository,
                &["close", "tab", "repository", "repo"],
                || Box::new(CloseRepositoryTab),
            ),
            cmd(
                "repo.welcome",
                "cmd.show_welcome",
                CommandCategory::Repository,
                &["welcome", "recent", "repositories", "home"],
                || Box::new(ShowWelcome),
            ),
            cmd(
                "repo.next_tab",
                "cmd.next_repo_tab",
                CommandCategory::Repository,
                &["next", "tab", "switch", "repository"],
                || Box::new(NextRepositoryTab),
            ),
            cmd(
                "repo.prev_tab",
                "cmd.prev_repo_tab",
                CommandCategory::Repository,
                &["previous", "tab", "switch", "repository"],
                || Box::new(PreviousRepositoryTab),
            ),
            cmd(
                "repo.refresh",
                "cmd.refresh_repo",
                CommandCategory::Repository,
                &["refresh", "reload", "history", "refs"],
                || Box::new(RefreshRepository),
            ),
            cmd(
                "repo.reveal_in_finder",
                "cmd.reveal_in_finder",
                CommandCategory::Repository,
                &["reveal", "finder", "folder", "explore", "disk"],
                || Box::new(RevealInFinder),
            ),
            // History & Diff navigation
            cmd(
                "history.filter_refs",
                "cmd.focus_ref_filter",
                CommandCategory::Navigation,
                &["filter", "search", "branch", "tag", "refs", "sidebar"],
                || Box::new(FocusRefFilter),
            ),
            cmd(
                "history.toggle_first_parent",
                "cmd.toggle_first_parent",
                CommandCategory::Navigation,
                &["first", "parent", "mainline", "linear", "graph"],
                || Box::new(ToggleFirstParent),
            ),
            cmd(
                "history.toggle_remotes",
                "cmd.toggle_remote_refs",
                CommandCategory::Navigation,
                &["remote", "branches", "origin", "hide", "show", "graph"],
                || Box::new(ToggleRemoteRefs),
            ),
            cmd(
                "history.copy_sha",
                "cmd.copy_commit_sha",
                CommandCategory::Navigation,
                &["copy", "sha", "hash", "oid", "commit", "clipboard"],
                || Box::new(CopyCommitSha),
            ),
            cmd(
                "diff.toggle_mode",
                "cmd.toggle_diff_mode",
                CommandCategory::Navigation,
                &["diff", "split", "side-by-side", "unified", "layout"],
                || Box::new(ToggleDiffMode),
            ),
            cmd(
                "diff.toggle_whitespace",
                "cmd.toggle_ignore_whitespace",
                CommandCategory::Navigation,
                &["diff", "whitespace", "ignore", "spaces", "indent"],
                || Box::new(ToggleIgnoreWhitespace),
            ),
            cmd(
                "diff.next_hunk",
                "cmd.next_hunk",
                CommandCategory::Navigation,
                &["next", "hunk", "change", "diff", "jump"],
                || Box::new(NextHunk),
            ),
            cmd(
                "diff.prev_hunk",
                "cmd.prev_hunk",
                CommandCategory::Navigation,
                &["previous", "hunk", "change", "diff", "jump"],
                || Box::new(PreviousHunk),
            ),
            // Workspace & layout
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
                "workspace.composer",
                "cmd.focus_composer",
                CommandCategory::Workspace,
                &["changes", "compose", "message", "commit"],
                || Box::new(FocusComposer),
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
            // Appearance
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
            // Help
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
        self.search_with_frecency(query, i18n, &[], 0)
    }

    /// Fuzzy-search registered commands boosted by persisted frecency (`FR-SEARCH-01`).
    pub fn search_with_frecency(
        &self,
        query: &str,
        i18n: &I18n,
        usage: &[CommandUsage],
        now_ms: i64,
    ) -> Vec<FuzzyMatch> {
        let candidates: Vec<(&str, &[&str])> = self
            .commands
            .iter()
            .map(|c| (i18n.t(c.descriptor.title_key), c.descriptor.keywords))
            .collect();
        let mut matches = fuzzy_filter_candidates(query, candidates);
        if usage.is_empty() {
            return matches;
        }

        let bonus_by_id: HashMap<&str, u32> = usage
            .iter()
            .map(|u| (u.command_id.as_str(), command_frecency_bonus(u, now_ms)))
            .collect();

        for m in &mut matches {
            let id = self.commands[m.index].descriptor.id;
            if let Some(&bonus) = bonus_by_id.get(id) {
                m.score = m.score.saturating_add(bonus);
            }
        }
        matches.sort_by_key(|m| (Reverse(m.score), m.index));
        matches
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

    #[test]
    fn frecency_boosts_frequently_used_command() {
        let reg = CommandRegistry::new();
        let i18n = I18n::default();
        let now_ms = 1_700_000_000_000;
        let usage = vec![CommandUsage {
            command_id: "appearance.zoom_reset".to_string(),
            use_count: 16,
            last_used_at: now_ms - 5_000,
        }];
        let results = reg.search_with_frecency("zoom", &i18n, &usage, now_ms);
        assert!(!results.is_empty());
        let top = &reg.commands()[results[0].index];
        assert_eq!(top.descriptor.id, "appearance.zoom_reset");
    }
}
