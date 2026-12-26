//! GPUI action declarations, default key bindings, and user `keymap.json` support
//! (`docs/03-ui-design.md` §6).

use gpui_kit::{App, KeyBinding};
use serde::{Deserialize, Serialize};

gpui_kit::actions!(
    better_git,
    [
        QuickOpen,
        ShowCommandPalette,
        ShowShortcuts,
        OpenSettings,
        OpenRepository,
        CloseRepositoryTab,
        ShowWelcome,
        NextRepositoryTab,
        PreviousRepositoryTab,
        RevealInFinder,
        OpenTerminal,
        OpenEditor,
        CopyRepoPath,
        EditIgnore,
        IgnoreSelected,
        ToggleFileTree,
        LoadTemplate,
        RecentMessages,
        RefreshRepository,
        FocusRefFilter,
        ToggleFirstParent,
        ToggleRemoteRefs,
        CopyCommitSha,
        SelectNextItem,
        SelectPreviousItem,
        SelectFirstItem,
        SelectLastItem,
        ActivateSelectedItem,
        ToggleDiffMode,
        ToggleFileStaging,
        TogglePartialStaging,
        DiscardFile,
        DiscardSelection,
        UndoLastCommit,
        FocusComposer,
        SubmitCommit,
        ToggleAmend,
        ToggleIgnoreWhitespace,
        NextHunk,
        PreviousHunk,
        SwitchToHistory,
        SwitchToChanges,
        FocusArea1,
        FocusArea2,
        FocusArea3,
        FocusArea4,
        FocusArea5,
        FocusNextArea,
        FocusPreviousArea,
        ToggleLeftDock,
        ToggleRightDock,
        ToggleBottomDock,
        SetThemeSystem,
        SetThemeLight,
        SetThemeDark,
        SetDensityComfortable,
        SetDensityCompact,
        ToggleTranslucency,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        Quit,
    ]
);

/// Static description of a default shortcut shown in the `?` cheat sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutEntry {
    pub group_key: &'static str,
    pub keys_display: &'static str,
    pub label_key: &'static str,
    pub keystroke: &'static str,
    pub context: Option<&'static str>,
}

/// Serialized format of `~/Library/Application Support/Better Git/keymap.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KeymapFile {
    #[serde(default)]
    pub bindings: Vec<KeymapBindingEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapBindingEntry {
    pub key: String,
    pub action: Option<String>,
    #[serde(default)]
    pub context: Option<String>,
}

