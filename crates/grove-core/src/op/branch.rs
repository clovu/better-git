//! Branch commands carry the reference reviewed in the sidebar, not a row index.
use crate::model::Ref;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchRequest {
    pub source: Ref,
    pub action: BranchAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchAction {
    Create(String),
    Switch,
    Rename(String),
    Delete,
    /// Create a new local branch with the selected remote as its upstream.
    Track(String),
    /// Set the selected remote as upstream for this reviewed local branch.
    SetUpstream(Box<Ref>),
}
