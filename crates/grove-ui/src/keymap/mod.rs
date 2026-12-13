//! GPUI action declarations, default key bindings, and user `keymap.json` support
//! (`docs/03-ui-design.md` §6).

use gpui_kit::{App, KeyBinding};
use serde::{Deserialize, Serialize};

gpui_kit::actions!(
    grove,
    [
        ShowCommandPalette,
        ShowShortcuts,
        OpenSettings,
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

/// Serialized format of `~/Library/Application Support/Grove/keymap.json`.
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
        context: Some("GroveShell && !TextInput"),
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
        label_key: "cmd.switch_changes",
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
        group_key: "shortcuts.group.focus",
        keys_display: "1",
        label_key: "cmd.focus_area_1",
        keystroke: "1",
        context: Some("GroveShell && !TextInput"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.focus",
        keys_display: "2",
        label_key: "cmd.focus_area_2",
        keystroke: "2",
        context: Some("GroveShell && !TextInput"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.focus",
        keys_display: "3",
        label_key: "cmd.focus_area_3",
        keystroke: "3",
        context: Some("GroveShell && !TextInput"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.focus",
        keys_display: "4",
        label_key: "cmd.focus_area_4",
        keystroke: "4",
        context: Some("GroveShell && !TextInput"),
    },
    ShortcutEntry {
        group_key: "shortcuts.group.focus",
        keys_display: "5",
        label_key: "cmd.focus_area_5",
        keystroke: "5",
        context: Some("GroveShell && !TextInput"),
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
];

/// Register Grove's default key bindings on `App`.
pub fn bind_default_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-shift-p", ShowCommandPalette, None),
        KeyBinding::new(":", ShowCommandPalette, Some("GroveShell && !TextInput")),
        KeyBinding::new("?", ShowShortcuts, Some("GroveShell && !TextInput")),
        KeyBinding::new("shift-/", ShowShortcuts, Some("GroveShell && !TextInput")),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-l", SwitchToHistory, None),
        KeyBinding::new("cmd-k", SwitchToChanges, None),
        KeyBinding::new("1", FocusArea1, Some("GroveShell && !TextInput")),
        KeyBinding::new("2", FocusArea2, Some("GroveShell && !TextInput")),
        KeyBinding::new("3", FocusArea3, Some("GroveShell && !TextInput")),
        KeyBinding::new("4", FocusArea4, Some("GroveShell && !TextInput")),
        KeyBinding::new("5", FocusArea5, Some("GroveShell && !TextInput")),
        KeyBinding::new("tab", FocusNextArea, Some("GroveShell && !TextInput")),
        KeyBinding::new(
            "shift-tab",
            FocusPreviousArea,
            Some("GroveShell && !TextInput"),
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
    ]);
}

/// Parse an optional user `keymap.json` string.
pub fn parse_keymap_json(raw: &str) -> Result<KeymapFile, serde_json::Error> {
    serde_json::from_str(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_keymap_json_with_unbind_entry() {
        let sample = r#"{
            "bindings": [
                { "key": "cmd-shift-p", "action": "grove::ShowCommandPalette" },
                { "key": "cmd-k", "action": null }
            ]
        }"#;
        let parsed = parse_keymap_json(sample).unwrap();
        assert_eq!(parsed.bindings.len(), 2);
        assert_eq!(parsed.bindings[1].action, None);
    }
}
