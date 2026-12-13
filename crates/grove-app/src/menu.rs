//! Native macOS application menu bar (`docs/02-architecture.md` §4.6).

use gpui_kit::{App, Menu, MenuItem, SystemMenuType};
use grove_ui::keymap::{
    CloseRepositoryTab, CopyCommitSha, FocusArea1, FocusArea2, FocusArea3, FocusArea4, FocusArea5,
    FocusRefFilter, NextHunk, NextRepositoryTab, OpenRepository, OpenSettings, PreviousHunk,
    PreviousRepositoryTab, Quit, RefreshRepository, RevealInFinder, SetDensityComfortable,
    SetDensityCompact, SetThemeDark, SetThemeLight, SetThemeSystem, ShowCommandPalette,
    ShowShortcuts, ShowWelcome, SwitchToChanges, SwitchToHistory, ToggleBottomDock, ToggleDiffMode,
    ToggleFirstParent, ToggleIgnoreWhitespace, ToggleLeftDock, ToggleRemoteRefs, ToggleRightDock,
    ToggleTranslucency, ZoomIn, ZoomOut, ZoomReset,
};

/// Install Grove's native application menu bar.
pub fn install_menus(cx: &mut App) {
    cx.set_menus(vec![
        Menu {
            name: "Grove".into(),
            items: vec![
                MenuItem::action("Settings…", OpenSettings),
                MenuItem::separator(),
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Quit Grove", Quit),
            ],
            disabled: false,
        },
        Menu {
            name: "File".into(),
            items: vec![
                MenuItem::action("Open Repository…", OpenRepository),
                MenuItem::action("Welcome Screen", ShowWelcome),
                MenuItem::separator(),
                MenuItem::action("Reveal in Finder", RevealInFinder),
                MenuItem::action("Open in Terminal", grove_ui::keymap::OpenTerminal),
                MenuItem::action("Open in Editor", grove_ui::keymap::OpenEditor),
                MenuItem::action("Copy Repository Path", grove_ui::keymap::CopyRepoPath),
                MenuItem::action("Edit .gitignore…", grove_ui::keymap::EditIgnore),
                MenuItem::action("Refresh Repository", RefreshRepository),
                MenuItem::separator(),
                MenuItem::action("Next Repository Tab", NextRepositoryTab),
                MenuItem::action("Previous Repository Tab", PreviousRepositoryTab),
                MenuItem::action("Close Repository Tab", CloseRepositoryTab),
            ],
            disabled: false,
        },
        Menu {
            name: "History".into(),
            items: vec![
                MenuItem::action("Filter Sidebar References", FocusRefFilter),
                MenuItem::action("Toggle First-Parent History", ToggleFirstParent),
                MenuItem::action("Toggle Remote Branches", ToggleRemoteRefs),
                MenuItem::separator(),
                MenuItem::action("Copy Selected Commit SHA", CopyCommitSha),
                MenuItem::separator(),
                MenuItem::action("Toggle Side-by-Side / Unified Diff", ToggleDiffMode),
                MenuItem::action("Toggle Ignore Whitespace", ToggleIgnoreWhitespace),
                MenuItem::action("Next Diff Change", NextHunk),
                MenuItem::action("Previous Diff Change", PreviousHunk),
            ],
            disabled: false,
        },
        Menu {
            name: "View".into(),
            items: vec![
                MenuItem::action("Command Palette…", ShowCommandPalette),
                MenuItem::separator(),
                MenuItem::action("History Workspace", SwitchToHistory),
                MenuItem::action("Changes Workspace", SwitchToChanges),
                MenuItem::separator(),
                MenuItem::action("Focus Sidebar", FocusArea1),
                MenuItem::action("Focus Main List", FocusArea2),
                MenuItem::action("Focus Right Pane", FocusArea3),
                MenuItem::action("Focus Diff Dock", FocusArea4),
                MenuItem::action("Focus Git Output", FocusArea5),
                MenuItem::separator(),
                MenuItem::action("Toggle Sidebar Dock", ToggleLeftDock),
                MenuItem::action("Toggle Right Inspector Dock", ToggleRightDock),
                MenuItem::action("Toggle Bottom Diff / Output Dock", ToggleBottomDock),
                MenuItem::separator(),
                MenuItem::submenu(Menu {
                    name: "Appearance".into(),
                    items: vec![
                        MenuItem::action("Follow System", SetThemeSystem),
                        MenuItem::action("Light", SetThemeLight),
                        MenuItem::action("Dark", SetThemeDark),
                        MenuItem::separator(),
                        MenuItem::action("Comfortable Density", SetDensityComfortable),
                        MenuItem::action("Compact Density", SetDensityCompact),
                        MenuItem::separator(),
                        MenuItem::action("Toggle Translucency", ToggleTranslucency),
                    ],
                    disabled: false,
                }),
                MenuItem::separator(),
                MenuItem::action("Zoom In", ZoomIn),
                MenuItem::action("Zoom Out", ZoomOut),
                MenuItem::action("Reset Zoom", ZoomReset),
            ],
            disabled: false,
        },
        Menu {
            name: "Help".into(),
            items: vec![MenuItem::action("Keyboard Shortcuts", ShowShortcuts)],
            disabled: false,
        },
    ]);
}
