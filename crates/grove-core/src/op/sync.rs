//! A lease is a snapshot of the tracking ref the user reviewed, not FETCH_HEAD.
use crate::{
    CancellationToken,
    model::{CommitId, PullStrategy, Ref},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub enum Sync {
    Fetch {
        remote: Option<String>,
        prune: bool,
    },
    Pull {
        remote: String,
        branch: String,
        current: Ref,
        strategy: PullStrategy,
    },
    Push {
        remote: String,
        branch: String,
        local: Ref,
        lease: Option<CommitId>,
        track: bool,
    },
    Tags(String),
    Rename {
        remote: String,
        branch: String,
        new: String,
        expected: CommitId,
    },
    Delete {
        remote: String,
        branch: String,
        expected: CommitId,
    },
    Add(String, String),
    SetUrl(String, String),
    Remove(String),
}
#[derive(Clone)]
pub struct CreateRepo {
    pub destination: PathBuf,
    /// None initializes a new repository.
    pub source: Option<String>,
    pub recursive: bool,
}

/// One bounded progress slot. A busy transport cannot flood the UI queue.
#[derive(Clone, Default)]
pub struct Transfer {
    pub cancel: CancellationToken,
    status: Arc<Mutex<String>>,
}
impl Transfer {
    pub fn report(&self, message: impl Into<String>) {
        *self.status.lock().unwrap() = message.into();
    }
    pub fn status(&self) -> String {
        self.status.lock().unwrap().clone()
    }
}
