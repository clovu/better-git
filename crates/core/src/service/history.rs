//! Commit history, graph snapshot caching, commit details, and diff use cases
//! (`docs/02-architecture.md` §5.1, `docs/04-storage-model.md` §3.5).

use crate::op::history::{BlameKey, BlameResult, BlameSpec};
use crate::op::recovery::{RecoveryImpact, ReflogEntry};
use std::sync::Arc;

use crate::error::Result;
use crate::graph::{GraphLayoutEngine, GraphRow};
use crate::model::{
    CachedGraphSnapshot, CommitDetails, CommitId, CommitSummary, Diff, DiffSpec, GraphFilter, Ref,
    RemoteHost, RepoHandle, WalkSpec,
};
use crate::port::{GitReader, HistoryCacheStore};
use crate::service::repo::unix_millis_now;

/// Outcome of checking live refs against `graph_snapshot` on repository open.
#[derive(Debug, Clone)]
pub struct InitialHistoryState {
    pub progress: Option<crate::op::integration::Progress>,
    pub head_oid: Option<CommitId>,
    pub refs: Vec<Ref>,
    pub remote_host: RemoteHost,
    pub fingerprint: Vec<u8>,
    /// True when `graph_snapshot`'s fingerprint matched current refs + filter.
    pub snapshot_fresh: bool,
    /// Cached commits + laid-out graph rows ready for instant first paint (may be stale or fresh).
    pub cached_rows: Vec<(CommitSummary, GraphRow)>,
}

/// Service driving ref loading, snapshot-accelerated graph rendering, streaming walks, and diffs.
#[derive(Clone)]
pub struct HistoryService {
    reader: Arc<dyn GitReader>,
    cache: Arc<dyn HistoryCacheStore>,
}

impl HistoryService {
    pub fn new(reader: Arc<dyn GitReader>, cache: Arc<dyn HistoryCacheStore>) -> Self {
        Self { reader, cache }
    }

    /// Quick Open needs titles across all refs, without graph layout or snapshot writes.
    pub fn commit_titles(
        &self,
        repo: &RepoHandle,
        cancel: crate::CancellationToken,
    ) -> Result<Vec<(CommitId, String)>> {
        let mut titles = Vec::new();
        let spec = WalkSpec {
            cancel,
            ..WalkSpec::default()
        };
        self.reader.walk(repo, &spec, &mut |batch| {
            titles.extend(batch.into_iter().map(|c| (c.id, c.summary)));
        })?;
        Ok(titles)
    }

    pub fn file_history(
        &self,
        repo: &RepoHandle,
        at: CommitId,
        path: &str,
    ) -> Result<Vec<crate::op::history::FileRevision>> {
        self.reader.file_history(repo, at, path)
    }
    /// Cache metadata only. Validate against the blob at this revision, never the worktree.
    pub fn blame(&self, repo_id: i64, repo: &RepoHandle, spec: &BlameSpec) -> Result<BlameResult> {
        let key = BlameKey {
            repo_id,
            spec,
            blob: self.reader.file_oid(repo, spec.at, &spec.path)?,
        };
        let now = unix_millis_now();
        if let Ok(Some(blocks)) = self.cache.load_blame(&key, now) {
            return Ok(BlameResult {
                blocks,
                cached: true,
            });
        }
        let blocks = self.reader.blame(repo, spec)?;
        let _ = self.cache.save_blame(&key, &blocks, now);
        Ok(BlameResult {
            blocks,
            cached: false,
        })
    }

