//! A path may have two independent rows (HEAD → index and index → worktree).
use super::{DiffScopePreference, FileChangeKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChangeGroup {
    Conflicted,
    Staged,
    Unstaged,
    Untracked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub group: ChangeGroup,
    pub path: String,
    pub old_path: Option<String>,
    pub kind: FileChangeKind,
}

impl Change {
    /// Discard never operates on index rows, conflicts or type changes.
    pub fn is_discardable(&self) -> bool {
        self.old_path.is_none()
            && matches!(
                (self.group, self.kind),
                (
                    ChangeGroup::Unstaged,
                    FileChangeKind::Modified | FileChangeKind::Deleted
                ) | (ChangeGroup::Untracked, FileChangeKind::Added)
            )
    }

    pub fn scope(&self) -> DiffScopePreference {
        match self.group {
            ChangeGroup::Staged => DiffScopePreference::Staged,
            ChangeGroup::Unstaged | ChangeGroup::Untracked => DiffScopePreference::Unstaged,
            ChangeGroup::Conflicted => DiffScopePreference::All,
        }
    }
}

/// The reviewed index changes, including content and mode, relative to a specific HEAD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitBase {
    pub head: Option<super::CommitId>,
    pub branch: Option<String>,
    pub staged: Vec<StagedEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedEntry {
    pub path: String,
    pub old_path: Option<String>,
    pub oid: String,
    pub mode: u32,
}

/// The exact local ref transition reviewed in the Undo dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoTarget {
    pub branch: String,
    pub head: super::CommitId,
    pub parent: super::CommitId,
}

/// Raw working tree identity. Missing means a tracked deletion, not a read error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeStamp {
    pub path: String,
    pub content: Option<String>,
    pub mode: u32,
}

#[derive(Debug, Clone)]
pub struct ChangesSnapshot {
    pub rows: Vec<Change>,
    pub base: CommitBase,
    pub undo: Option<UndoTarget>,
    pub previous_message: Option<String>,
    pub operation_in_progress: bool,
}

impl ChangesSnapshot {
    pub fn can_commit(&self) -> bool {
        !self.operation_in_progress && !self.rows.iter().any(|r| r.group == ChangeGroup::Conflicted)
    }
}
