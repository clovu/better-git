//! Hexagonal ports implemented by `git` and `store`.

use crate::op::history::{BlameBlock, BlameKey, BlameSpec};
use crate::op::recovery::{RecoveryImpact, ReflogEntry};
use std::path::Path;
use std::sync::Arc;

use crate::event::EventSink;

use crate::error::Result;
use crate::model::{
    CachedGraphSnapshot, CommandUsage, CommitDetails, CommitId, CommitSummary, Diff, DiffSpec,
    GitVersion, Preferences, RecentRepo, Ref, RepoHandle, RepoUiState, SessionTabsState, WalkSpec,
};

/// Load outcome when reading `settings.toml`.
#[derive(Debug, Clone)]
pub struct LoadedPreferences {
    pub preferences: Preferences,
    pub unknown_keys: Vec<String>,
    pub recovered_from_corrupt_file: Option<String>,
}

/// Port for reading and writing user preferences (`settings.toml`).
pub trait PreferencesStore: Send + Sync {
    fn load(&self) -> Result<LoadedPreferences>;
    fn save(&self, prefs: &Preferences) -> Result<()>;
}

/// Port for inspecting host Git availability and opening repositories.
pub trait GitEnvironment: Send + Sync {
    fn detect_git_version(&self) -> Result<GitVersion>;
    fn discover_repo(&self, path: &Path) -> Result<RepoHandle>;
}

/// A live subscription. Dropping the guard stops watching this repository.
#[must_use = "the repository is watched only while the guard is alive"]
pub struct WatchGuard {
    _subscription: Box<dyn Send>,
}

impl WatchGuard {
    pub fn new(subscription: impl Send + 'static) -> Self {
        Self {
            _subscription: Box::new(subscription),
        }
    }
}

pub trait RepoWatcher: Send + Sync {
    fn watch(&self, repo: &RepoHandle, sink: Arc<dyn EventSink>) -> Result<WatchGuard>;
}

/// Read-only structured Git queries (`docs/02-architecture.md` §4.1).
pub trait GitReader: Send + Sync {
    fn tracked_files(&self, repo: &RepoHandle) -> Result<Vec<String>>;
    fn file_history(
        &self,
        repo: &RepoHandle,
        at: CommitId,
        path: &str,
    ) -> Result<Vec<crate::op::history::FileRevision>>;
    fn file_oid(&self, repo: &RepoHandle, at: CommitId, path: &str) -> Result<CommitId>;
    fn blame(&self, repo: &RepoHandle, spec: &BlameSpec) -> Result<Vec<BlameBlock>>;
    fn file_text(&self, repo: &RepoHandle, at: CommitId, path: &str) -> Result<String>;
    fn line_history(
        &self,
        repo: &RepoHandle,
        at: CommitId,
        path: &str,
        line: usize,
    ) -> Result<Vec<crate::op::history::LineRevision>>;
    fn search_commits(
        &self,
        repo: &RepoHandle,
        query: &str,
    ) -> Result<Vec<crate::op::history::SearchHit>>;
    fn reflog(&self, repo: &RepoHandle, name: &str) -> Result<Vec<ReflogEntry>>;
    fn recovery_impact(
        &self,
        repo: &RepoHandle,
        head: CommitId,
        target: CommitId,
    ) -> Result<RecoveryImpact>;
    fn compare(
        &self,
        repo: &RepoHandle,
        a: CommitId,
        b: CommitId,
    ) -> Result<crate::op::history::Comparison>;
    fn conflict(
        &self,
        repo: &RepoHandle,
        path: &str,
    ) -> Result<crate::op::resolution::ConflictFile>;
    fn progress(&self, repo: &RepoHandle) -> Result<Option<crate::op::integration::Progress>>;
    fn stamp(
        &self,
        repo: &RepoHandle,
        file: &crate::model::Change,
    ) -> Result<crate::model::WorktreeStamp>;
    fn ignore_text(&self, repo: &RepoHandle) -> Result<Option<String>>;
    fn messages(&self, repo: &RepoHandle, template: bool) -> Result<Vec<String>>;
    fn changes(&self, repo: &RepoHandle) -> Result<crate::model::ChangesSnapshot>;

    fn status(&self, repo: &RepoHandle) -> Result<Vec<crate::model::Change>> {
        Ok(self.changes(repo)?.rows)
    }

