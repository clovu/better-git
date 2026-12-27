//! A reflog selector (HEAD@{n}) is mutable. All previews and writes use the
//! captured object id instead, even if a background fetch appends another row.
use crate::model::CommitId;

pub struct ReflogEntry {
    pub id: CommitId,
    pub time: i64,
    pub action: String,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryImpact {
    pub removed: usize,
    pub added: usize,
    pub files: usize,
    pub blocked_path: Option<String>,
}
