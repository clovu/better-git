//! Saving is path-based, not row-based: a staged and an unstaged row for the
//! same path describe two versions of one file in a single stash.
use crate::model::{Change, ChangeGroup, CommitBase};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveStash {
    pub base: CommitBase,
    pub files: Vec<Change>,
    pub message: String,
}

pub fn files_in_scope(
    rows: &[Change],
    selection: Option<&BTreeSet<String>>,
    untracked: bool,
) -> Vec<Change> {
    rows.iter()
        .filter(|row| {
            (untracked || row.group != ChangeGroup::Untracked)
                && selection.is_none_or(|paths| paths.contains(&row.path))
        })
        .cloned()
        .collect()
}