    /// Return the commit OID currently pointed to by `HEAD` (`None` on unborn branches).
    fn head_oid(&self, repo: &RepoHandle) -> Result<Option<CommitId>>;

    fn remote_host(&self, repo: &RepoHandle) -> crate::model::RemoteHost;

    /// Enumerate local branches, remote-tracking branches, and tags.
    fn refs(&self, repo: &RepoHandle) -> Result<Vec<Ref>>;

    /// Walk commit history according to `spec`, delivering batches to `on_batch`.
    fn walk(
        &self,
        repo: &RepoHandle,
        spec: &WalkSpec,
        on_batch: &mut dyn FnMut(Vec<CommitSummary>),
    ) -> Result<()>;

    /// Fetch full metadata, commit message, and changed-file summary for one commit.
    fn commit_details(&self, repo: &RepoHandle, id: &CommitId) -> Result<CommitDetails>;

    /// Compute a structured patch and hunk metadata for `spec`.
    fn diff(&self, repo: &RepoHandle, spec: &DiffSpec) -> Result<Diff>;
}

/// Serialized writes. Completed commands, including failures, go to the sink.
use crate::op::sync::{CreateRepo, Sync as SyncRequest, Transfer};

pub trait GitWriter: Send + Sync {
    fn remotes(&self, repo: &RepoHandle) -> Result<Vec<String>>;
    fn sync(
        &self,
        repo: &RepoHandle,
        request: &SyncRequest,
        transfer: &Transfer,
        sink: &dyn EventSink,
    ) -> Result<()>;
    fn create(&self, request: &CreateRepo, transfer: &Transfer, sink: &dyn EventSink)
    -> Result<()>;
    fn execute(
        &self,
        repo: &RepoHandle,
        op: &crate::op::Operation,
        sink: &dyn crate::event::EventSink,
    ) -> Result<()>;
}

/// Persistent application state stored in SQLite (`0001_app.sql`).
pub trait AppStateStore: Send + Sync {
    fn upsert_recent_repo(&self, handle: &RepoHandle, opened_at_ms: i64) -> Result<RecentRepo>;
    fn list_recent_repos(&self) -> Result<Vec<RecentRepo>>;
    fn set_repo_pinned(&self, repo_id: i64, pinned: bool) -> Result<()>;
    fn remove_recent_repo(&self, repo_id: i64) -> Result<()>;

    fn load_repo_ui_state(&self, repo_id: i64) -> Result<RepoUiState>;
    fn save_repo_ui_state(&self, state: &RepoUiState, updated_at_ms: i64) -> Result<()>;

    fn load_session_tabs(&self) -> Result<SessionTabsState>;
    fn save_session_tabs(&self, tabs: &SessionTabsState, updated_at_ms: i64) -> Result<()>;

    fn record_command_usage(&self, command_id: &str, used_at_ms: i64) -> Result<CommandUsage>;
    fn list_command_usage(&self) -> Result<Vec<CommandUsage>>;
}

/// Rebuildable repository caches stored in SQLite (`0002_cache.sql`).
pub trait HistoryCacheStore: Send + Sync {
    fn load_blame(&self, key: &BlameKey<'_>, now: i64) -> Result<Option<Vec<BlameBlock>>>;
    fn save_blame(&self, key: &BlameKey<'_>, blocks: &[BlameBlock], now: i64) -> Result<()>;
    fn load_cached_refs(&self, repo_id: i64) -> Result<Vec<Ref>>;
    fn save_cached_refs(&self, repo_id: i64, refs: &[Ref]) -> Result<()>;

    fn load_graph_snapshot(&self, repo_id: i64, scope: &str)
    -> Result<Option<CachedGraphSnapshot>>;
    fn save_graph_snapshot(&self, snapshot: &CachedGraphSnapshot) -> Result<()>;

    fn load_cached_commits(&self, repo_id: i64, oids: &[CommitId]) -> Result<Vec<CommitSummary>>;
    fn upsert_cached_commits(
        &self,
        repo_id: i64,
        commits: &[CommitSummary],
        walk_epoch: i64,
    ) -> Result<()>;
    fn prune_stale_commits(&self, repo_id: i64, min_walk_epoch: i64) -> Result<u64>;
    fn clear_repo_caches(&self, repo_id: i64) -> Result<()>;
}
