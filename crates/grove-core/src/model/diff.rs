//! Read-only IDEA-style diff models, hunk metadata, special hints, and ruler marks
//! (`FR-DIFF-01..05, 10, 11`).

use serde::{Deserialize, Serialize};

use crate::model::oid::CommitId;
use crate::model::prefs::IgnoreWhitespace;

/// Default byte threshold above which a file diff shows a large-file notice (`FR-DIFF-10`).
pub const DEFAULT_MAX_DIFF_FILE_BYTES: usize = 1_572_864; // 1.5 MiB

/// Kind of file modification in a commit or diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChange,
    Submodule,
}

impl FileChangeKind {
    pub const fn badge_letter(self) -> &'static str {
        match self {
            Self::Added => "A",
            Self::Modified => "M",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Copied => "C",
            Self::TypeChange => "T",
            Self::Submodule => "S",
        }
    }
}

/// Summary of a changed file within a commit (`FR-HIST-03, 04`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    pub old_path: Option<String>,
    pub kind: FileChangeKind,
    pub additions: u32,
    pub deletions: u32,
    pub is_binary: bool,
    pub is_submodule: bool,
}

/// Whitespace comparison option (`FR-DIFF-03`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhitespaceMode {
    #[default]
    None,
    IgnoreChanges,
    IgnoreAll,
    IgnoreBlankLines,
    IgnoreEol,
}

impl From<IgnoreWhitespace> for WhitespaceMode {
    fn from(pref: IgnoreWhitespace) -> Self {
        match pref {
            IgnoreWhitespace::None => Self::None,
            IgnoreWhitespace::Changes => Self::IgnoreChanges,
            IgnoreWhitespace::Eol => Self::IgnoreEol,
            IgnoreWhitespace::All => Self::IgnoreAll,
        }
    }
}

/// What revision(s) to diff (`FR-HIST-04`, extensible in M2 for `FR-DIFF-07`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffTarget {
    /// All changes in exactly one Files section, without a destructive action stamp.
    Group(super::ChangeGroup),
    /// A selected file; include the source of a rename in the path filter.
    Changes {
        scope: super::DiffScopePreference,
        path: String,
        old_path: Option<String>,
    },
    /// Diff a commit against its specified parent (or empty tree for root commits),
    /// optionally restricted to a single file path.
    Commit {
        commit: CommitId,
        parent: Option<CommitId>,
        path: Option<String>,
    },
}

/// Parameters for generating a structured diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffSpec {
    pub target: DiffTarget,
    pub context_lines: u32,
    pub whitespace: WhitespaceMode,
    pub max_file_bytes: usize,
    /// Force rendering even when a file exceeds `max_file_bytes`.
    pub force_large_files: bool,
}

impl DiffSpec {
    pub fn for_commit_file(
        commit: CommitId,
        parent: Option<CommitId>,
        path: Option<String>,
    ) -> Self {
        Self {
            target: DiffTarget::Commit {
                commit,
                parent,
                path,
            },
            context_lines: 3,
            whitespace: WhitespaceMode::None,
            max_file_bytes: DEFAULT_MAX_DIFF_FILE_BYTES,
            force_large_files: false,
        }
    }
}

/// Special non-text or oversized file indicator (`FR-DIFF-10`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileSpecialHint {
    Binary {
        old_size: Option<u64>,
        new_size: Option<u64>,
    },
    TooLarge {
        byte_size: u64,
        limit_bytes: usize,
    },
    SubmodulePointer {
        old_oid: Option<CommitId>,
        new_oid: Option<CommitId>,
    },
}

/// Classification of a hunk or change marker on the scrollbar ruler (`FR-DIFF-04`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RulerMarkKind {
    Added,
    Deleted,
    Modified,
}

/// Summary of one hunk inside a file diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffHunkSummary {
    pub header: String,
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub additions: u32,
    pub deletions: u32,
    pub kind: RulerMarkKind,
}

/// Normalized `[0.0, 1.0]` position on the change marker ruler (`FR-DIFF-04`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RulerMark {
    pub start_ratio: f32,
    pub end_ratio: f32,
    pub hunk_index: usize,
    pub kind: RulerMarkKind,
}

/// Diff payload for a single file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileDiff {
    pub file: ChangedFile,
    /// Unified git patch text for this file (consumed by `gpui-kit`'s virtualized `Diff`).
    pub patch: String,
    pub hunks: Vec<DiffHunkSummary>,
    pub ruler_marks: Vec<RulerMark>,
    pub total_new_lines: u32,
    pub hint: Option<FileSpecialHint>,
}

/// Complete diff output across one or more files.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Diff {
    /// Ephemeral guard for destructive operations on a single unstaged file.
    #[serde(skip)]
    pub worktree: Option<super::WorktreeStamp>,
    pub files: Vec<FileDiff>,
    pub total_additions: u32,
    pub total_deletions: u32,
}

/// Compute normalized `[0.0, 1.0]` ruler marks from hunk summaries (`FR-DIFF-04`).
pub fn compute_ruler_marks(hunks: &[DiffHunkSummary], total_lines: u32) -> Vec<RulerMark> {
    if hunks.is_empty() {
        return Vec::new();
    }
    let denom = total_lines.max(1) as f32;
    hunks
        .iter()
        .enumerate()
        .map(|(idx, h)| {
            let start = (h.new_start.saturating_sub(1) as f32 / denom).clamp(0.0, 0.99);
            let span = (h.new_lines.max(1) as f32 / denom).max(0.015);
            let end = (start + span).clamp(start + 0.01, 1.0);
            RulerMark {
                start_ratio: start,
                end_ratio: end,
                hunk_index: idx,
                kind: h.kind,
            }
        })
        .collect()
}