    pub fn file_text(&self, repo: &RepoHandle, at: CommitId, path: &str) -> Result<String> {
        self.reader.file_text(repo, at, path)
    }
    pub fn line_history(
        &self,
        repo: &RepoHandle,
        at: CommitId,
        path: &str,
        line: usize,
    ) -> Result<Vec<crate::op::history::LineRevision>> {
        self.reader.line_history(repo, at, path, line)
    }
    pub fn search_commits(
        &self,
        repo: &RepoHandle,
        query: &str,
    ) -> Result<Vec<crate::op::history::SearchHit>> {
        self.reader.search_commits(repo, query)
    }
    pub fn reflog(&self, repo: &RepoHandle, name: &str) -> Result<Vec<ReflogEntry>> {
        self.reader.reflog(repo, name)
    }
    pub fn recovery_impact(
        &self,
        repo: &RepoHandle,
        head: CommitId,
        target: CommitId,
    ) -> Result<RecoveryImpact> {
        self.reader.recovery_impact(repo, head, target)
    }
    pub fn compare(
        &self,
        repo: &RepoHandle,
        a: CommitId,
        b: CommitId,
    ) -> Result<crate::op::history::Comparison> {
        self.reader.compare(repo, a, b)
    }
    /// Read live refs and `HEAD`, compute the filter fingerprint, update `ref_cache`,
    /// and load up to `initial_limit` cached rows from `graph_snapshot` + `commit_cache`
    /// if a snapshot exists.
    pub fn prepare_history(
        &self,
        repo_id: i64,
        handle: &RepoHandle,
        filter: &GraphFilter,
        initial_limit: usize,
    ) -> Result<InitialHistoryState> {
        let head_oid = self.reader.head_oid(handle)?;
        let refs = self.reader.refs(handle)?;
        let _ = self.cache.save_cached_refs(repo_id, &refs);

        let scope = filter.scope_key();
        let fingerprint = filter.compute_fingerprint(&refs, head_oid.as_ref());

        let mut snapshot_fresh = false;
        let mut cached_rows = Vec::new();

        if let Ok(Some(snap)) = self.cache.load_graph_snapshot(repo_id, &scope) {
            let slice_len = snap.oids.len().min(initial_limit);
            let oids_slice = &snap.oids[..slice_len];
            if let Ok(commits) = self.cache.load_cached_commits(repo_id, oids_slice)
                && commits.len() == oids_slice.len()
            {
                let mut engine = GraphLayoutEngine::new();
                cached_rows = commits
                    .into_iter()
                    .map(|c| {
                        let row = engine.layout_one(c.id, &c.parents);
                        (c, row)
                    })
                    .collect();
                // A snapshot is completely fresh only when its fingerprint matches AND
                // we loaded every OID in the snapshot.
                snapshot_fresh = snap.fingerprint == fingerprint && slice_len == snap.oids.len();
            }
        }

        Ok(InitialHistoryState {
            progress: self.reader.progress(handle)?,
            remote_host: self.reader.remote_host(handle),
            head_oid,
            refs,
            fingerprint,
            snapshot_fresh,
            cached_rows,
        })
    }

    /// Stream commit batches from `GitReader`, lay out graph lanes incrementally,
    /// persist batches to `commit_cache`, and save a fresh `graph_snapshot` on completion.
    pub fn stream_history<F>(
        &self,
        repo_id: i64,
        handle: &RepoHandle,
        spec: &WalkSpec,
        fingerprint: &[u8],
        mut on_batch: F,
    ) -> Result<usize>
    where
        F: FnMut(Vec<(CommitSummary, GraphRow)>),
    {
        let walk_epoch = unix_millis_now();
        let mut engine = GraphLayoutEngine::new();
        let mut ordered_oids = Vec::new();
        let mut total = 0usize;

        self.reader.walk(handle, spec, &mut |commits| {
            if commits.is_empty() {
                return;
            }
            let _ = self
                .cache
                .upsert_cached_commits(repo_id, &commits, walk_epoch);
            let mut batch_rows = Vec::with_capacity(commits.len());
            for commit in commits {
                ordered_oids.push(commit.id);
                let row = engine.layout_one(commit.id, &commit.parents);
                batch_rows.push((commit, row));
            }
            total += batch_rows.len();
            on_batch(batch_rows);
        })?;

        if !spec.cancel.is_cancelled() && spec.max_count.is_none() {
            let snapshot = CachedGraphSnapshot {
                repo_id,
                scope: spec.filter.scope_key(),
                fingerprint: fingerprint.to_vec(),
                oids: ordered_oids,
                created_at: walk_epoch,
            };
            let _ = self.cache.save_graph_snapshot(&snapshot);
        }

        Ok(total)
    }

    pub fn commit_details(&self, handle: &RepoHandle, id: &CommitId) -> Result<CommitDetails> {
        self.reader.commit_details(handle, id)
    }

    pub fn diff(&self, handle: &RepoHandle, spec: &DiffSpec) -> Result<Diff> {
        self.reader.diff(handle, spec)
    }
}

impl HistoryService {
    /// A stash is a merge: the worktree and index are both relative to the
    /// first parent, while untracked files live in a separate root commit.
    pub fn stash_preview(
        &self,
        repo: &RepoHandle,
        id: CommitId,
        staged: bool,
        context: u32,
    ) -> Result<Diff> {
        let parents = self.commit_details(repo, &id)?.summary_info.parents;
        let [base, index, ..] = parents.as_slice() else {
            return Err(crate::Error::Unsupported {
                message: "Not a stash commit.".into(),
            });
        };
        let read = |commit, parent| {
            let mut spec = DiffSpec::for_commit_file(commit, parent, None);
            spec.context_lines = context;
            self.diff(repo, &spec)
        };
        if staged {
            return read(*index, Some(*base));
        }
        let mut diff = read(id, Some(*base))?;
        if let Some(untracked) = parents.get(2) {
            let extra = read(*untracked, None)?;
            diff.files.extend(extra.files);
            diff.total_additions += extra.total_additions;
            diff.total_deletions += extra.total_deletions;
        }
        Ok(diff)
    }
}
