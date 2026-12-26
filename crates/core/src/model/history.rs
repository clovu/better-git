//! Git references, commit history, and graph filter scope models (`FR-HIST-01..04, 10`).

use serde::{Deserialize, Serialize};

use crate::cancel::CancellationToken;
use crate::model::diff::ChangedFile;
use crate::model::oid::CommitId;

/// Classification of a Git reference (`docs/04-storage-model.md` §3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    Head,
    LocalBranch,
    RemoteBranch,
    Tag,
    Other,
}

impl RefKind {
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::LocalBranch => "local",
            Self::RemoteBranch => "remote",
            Self::Tag => "tag",
            Self::Other => "other",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw {
            "head" => Self::Head,
            "local" => Self::LocalBranch,
            "remote" => Self::RemoteBranch,
            "tag" => Self::Tag,
            _ => Self::Other,
        }
    }
}

/// A Git reference resolved to a commit OID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ref {
    /// Full ref name, e.g. `refs/heads/main`, `refs/remotes/origin/main`, `refs/tags/v0.1.0`.
    pub full_name: String,
    /// Short display name, e.g. `main`, `origin/main`, `v0.1.0`.
    pub short_name: String,
    pub kind: RefKind,
    pub target: CommitId,
    pub is_head: bool,
    pub upstream: Option<String>,
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
}

/// Scope of the commit graph (`FR-HIST-02`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum GraphScopeMode {
    #[default]
    AllBranches,
    CurrentBranch,
    Ref(String),
}

/// Filtering parameters applied to the commit walk (`FR-HIST-02`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct GraphFilter {
    pub mode: GraphScopeMode,
    pub hide_remotes: bool,
    #[serde(default)]
    pub first_parent: bool,
}

impl GraphFilter {
    /// Canonical scope key stored in `graph_snapshot.scope`.
    pub fn scope_key(&self) -> String {
        let mut key = match &self.mode {
            GraphScopeMode::AllBranches => "all".to_string(),
            GraphScopeMode::CurrentBranch => "current".to_string(),
            GraphScopeMode::Ref(name) => format!("ref:{name}"),
        };
        if self.hide_remotes {
            key.push_str(":no-remotes");
        }
        if self.first_parent {
            key.push_str(":first-parent");
        }
        key
    }

    /// Compute a deterministic 16-byte fingerprint over the relevant refs and HEAD
    /// so `graph_snapshot` hits only when the commit graph tips match.
    pub fn compute_fingerprint(&self, refs: &[Ref], head: Option<&CommitId>) -> Vec<u8> {
        let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
        let mut h2: u64 = 0x8422_2325_cbf2_9ce4;

        let feed = |bytes: &[u8], h1: &mut u64, h2: &mut u64| {
            for &b in bytes {
                *h1 ^= u64::from(b);
                *h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
                *h2 = h2.rotate_left(5) ^ u64::from(b);
                *h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            }
        };

        feed(self.scope_key().as_bytes(), &mut h1, &mut h2);
        if let Some(head_id) = head {
            feed(b"HEAD:", &mut h1, &mut h2);
            feed(head_id.as_bytes(), &mut h1, &mut h2);
        }

        let mut sorted: Vec<&Ref> = refs
            .iter()
            .filter(|r| !(self.hide_remotes && r.kind == RefKind::RemoteBranch))
            .collect();
        sorted.sort_by(|a, b| a.full_name.cmp(&b.full_name));

        for r in sorted {
            feed(r.full_name.as_bytes(), &mut h1, &mut h2);
            feed(&[0xff], &mut h1, &mut h2);
            feed(r.target.as_bytes(), &mut h1, &mut h2);
            feed(&[0xfe], &mut h1, &mut h2);
        }

        let mut out = Vec::with_capacity(16);
        out.extend_from_slice(&h1.to_le_bytes());
        out.extend_from_slice(&h2.to_le_bytes());
        out
    }
}

/// Parameters controlling a streaming commit walk (`FR-HIST-10`).
#[derive(Debug, Clone)]
pub struct WalkSpec {
    pub filter: GraphFilter,
    /// Size of the first batch emitted so the initial viewport renders immediately.
    pub first_batch_size: usize,
    /// Size of subsequent background batches.
    pub batch_size: usize,
    pub max_count: Option<usize>,
    pub cancel: CancellationToken,
}

impl Default for WalkSpec {
    fn default() -> Self {
        Self {
            filter: GraphFilter::default(),
            first_batch_size: 200,
            batch_size: 2_500,
            max_count: None,
            cancel: CancellationToken::new(),
        }
    }
}

/// Only the host is needed to select an avatar provider, never the remote URL.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum RemoteHost {
    Local,
    Hosted(String),
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitParticipant {
    pub name: String,
    pub email: String,
}

/// Lightweight commit metadata needed for the virtualized commit graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitSummary {
    pub id: CommitId,
    pub parents: Vec<CommitId>,
    pub author_name: String,
    pub author_email: String,
    /// Co-authors and a distinct committer, excluding the primary author.
    #[serde(default)]
    pub other_participants: Vec<CommitParticipant>,
    /// Unix timestamp in seconds.
    pub author_time: i64,
    /// Unix timestamp in seconds.
    pub committer_time: i64,
    pub summary: String,
}

/// Full commit details displayed in the Inspector (`FR-HIST-03, 04`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitDetails {
    pub summary_info: CommitSummary,
    pub committer_name: String,
    pub committer_email: String,
    pub message: String,
    pub files: Vec<ChangedFile>,
}

/// Cached commit-order snapshot stored in SQLite (`graph_snapshot`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedGraphSnapshot {
    pub repo_id: i64,
    pub scope: String,
    pub fingerprint: Vec<u8>,
    pub oids: Vec<CommitId>,
    pub created_at: i64,
}
