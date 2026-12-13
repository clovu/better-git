//! Reviewed inputs to history-changing operations. The adapter checks them again
//! after acquiring the shared repository lock.
use crate::model::{CommitId, Ref};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    FastForward,
    MergeCommit,
    Squash,
    Rebase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sequence {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}
impl Sequence {
    pub fn command(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub sequence: Sequence,
    pub head: Option<CommitId>,
    pub incoming: String,
    pub step: Option<(u32, u32)>,
    pub conflicts: Vec<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Continue,
    Skip,
    Abort,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Integration {
    Revisions(super::history::RevisionRequest),
    Resolve(Box<super::resolution::ConflictFile>, String),
    Start {
        current: Box<Ref>,
        incoming: Box<Ref>,
        strategy: Strategy,
    },
    Control(Progress, Control),
}
