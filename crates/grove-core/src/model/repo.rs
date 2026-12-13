//! Repository handle, recent-repository metadata, persisted tab/UI state, and host Git version.

use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RepoHandle {
    pub workdir: PathBuf,
    pub common_dir: PathBuf,
}

impl RepoHandle {
    /// Default display name derived from the working directory folder name.
    pub fn display_name(&self) -> String {
        self.workdir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| self.workdir.display().to_string())
    }
}

/// Persisted recent repository record (`repos` table, `FR-REPO-02`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentRepo {
    pub id: i64,
    pub path: PathBuf,
    pub name: String,
    pub common_dir: Option<PathBuf>,
    pub is_pinned: bool,
    pub last_opened_at: Option<i64>,
    pub created_at: i64,
}

/// Per-repository persisted UI state (`repo_state` table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoUiState {
    pub repo_id: i64,
    pub selected_ref: Option<String>,
    pub selected_commit: Option<String>,
    pub sidebar_json: String,
    pub layout_json: String,
}

impl RepoUiState {
    pub fn empty(repo_id: i64) -> Self {
        Self {
            repo_id,
            selected_ref: None,
            selected_commit: None,
            sidebar_json: "{}".to_string(),
            layout_json: "{}".to_string(),
        }
    }
}

/// Open repository tabs persisted across restarts (`app_state` key `open_tabs`, `FR-REPO-03`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SessionTabsState {
    pub open_paths: Vec<PathBuf>,
    pub active_path: Option<PathBuf>,
}

/// Persisted command usage statistics (`command_usage` table, `FR-SEARCH-01`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandUsage {
    pub command_id: String,
    pub use_count: u64,
    pub last_used_at: i64,
}

/// Parsed semantic version of the host `git` executable (`NFR-REL-03`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GitVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl GitVersion {
    pub const MINIMUM_RECOMMENDED: Self = Self {
        major: 2,
        minor: 38,
        patch: 0,
    };

    pub fn meets_recommended(self) -> bool {
        self >= Self::MINIMUM_RECOMMENDED
    }
}

impl fmt::Display for GitVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}
