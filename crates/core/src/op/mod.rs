//! Git operations represented as values (`docs/02-architecture.md` §4.1).

mod branch;
pub mod history;
pub mod integration;
pub mod recovery;
pub mod resolution;
pub mod stash;
pub mod sync;
pub use branch::{BranchAction, BranchRequest};

use crate::model::{Change, CommitBase, DiffScopePreference, UndoTarget, WorktreeStamp};

/// One-based source coordinates, not visual row indices in a split/unified view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceLine {
    Old(usize),
    New(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchSelection {
    Hunk(usize),
    /// Inclusive. Same-side selections affect only additions or only deletions.
    Lines(SourceLine, SourceLine),
    /// Include both additions and deletions between the two visual endpoints.
    UnifiedLines(SourceLine, SourceLine),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageSelection {
    pub file: Change,
    pub scope: DiffScopePreference,
    pub context_lines: u32,
    /// Compared against a fresh preview, never forwarded to Git as input.
    pub reviewed_patch: String,
    pub selection: PatchSelection,
}

/// Only unstaged worktree edits may be discarded. None selects the whole file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscardRequest {
    pub base: CommitBase,
    pub file: Change,
    pub worktree: WorktreeStamp,
    pub selection: Option<PatchSelection>,
    pub context_lines: u32,
    pub reviewed_patch: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CommitMode {
    #[default]
    New,
    Amend,
    /// Change the previous message without absorbing staged edits.
    Reword,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitRequest {
    pub base: CommitBase,
    pub mode: CommitMode,
    pub summary: String,
    pub description: String,
    pub sign_off: bool,
}

impl CommitRequest {
    pub fn message(&self) -> crate::Result<String> {
        let summary = self.summary.trim();
        if summary.is_empty()
            || summary.contains(['\n', '\r', '\0'])
            || self.description.contains('\0')
        {
            return Err(crate::Error::Config {
                message: "a non-empty one-line commit summary is required".into(),
            });
        }
        let description = self.description.trim_end();
        Ok(if description.is_empty() {
            summary.to_owned()
        } else {
            format!("{summary}\n\n{description}")
        })
    }
}

/// Declarative description of a mutating Git operation.
///
/// Variants are expanded across M2–M6; keeping operations as data allows
/// logging, dry-run argument testing, and future undo tracking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    Branch(BranchRequest),
    Integration(integration::Integration),
    /// Stage a worktree row or unstage an index row, never a conflict.
    ToggleStage(Vec<Change>),
    StashUnstaged(String),
    SaveStash(stash::SaveStash),
    ManageStash(stash::StashRequest),
    DiscardFiles(CommitBase, Vec<(Change, WorktreeStamp)>),
    SaveIgnore {
        original: Option<String>,
        text: String,
    },
    StageSelection(StageSelection),
    Commit(CommitRequest),
    Discard(Box<DiscardRequest>),
    UndoCommit(UndoTarget),
}
