//! Native macOS application menu bar (`docs/02-architecture.md` §4.6).

use gpui_kit::{App, Menu, MenuItem, SystemMenuType};
use grove_ui::keymap::{
    FocusArea1, FocusArea2, FocusArea3, FocusArea4, FocusArea5, OpenSettings, Quit,
    SetDensityComfortable, SetDensityCompact, SetThemeDark, SetThemeLight, SetThemeSystem,
    ShowCommandPalette, ShowShortcuts, SwitchToChanges, SwitchToHistory, ToggleBottomDock,
    ToggleLeftDock, ToggleRightDock, ToggleTranslucency, ZoomIn, ZoomOut, ZoomReset,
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