/// Built-in default shortcuts displayed in the `?` cheat sheet.
pub const DEFAULT_SHORTCUTS: &[ShortcutEntry] = &[
    ShortcutEntry {
        group_key: "shortcuts.group.global",
        keys_display: "⌘⇧P",
        label_key: "cmd.show_command_palette",
        keystroke: "cmd-shift-p",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.global",
        keys_display: "?",
        label_key: "cmd.show_shortcuts",
        keystroke: "?",
        context: Some("BetterGitShell && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.global",
        keys_display: "⌘,",
        label_key: "cmd.open_settings",
        keystroke: "cmd-,",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.global",
        keys_display: "⌘L",
        label_key: "cmd.switch_history",
        keystroke: "cmd-l",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.global",
        keys_display: "⌘K",
        label_key: "cmd.focus_composer",
        keystroke: "cmd-k",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.global",
        keys_display: "⌘+ / ⌘- / ⌘0",
        label_key: "cmd.zoom_in",
        keystroke: "cmd-=",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.repository",
        keys_display: "⌘O",
        label_key: "cmd.open_repo",
        keystroke: "cmd-o",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.repository",
        keys_display: "⌘W",
        label_key: "cmd.close_repo_tab",
        keystroke: "cmd-w",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.repository",
        keys_display: "⌘⇧] / ⌘⇧[",
        label_key: "cmd.next_repo_tab",
        keystroke: "cmd-shift-]",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.repository",
        keys_display: "⌘R",
        label_key: "cmd.refresh_repo",
        keystroke: "cmd-r",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.repository",
        keys_display: "⌥⌘R",
        label_key: "cmd.reveal_in_finder",
        keystroke: "alt-cmd-r",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.focus",
        keys_display: "1",
        label_key: "cmd.focus_area_1",
        keystroke: "1",
        context: Some("BetterGitShell && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.focus",
        keys_display: "2",
        label_key: "cmd.focus_area_2",
        keystroke: "2",
        context: Some("BetterGitShell && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.focus",
        keys_display: "3",
        label_key: "cmd.focus_area_3",
        keystroke: "3",
        context: Some("BetterGitShell && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.focus",
        keys_display: "4",
        label_key: "cmd.focus_area_4",
        keystroke: "4",
        context: Some("BetterGitShell && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.focus",
        keys_display: "5",
        label_key: "cmd.focus_area_5",
        keystroke: "5",
        context: Some("BetterGitShell && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.navigation",
        keys_display: "⌥⌘1",
        label_key: "cmd.toggle_left_dock",
        keystroke: "alt-cmd-1",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.navigation",
        keys_display: "⌥⌘3",
        label_key: "cmd.toggle_right_dock",
        keystroke: "alt-cmd-3",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.navigation",
        keys_display: "⌥⌘4",
        label_key: "cmd.toggle_bottom_dock",
        keystroke: "alt-cmd-4",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.navigation",
        keys_display: "/",
        label_key: "cmd.focus_ref_filter",
        keystroke: "/",
        context: Some("BetterGitShell && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.changes",
        keys_display: "C",
        label_key: "cmd.focus_composer",
        keystroke: "c",
        context: Some("ChangesWorkspace && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.changes",
        keys_display: "⌘⏎",
        label_key: "composer.commit",
        keystroke: "cmd-enter",
        context: Some("ChangesWorkspace || (ChangesWorkspace > Input)"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.changes",
        keys_display: "⌘⇧A",
        label_key: "composer.amend",
        keystroke: "cmd-shift-a",
        context: Some("ChangesWorkspace || (ChangesWorkspace > Input)"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.changes",
        keys_display: "Space",
        label_key: "changes.toggle_stage",
        keystroke: "space",
        context: Some("ChangesList && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.changes",
        keys_display: "Space",
        label_key: "changes.partial",
        keystroke: "space",
        context: Some("ChangesDiff && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.changes",
        keys_display: "⌫",
        label_key: "discard.shortcut",
        keystroke: "backspace",
        context: Some("(ChangesList || ChangesDiff) && !Input"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.diff",
        keys_display: "⌘⇧C",
        label_key: "cmd.copy_commit_sha",
        keystroke: "cmd-shift-c",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.diff",
        keys_display: "⌘D",
        label_key: "cmd.toggle_diff_mode",
        keystroke: "cmd-d",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.diff",
        keys_display: "⌥⌘W",
        label_key: "cmd.toggle_ignore_whitespace",
        keystroke: "alt-cmd-w",
        context: None,
    },
    ShortcutEntry {
        group_key: "shortcuts.group.diff",
        keys_display: "F7 / ⇧F7",
        label_key: "cmd.next_hunk",
        keystroke: "f7",
        context: None,
    },
];

/// Register Better Git's default key bindings on `App`.
pub fn bind_default_keys(cx: &mut App) {
    cx.bind_keys(default_bindings());
}

fn default_bindings() -> impl IntoIterator<Item = KeyBinding> {
    [
        KeyBinding::new("cmd-p", QuickOpen, None),
        KeyBinding::new("cmd-shift-p", ShowCommandPalette, None),
        KeyBinding::new(":", ShowCommandPalette, Some("BetterGitShell && !Input")),
        KeyBinding::new("?", ShowShortcuts, Some("BetterGitShell && !Input")),
        KeyBinding::new("shift-/", ShowShortcuts, Some("BetterGitShell && !Input")),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-o", OpenRepository, None),
        KeyBinding::new("cmd-w", CloseRepositoryTab, None),
        KeyBinding::new("cmd-shift-o", ShowWelcome, None),
        KeyBinding::new("ctrl-tab", NextRepositoryTab, None),
        KeyBinding::new("cmd-shift-]", NextRepositoryTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousRepositoryTab, None),
        KeyBinding::new("cmd-shift-[", PreviousRepositoryTab, None),
        KeyBinding::new("cmd-r", RefreshRepository, None),
        KeyBinding::new("alt-cmd-r", RevealInFinder, None),
        KeyBinding::new("/", FocusRefFilter, Some("BetterGitShell && !Input")),
        KeyBinding::new("alt-cmd-f", ToggleFirstParent, None),
        KeyBinding::new("alt-cmd-b", ToggleRemoteRefs, None),
        KeyBinding::new("cmd-shift-c", CopyCommitSha, None),
        KeyBinding::new(
            "j",
            SelectNextItem,
            Some("BetterGitShell && !Input && !Diff"),
        ),
        KeyBinding::new(
            "down",
            SelectNextItem,
            Some("BetterGitShell && !Input && !Diff"),
        ),
        KeyBinding::new(
            "k",
            SelectPreviousItem,
            Some("BetterGitShell && !Input && !Diff"),
        ),
        KeyBinding::new(
            "up",
            SelectPreviousItem,
            Some("BetterGitShell && !Input && !Diff"),
        ),
        KeyBinding::new(
            "g",
            SelectFirstItem,
            Some("BetterGitShell && !Input && !Diff"),
        ),
        KeyBinding::new(
            "home",
            SelectFirstItem,
            Some("BetterGitShell && !Input && !Diff"),
        ),
        KeyBinding::new(
            "shift-g",
            SelectLastItem,
            Some("BetterGitShell && !Input && !Diff"),
        ),
        KeyBinding::new(
            "end",
            SelectLastItem,
            Some("BetterGitShell && !Input && !Diff"),
        ),
        KeyBinding::new(
            "enter",
            ActivateSelectedItem,
            Some("BetterGitShell && !Input && !Diff"),
        ),
        KeyBinding::new("backspace", DiscardSelection, Some("ChangesDiff && !Input")),
        KeyBinding::new("backspace", DiscardFile, Some("ChangesList && !Input")),
        KeyBinding::new("space", TogglePartialStaging, Some("ChangesDiff && !Input")),
        KeyBinding::new("space", ToggleFileStaging, Some("ChangesList && !Input")),
        KeyBinding::new("cmd-d", ToggleDiffMode, None),
        KeyBinding::new("alt-cmd-w", ToggleIgnoreWhitespace, None),
        KeyBinding::new("f7", NextHunk, None),
        KeyBinding::new("alt-down", NextHunk, None),
        KeyBinding::new("shift-f7", PreviousHunk, None),
        KeyBinding::new("alt-up", PreviousHunk, None),
        KeyBinding::new("cmd-l", SwitchToHistory, None),
        KeyBinding::new("cmd-k", FocusComposer, None),
        KeyBinding::new("c", FocusComposer, Some("ChangesWorkspace && !Input")),
        KeyBinding::new(
            "cmd-enter",
            SubmitCommit,
            Some("ChangesWorkspace || (ChangesWorkspace > Input)"),
        ),
        KeyBinding::new(
            "cmd-shift-a",
            ToggleAmend,
            Some("ChangesWorkspace || (ChangesWorkspace > Input)"),
        ),
        KeyBinding::new("1", FocusArea1, Some("BetterGitShell && !Input")),
        KeyBinding::new("2", FocusArea2, Some("BetterGitShell && !Input")),
        KeyBinding::new("3", FocusArea3, Some("BetterGitShell && !Input")),
        KeyBinding::new("4", FocusArea4, Some("BetterGitShell && !Input")),
        KeyBinding::new("5", FocusArea5, Some("BetterGitShell && !Input")),
        KeyBinding::new("tab", FocusNextArea, Some("BetterGitShell && !Input")),
        KeyBinding::new(
            "shift-tab",
            FocusPreviousArea,
            Some("BetterGitShell && !Input"),
        ),
        KeyBinding::new("alt-cmd-1", ToggleLeftDock, None),
        KeyBinding::new("alt-cmd-3", ToggleRightDock, None),
        KeyBinding::new("alt-cmd-4", ToggleBottomDock, None),
        KeyBinding::new("alt-cmd-5", ToggleBottomDock, None),
        KeyBinding::new("cmd-=", ZoomIn, None),
        KeyBinding::new("cmd-+", ZoomIn, None),
        KeyBinding::new("cmd--", ZoomOut, None),
        KeyBinding::new("cmd-0", ZoomReset, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]
}

/// Load every entry before installing any overrides. Invalid user files never
/// leave the application with a partially disabled keymap.
pub fn bind_user_keys(path: &std::path::Path, cx: &mut App) -> Result<(), String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    let file = parse_keymap_json(&raw).map_err(|e| e.to_string())?;
    let mut keys = Vec::new();
    for entry in file.bindings {
        let predicate = entry.predicate()?;
        let action = match entry.action.as_deref() {
            None => Box::new(gpui_kit::NoAction {}) as Box<dyn gpui_kit::Action>,
            Some("better_git::ToggleStage" | "grove::ToggleStage") => Box::new(ToggleFileStaging),
            Some(name) => {
                let action_name = match name.strip_prefix("grove::") {
                    Some(action) => std::borrow::Cow::Owned(format!("better_git::{action}")),
                    None => std::borrow::Cow::Borrowed(name),
                };
                cx.build_action(&action_name, None)
                    .map_err(|e| format!("{name}: {e}"))?
            }
        };
        keys.push(
            KeyBinding::load(
                &entry.key,
                action,
                predicate.map(std::rc::Rc::new),
                false,
                None,
                cx,
            )
            .map_err(|e| format!("{}: {e}", entry.key))?,
        );
    }
    cx.bind_keys(keys);
    Ok(())
}
impl KeymapBindingEntry {
    fn predicate(&self) -> Result<Option<gpui_kit::KeyBindingContextPredicate>, String> {
        if self.key.trim().is_empty() {
            return Err("Empty shortcut".into());
        }
        self.context
            .as_ref()
            .map(|c| {
                let context = c
                    .replace("TextInput", "Input")
                    .replace("GroveShell", "BetterGitShell")
                    .replace("GrovePanel", "BetterGitPanel");
                gpui_kit::KeyBindingContextPredicate::parse(&context)
                    .map_err(|e| format!("{c}: {e}"))
            })
            .transpose()
    }
}

/// Parse an optional user `keymap.json` string.
pub fn parse_keymap_json(raw: &str) -> Result<KeymapFile, serde_json::Error> {
    serde_json::from_str(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composer_shortcuts_respect_focus_and_input_precedence() {
        use gpui_kit::{KeyContext, Keymap, Keystroke};
        // The toolkit registers a secondary Enter action before Better Git's bindings.
        let mut keymap = Keymap::new(vec![KeyBinding::new(
            "cmd-enter",
            ActivateSelectedItem,
            Some("Input"),
        )]);
        keymap.add_bindings(default_bindings());
        let shell = KeyContext::parse("BetterGitShell").unwrap();
        let list = KeyContext::parse("ChangesList ChangesWorkspace").unwrap();
        let pane = KeyContext::parse("ChangesWorkspace").unwrap();
        let input = KeyContext::parse("Input").unwrap();
        let resolve = |key: &'static str, contexts: &[KeyContext]| {
            keymap
                .bindings_for_input(&[Keystroke::parse(key).unwrap()], contexts)
                .0
                .first()
                .map(|b| b.action().as_any().type_id())
        };
        let editing = [shell.clone(), pane, input];
        for key in ["c", "1", "2", "space", "backspace", "j", "/"] {
            assert_eq!(resolve(key, &editing), None, "{key} should go to the input");
        }
        assert_eq!(
            resolve("cmd-enter", &editing),
            Some(std::any::TypeId::of::<SubmitCommit>())
        );
        assert_eq!(
            resolve("cmd-shift-a", &editing),
            Some(std::any::TypeId::of::<ToggleAmend>())
        );
        assert_eq!(resolve("cmd-enter", std::slice::from_ref(&shell)), None);
        let diff = KeyContext::parse("Diff").unwrap();
        let panel = KeyContext::parse("ChangesDiff ChangesWorkspace").unwrap();
        assert_eq!(
            resolve("backspace", &[shell.clone(), panel.clone(), diff.clone()]),
            Some(std::any::TypeId::of::<DiscardSelection>())
        );
        assert_eq!(resolve("backspace", &[shell.clone(), diff.clone()]), None);
        assert_eq!(
            resolve("backspace", &[shell.clone(), list.clone()]),
            Some(std::any::TypeId::of::<DiscardFile>())
        );
        assert_eq!(
            resolve("space", &[shell.clone(), panel, diff.clone()]),
            Some(std::any::TypeId::of::<TogglePartialStaging>())
        );
        assert_eq!(resolve("space", &[shell.clone(), diff]), None);
        let files = [shell, list];
        assert_eq!(
            resolve("c", &files),
            Some(std::any::TypeId::of::<FocusComposer>())
        );
        assert_eq!(
            resolve("space", &files),
            Some(std::any::TypeId::of::<ToggleFileStaging>())
        );
    }

    #[gpui_kit::test]
    fn keymap_is_atomic_and_later_entries_win(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::Keystroke;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keymap.json");
        cx.update(|cx|{
            bind_default_keys(cx);
            let map=cx.key_bindings();
            let n=map.borrow().bindings().len();
            std::fs::write(&path,r#"{"bindings":[{"key":"cmd-k","action":null},{"key":"cmd-t","action":"better_git::Missing"}]}"#).unwrap();
            assert!(bind_user_keys(&path,cx).is_err());assert_eq!(map.borrow().bindings().len(),n);
            std::fs::write(&path, r#"{
                "bindings": [
                    {"key":"cmd-k","action":null},
                    {"key":"ctrl-g t","action":"better_git::OpenTerminal","context":"BetterGitShell"},
                    {"key":"ctrl-g t","action":"grove::OpenEditor","context":"GroveShell"}
                ]
            }"#).unwrap();
            bind_user_keys(&path,cx).unwrap();
            assert!(map.borrow().bindings_for_input(&[Keystroke::parse("cmd-k").unwrap()],&[]).0.is_empty());
            let shell = gpui_kit::KeyContext::parse("BetterGitShell").unwrap();
            assert!(map.borrow().bindings_for_input(&[Keystroke::parse("ctrl-g").unwrap(),Keystroke::parse("t").unwrap()],&[shell]).0[0].action().as_any().is::<OpenEditor>());
        });
    }

    #[test]
    fn parses_keymap_json_with_unbind_entry() {
        let sample = r#"{
            "bindings": [
                { "key": "cmd-shift-p", "action": "better_git::ShowCommandPalette" },
                { "key": "cmd-k", "action": null, "context": "BetterGitShell" }
            ]
        }"#;
        let parsed = parse_keymap_json(sample).expect("valid keymap json");
        assert_eq!(parsed.bindings.len(), 2);
        assert_eq!(parsed.bindings[1].action, None);
    }
}
