//! Focus model, workspace mode, and command descriptors (`docs/03-ui-design.md` §2.2, §3.10).

use serde::{Deserialize, Serialize};

/// The five numbered focus areas in the main window (`1`..`5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FocusArea {
    #[default]
    Sidebar,
    MainList,
    RightPane,
    BottomDiff,
    GitOutput,
}

impl FocusArea {
    pub const ALL: [Self; 5] = [
        Self::Sidebar,
        Self::MainList,
        Self::RightPane,
        Self::BottomDiff,
        Self::GitOutput,
    ];

    pub const fn number(self) -> u8 {
        match self {
            Self::Sidebar => 1,
            Self::MainList => 2,
            Self::RightPane => 3,
            Self::BottomDiff => 4,
            Self::GitOutput => 5,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Sidebar => Self::MainList,
            Self::MainList => Self::RightPane,
            Self::RightPane => Self::BottomDiff,
            Self::BottomDiff => Self::GitOutput,
            Self::GitOutput => Self::Sidebar,
        }
    }

    pub const fn previous(self) -> Self {
        match self {
            Self::Sidebar => Self::GitOutput,
            Self::MainList => Self::Sidebar,
            Self::RightPane => Self::MainList,
            Self::BottomDiff => Self::RightPane,
            Self::GitOutput => Self::BottomDiff,
        }
    }
}

/// Top-level workspace mode inside a repository tab (`docs/03-ui-design.md` §2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum WorkspaceMode {
    #[default]
    History,
    Changes,
}

/// Grouping category displayed in the Command Palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandCategory {
    Repository,
    Navigation,
    Workspace,
    Appearance,
    Help,
}

impl CommandCategory {
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Repository => "palette.group.repository",
            Self::Navigation => "palette.group.navigation",
            Self::Workspace => "palette.group.workspace",
            Self::Appearance => "palette.group.appearance",
            Self::Help => "palette.group.help",
        }
    }
}

/// Static metadata for a user-invocable command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandDescriptor {
    pub id: &'static str,
    pub title_key: &'static str,
    pub category: CommandCategory,
    pub keywords: &'static [&'static str],
}
