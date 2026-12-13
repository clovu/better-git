//! Repository lifecycle, recent list, session tabs, and command frecency use cases.

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::Result;
use crate::event::EventSink;
use crate::model::{CommandUsage, RecentRepo, RepoHandle, RepoUiState, SessionTabsState};
use crate::port::{AppStateStore, GitEnvironment, HistoryCacheStore, RepoWatcher, WatchGuard};

/// Result of opening a repository on disk.
#[derive(Debug, Clone)]
pub struct OpenedRepository {
    pub handle: RepoHandle,
    pub record: RecentRepo,
    pub ui_state: RepoUiState,
}

/// Service coordinating repository discovery, recent list, tabs, and command usage.
#[derive(Clone)]
pub struct RepoService {
    git_env: Arc<dyn GitEnvironment>,
    watcher: Arc<dyn RepoWatcher>,
    app_store: Arc<dyn AppStateStore>,
    cache_store: Arc<dyn HistoryCacheStore>,
}

impl RepoService {
    pub fn new(
        git_env: Arc<dyn GitEnvironment>,
        watcher: Arc<dyn RepoWatcher>,
        app_store: Arc<dyn AppStateStore>,
        cache_store: Arc<dyn HistoryCacheStore>,
    ) -> Self {
        Self {
            git_env,
            watcher,
            app_store,
            cache_store,
        }
    }

    pub fn watch(&self, repo: &RepoHandle, sink: Arc<dyn EventSink>) -> Result<WatchGuard> {
        self.watcher.watch(repo, sink)
    }

    pub fn open_repo(&self, path: &Path) -> Result<OpenedRepository> {
        let handle = self.git_env.discover_repo(path)?;
        let now_ms = unix_millis_now();
        let record = self.app_store.upsert_recent_repo(&handle, now_ms)?;
        let ui_state = self.app_store.load_repo_ui_state(record.id)?;
        Ok(OpenedRepository {
            handle,
            record,
            ui_state,
        })
    }

    pub fn list_recent_repos(&self) -> Result<Vec<RecentRepo>> {
        self.app_store.list_recent_repos()
    }

    pub fn set_pinned(&self, repo_id: i64, pinned: bool) -> Result<()> {
        self.app_store.set_repo_pinned(repo_id, pinned)
    }

    pub fn remove_recent(&self, repo_id: i64) -> Result<()> {
        self.app_store.remove_recent_repo(repo_id)
    }

    pub fn load_ui_state(&self, repo_id: i64) -> Result<RepoUiState> {
        self.app_store.load_repo_ui_state(repo_id)
    }

    pub fn save_ui_state(&self, state: &RepoUiState) -> Result<()> {
        self.app_store.save_repo_ui_state(state, unix_millis_now())
    }

    pub fn load_session_tabs(&self) -> Result<SessionTabsState> {
        self.app_store.load_session_tabs()
    }

    pub fn save_session_tabs(&self, tabs: &SessionTabsState) -> Result<()> {
        self.app_store.save_session_tabs(tabs, unix_millis_now())
    }

    pub fn record_command_usage(&self, command_id: &str) -> Result<CommandUsage> {
        self.app_store
            .record_command_usage(command_id, unix_millis_now())
    }

    pub fn list_command_usage(&self) -> Result<Vec<CommandUsage>> {
        self.app_store.list_command_usage()
    }

    pub fn clear_repo_caches(&self, repo_id: i64) -> Result<()> {
        self.cache_store.clear_repo_caches(repo_id)
    }
}

/// Compute a command-palette frecency bonus combining logarithmic frequency and recency decay.
pub fn command_frecency_bonus(usage: &CommandUsage, now_ms: i64) -> u32 {
    if usage.use_count == 0 {
        return 0;
    }
    let age_ms = now_ms.saturating_sub(usage.last_used_at).max(0);
    let hour_ms: i64 = 3_600_000;
    let day_ms: i64 = 24 * hour_ms;
    let recency_weight: u32 = if age_ms <= hour_ms {
        24
    } else if age_ms <= day_ms {
        16
    } else if age_ms <= 7 * day_ms {
        10
    } else if age_ms <= 30 * day_ms {
        5
    } else {
        2
    };
    let freq_cap = (usage.use_count.min(32) as u32).ilog2() + 1;
    recency_weight.saturating_mul(freq_cap)
}

pub(crate) fn unix_millis_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
