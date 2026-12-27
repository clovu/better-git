use crate::model::CommitId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
    Keep,
}
impl ResetMode {
    pub fn flag(self) -> &'static str {
        match self {
            Self::Soft => "--soft",
            Self::Mixed => "--mixed",
            Self::Hard => "--hard",
            Self::Keep => "--keep",
        }
    }
    pub fn impact(self) -> &'static str {
        match self {
            Self::Soft => "Move HEAD only. Keep the index and working files.",
            Self::Mixed => "Replace the index. Keep working files.",
            Self::Hard => "Replace the index and working files. Requires a clean worktree.",
            Self::Keep => "Update working files unless local changes would be lost.",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevisionAction {
    Pick,
    Revert,
    Detach,
    Branch(String),
    RecoverBranch(String),
    Restore(super::recovery::RecoveryImpact),
    Reset(ResetMode),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionRequest {
    pub head: CommitId,
    pub branch: Option<String>,
    /// Execution order, not selection order.
    pub ids: Vec<CommitId>,
    pub action: RevisionAction,
}
#[derive(Debug, Default)]
pub struct Comparison {
    pub ahead: Vec<String>,
    pub behind: Vec<String>,
    pub files: Vec<String>,
}

/// A search hit is independent of the currently loaded graph and its filters.
#[derive(Debug, Clone)]
pub struct SearchHit {
    pub id: CommitId,
    pub subject: String,
    pub author: String,
    pub date: String,
}

/// The path in this revision, not the current working tree name.
#[derive(Debug, Clone)]
pub struct FileRevision {
    pub commit: SearchHit,
    pub path: String,
    pub previous_path: Option<String>,
    pub deleted: bool,
}

#[derive(Debug, Clone)]
pub struct LineRevision {
    pub commit: SearchHit,
    /// Git tracks ranges, so one line can originate from several earlier ones.
    pub edits: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BlameSpec {
    pub at: CommitId,
    pub path: String,
    pub ignore_whitespace: bool,
}

/// One contiguous run in the final file. Lines are one-based, as in Git.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BlameBlock {
    pub first: usize,
    pub count: usize,
    pub commit: crate::model::CommitSummary,
}

pub struct BlameResult {
    pub blocks: Vec<BlameBlock>,
    pub cached: bool,
}

pub struct BlameKey<'a> {
    pub repo_id: i64,
    pub spec: &'a BlameSpec,
    pub blob: CommitId,
}
