//! SQLite persistence and cache store (`docs/04-storage-model.md` §3).
//!
//! Connection architecture:
//! - **Write (`sqlx`, `max_connections = 1`)**: encapsulated in [`WriteConnection`],
//!   runs `sqlx::migrate!("../../migrations")` on startup before any read handle
//!   opens, and executes all mutations (chunked at `<= 5,000` rows per batch).
//! - **Async read (`sqlx`, `max_connections = 4`, `PRAGMA query_only = ON`)**:
//!   used for runtime cache queries (`ref_cache`, `graph_snapshot`, `commit_cache`).
//! - **Sync read (`rusqlite`, `SQLITE_OPEN_READ_ONLY`)**: used for fast startup
//!   reads (`repos`, `repo_state`, `app_state`, `command_usage`). Guaranteed
//!   read-only by construction (`SQLITE_READONLY` on any write attempt).

use app_core::op::history::{BlameBlock, BlameKey};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use app_core::model::{
    CachedGraphSnapshot, CommandUsage, CommitId, CommitSummary, RecentRepo, Ref, RefKind,
    RepoHandle, RepoUiState, SessionTabsState,
};
use app_core::port::{AppStateStore, HistoryCacheStore};
use app_core::{Error, Result};
use rusqlite::{Connection as RusqliteConnection, OpenFlags, OptionalExtension as _, params};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};
use sqlx::{AssertSqlSafe, Row as _};

/// Maximum number of rows written in a single SQLite transaction (`docs/04-storage-model.md` §3.1).
pub const MAX_WRITE_BATCH_ROWS: usize = 5_000;

const BUSY_TIMEOUT: Duration = Duration::from_millis(5_000);
const ASYNC_READ_CONNECTIONS: u32 = 4;
const OPEN_TABS_KEY: &str = "open_tabs";

static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

/// Sole owner of the single `sqlx` write pool (`docs/04-storage-model.md` §3.1).
struct WriteConnection {
    pool: SqlitePool,
}

impl WriteConnection {
    async fn open_and_migrate(db_path: &Path) -> Result<Self> {
        let opts = base_sqlx_options(db_path).create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .map_err(map_sqlx_err)?;

        MIGRATOR.run(&pool).await.map_err(|err| Error::Storage {
            message: format!("database migration failed: {err}"),
        })?;

        sqlx::query(
            "DELETE FROM blame_cache WHERE last_used_at < (unixepoch() - 30 * 86400) * 1000",
        )
        .execute(&pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(Self { pool })
    }

    fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

/// Combined SQLite store implementing [`AppStateStore`] and [`HistoryCacheStore`].
pub struct SqliteStore {
    db_path: PathBuf,
    writer: WriteConnection,
    read_pool: SqlitePool,
    sync_reader: Mutex<RusqliteConnection>,
}

impl SqliteStore {
    /// Open (or create) the Better Git SQLite database at `db_path`, run pending
    /// migrations on the single write connection, and establish the read pools.
    pub fn open(db_path: impl AsRef<Path>) -> Result<Self> {
        let db_path = db_path.as_ref().to_path_buf();
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|err| Error::Storage {
                message: format!(
                    "failed to create database directory `{}`: {err}",
                    parent.display()
                ),
            })?;
        }

        let (writer, read_pool) = smol::block_on(async {
            let writer = WriteConnection::open_and_migrate(&db_path).await?;
            let read_opts = base_sqlx_options(&db_path)
                .create_if_missing(false)
                .pragma("query_only", "ON");
            let read_pool = SqlitePoolOptions::new()
                .max_connections(ASYNC_READ_CONNECTIONS)
                .connect_with(read_opts)
                .await
                .map_err(map_sqlx_err)?;
            Ok::<_, Error>((writer, read_pool))
        })?;

        let sync_conn = open_readonly_rusqlite(&db_path)?;

        Ok(Self {
            db_path,
            writer,
            read_pool,
            sync_reader: Mutex::new(sync_conn),
        })
    }

    pub fn path(&self) -> &Path {
        &self.db_path
    }

    fn with_sync_reader<T, F>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&RusqliteConnection) -> rusqlite::Result<T>,
    {
        let guard = self.sync_reader.lock().map_err(|_| Error::Storage {
            message: "rusqlite read connection mutex poisoned".to_string(),
        })?;
        f(&guard).map_err(map_rusqlite_err)
    }
}

fn base_sqlx_options(db_path: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(db_path)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(BUSY_TIMEOUT)
        .foreign_keys(true)
}

fn open_readonly_rusqlite(db_path: &Path) -> Result<RusqliteConnection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = RusqliteConnection::open_with_flags(db_path, flags).map_err(map_rusqlite_err)?;
    conn.busy_timeout(BUSY_TIMEOUT).map_err(map_rusqlite_err)?;
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA query_only = ON;")
        .map_err(map_rusqlite_err)?;
    Ok(conn)
}

fn normalize_path_str(path: &Path) -> String {
    fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn encode_ref_kind(kind: RefKind, is_head: bool) -> &'static str {
    if kind == RefKind::LocalBranch && is_head {
        "local_head"
    } else {
        kind.as_db_str()
    }
}

fn decode_ref_kind(raw: &str) -> (RefKind, bool) {
    match raw {
        "local_head" => (RefKind::LocalBranch, true),
        "head" => (RefKind::Head, true),
        other => (RefKind::from_db_str(other), false),
    }
}

fn derive_short_ref_name(full_name: &str) -> String {
    full_name
        .strip_prefix("refs/heads/")
        .or_else(|| full_name.strip_prefix("refs/remotes/"))
        .or_else(|| full_name.strip_prefix("refs/tags/"))
        .unwrap_or(full_name)
        .to_string()
}

fn encode_oid_list(oids: &[CommitId]) -> Vec<u8> {
    let Some(first) = oids.first() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(oids.len() * first.byte_len());
    for id in oids {
        out.extend_from_slice(id.as_bytes());
    }
    out
}

fn decode_oid_list(blob: &[u8], oid_len: usize) -> Result<Vec<CommitId>> {
    if blob.is_empty() {
        return Ok(Vec::new());
    }
    if oid_len != CommitId::SHA1_LEN && oid_len != CommitId::SHA256_LEN {
        return Err(Error::Storage {
            message: format!("unsupported OID stride {oid_len}"),
        });
    }
    if !blob.len().is_multiple_of(oid_len) {
        return Err(Error::Storage {
            message: format!(
                "corrupt OID list blob length {} is not a multiple of {oid_len}",
                blob.len()
            ),
        });
    }
    blob.chunks_exact(oid_len)
        .map(CommitId::from_bytes)
        .collect()
}

impl AppStateStore for SqliteStore {
    fn upsert_recent_repo(&self, handle: &RepoHandle, opened_at_ms: i64) -> Result<RecentRepo> {
        let path_str = normalize_path_str(&handle.workdir);
        let common_str = normalize_path_str(&handle.common_dir);
        let name = handle.display_name();

        smol::block_on(async {
            sqlx::query(
                "INSERT INTO repos (path, name, common_dir, is_pinned, last_opened_at, created_at)
                 VALUES (?1, ?2, ?3, 0, ?4, ?4)
                 ON CONFLICT(path) DO UPDATE SET
                   name = excluded.name,
                   common_dir = excluded.common_dir,
                   last_opened_at = excluded.last_opened_at",
            )
            .bind(&path_str)
            .bind(&name)
            .bind(&common_str)
            .bind(opened_at_ms)
            .execute(self.writer.pool())
            .await
            .map_err(map_sqlx_err)?;

            let row = sqlx::query(
                "SELECT id, path, name, common_dir, is_pinned, last_opened_at, created_at
                 FROM repos WHERE path = ?1",
            )
            .bind(&path_str)
            .fetch_one(self.writer.pool())
            .await
            .map_err(map_sqlx_err)?;

            Ok(RecentRepo {
                id: row.try_get("id").map_err(map_sqlx_err)?,
                path: PathBuf::from(row.try_get::<String, _>("path").map_err(map_sqlx_err)?),
                name: row.try_get("name").map_err(map_sqlx_err)?,
                common_dir: row
                    .try_get::<Option<String>, _>("common_dir")
                    .map_err(map_sqlx_err)?
                    .map(PathBuf::from),
                is_pinned: row.try_get::<i64, _>("is_pinned").map_err(map_sqlx_err)? != 0,
                last_opened_at: row.try_get("last_opened_at").map_err(map_sqlx_err)?,
                created_at: row.try_get("created_at").map_err(map_sqlx_err)?,
            })
        })
    }

    fn list_recent_repos(&self) -> Result<Vec<RecentRepo>> {
        self.with_sync_reader(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, path, name, common_dir, is_pinned, last_opened_at, created_at
                 FROM repos
                 ORDER BY is_pinned DESC, COALESCE(last_opened_at, created_at) DESC, name ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                let path: String = row.get(1)?;
                let common_dir: Option<String> = row.get(3)?;
                let is_pinned: i64 = row.get(4)?;
                Ok(RecentRepo {
                    id: row.get(0)?,
                    path: PathBuf::from(path),
                    name: row.get(2)?,
                    common_dir: common_dir.map(PathBuf::from),
                    is_pinned: is_pinned != 0,
                    last_opened_at: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })?;
            rows.collect()
        })
    }

    fn set_repo_pinned(&self, repo_id: i64, pinned: bool) -> Result<()> {
        let flag: i64 = i64::from(pinned);
        smol::block_on(async {
            sqlx::query("UPDATE repos SET is_pinned = ?1 WHERE id = ?2")
                .bind(flag)
                .bind(repo_id)
                .execute(self.writer.pool())
                .await
                .map_err(map_sqlx_err)?;
            Ok(())
        })
    }

    fn remove_recent_repo(&self, repo_id: i64) -> Result<()> {
        smol::block_on(async {
            sqlx::query("DELETE FROM repos WHERE id = ?1")
                .bind(repo_id)
                .execute(self.writer.pool())
                .await
                .map_err(map_sqlx_err)?;
            Ok(())
        })
    }

    fn load_repo_ui_state(&self, repo_id: i64) -> Result<RepoUiState> {
        let maybe = self.with_sync_reader(|conn| {
            conn.query_row(
                "SELECT selected_ref, selected_commit, sidebar_json, layout_json
                 FROM repo_state WHERE repo_id = ?1",
                params![repo_id],
                |row| {
                    Ok(RepoUiState {
                        repo_id,
                        selected_ref: row.get(0)?,
                        selected_commit: row.get(1)?,
                        sidebar_json: row.get(2)?,
                        layout_json: row.get(3)?,
                    })
                },
            )
            .optional()
        })?;
        Ok(maybe.unwrap_or_else(|| RepoUiState::empty(repo_id)))
    }

    fn save_repo_ui_state(&self, state: &RepoUiState, updated_at_ms: i64) -> Result<()> {
        smol::block_on(async {
            sqlx::query(
                "INSERT INTO repo_state (repo_id, selected_ref, selected_commit, sidebar_json, layout_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(repo_id) DO UPDATE SET
                   selected_ref = excluded.selected_ref,
                   selected_commit = excluded.selected_commit,
                   sidebar_json = excluded.sidebar_json,
                   layout_json = excluded.layout_json,
                   updated_at = excluded.updated_at",
            )
            .bind(state.repo_id)
            .bind(&state.selected_ref)
            .bind(&state.selected_commit)
            .bind(&state.sidebar_json)
            .bind(&state.layout_json)
            .bind(updated_at_ms)
            .execute(self.writer.pool())
            .await
            .map_err(map_sqlx_err)?;
            Ok(())
        })
    }

    fn load_session_tabs(&self) -> Result<SessionTabsState> {
        let raw: Option<String> = self.with_sync_reader(|conn| {
            conn.query_row(
                "SELECT value_json FROM app_state WHERE key = ?1",
                params![OPEN_TABS_KEY],
                |row| row.get(0),
            )
            .optional()
        })?;

        match raw {
            Some(json) => serde_json::from_str(&json).map_err(|err| Error::Storage {
                message: format!("invalid session tabs JSON in app_state: {err}"),
            }),
            None => Ok(SessionTabsState::default()),
        }
    }

    fn save_session_tabs(&self, tabs: &SessionTabsState, updated_at_ms: i64) -> Result<()> {
        let json = serde_json::to_string(tabs).map_err(|err| Error::Storage {
            message: format!("failed to serialize session tabs: {err}"),
        })?;
        smol::block_on(async {
            sqlx::query(
                "INSERT INTO app_state (key, value_json, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET
                   value_json = excluded.value_json,
                   updated_at = excluded.updated_at",
            )
            .bind(OPEN_TABS_KEY)
            .bind(&json)
            .bind(updated_at_ms)
            .execute(self.writer.pool())
            .await
            .map_err(map_sqlx_err)?;
            Ok(())
        })
    }

    fn record_command_usage(&self, command_id: &str, used_at_ms: i64) -> Result<CommandUsage> {
        smol::block_on(async {
            sqlx::query(
                "INSERT INTO command_usage (command_id, use_count, last_used_at)
                 VALUES (?1, 1, ?2)
                 ON CONFLICT(command_id) DO UPDATE SET
                   use_count = command_usage.use_count + 1,
                   last_used_at = excluded.last_used_at",
            )
            .bind(command_id)
            .bind(used_at_ms)
            .execute(self.writer.pool())
            .await
            .map_err(map_sqlx_err)?;

            let row = sqlx::query(
                "SELECT command_id, use_count, last_used_at
                 FROM command_usage WHERE command_id = ?1",
            )
            .bind(command_id)
            .fetch_one(self.writer.pool())
            .await
            .map_err(map_sqlx_err)?;

            let count: i64 = row.try_get("use_count").map_err(map_sqlx_err)?;
            Ok(CommandUsage {
                command_id: row.try_get("command_id").map_err(map_sqlx_err)?,
                use_count: count.max(0) as u64,
                last_used_at: row.try_get("last_used_at").map_err(map_sqlx_err)?,
            })
        })
    }

    fn list_command_usage(&self) -> Result<Vec<CommandUsage>> {
        self.with_sync_reader(|conn| {
            let mut stmt = conn.prepare(
                "SELECT command_id, use_count, last_used_at
                 FROM command_usage
                 ORDER BY use_count DESC, last_used_at DESC",
            )?;
            let rows = stmt.query_map([], |row| {
                let count: i64 = row.get(1)?;
                Ok(CommandUsage {
                    command_id: row.get(0)?,
                    use_count: count.max(0) as u64,
                    last_used_at: row.get(2)?,
                })
            })?;
            rows.collect()
        })
    }
}

impl HistoryCacheStore for SqliteStore {
    fn load_blame(&self, key: &BlameKey<'_>, now: i64) -> Result<Option<Vec<BlameBlock>>> {
        smol::block_on(async {
            let data: Option<Vec<u8>> = sqlx::query_scalar(
                "UPDATE blame_cache SET last_used_at = ?1
                 WHERE repo_id = ?2 AND path = ?3 AND rev = ?4 AND options_hash = ?5 AND blob_oid = ?6
                 RETURNING result_blob")
                .bind(now).bind(key.repo_id).bind(&key.spec.path).bind(key.spec.at.as_bytes())
                .bind(i64::from(key.spec.ignore_whitespace)).bind(key.blob.as_bytes())
                .fetch_optional(self.writer.pool()).await.map_err(map_sqlx_err)?;
            // Old or corrupt metadata is a cache miss, not a broken file view.
            Ok(data.and_then(|bytes| serde_json::from_slice(&bytes).ok()))
        })
    }

    fn save_blame(&self, key: &BlameKey<'_>, blocks: &[BlameBlock], now: i64) -> Result<()> {
        let data = serde_json::to_vec(blocks).map_err(|e| Error::Storage {
            message: e.to_string(),
        })?;
        smol::block_on(async {
            sqlx::query(
                "INSERT OR REPLACE INTO blame_cache
                (repo_id, path, rev, options_hash, blob_oid, result_blob, computed_at, last_used_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            )
            .bind(key.repo_id)
            .bind(&key.spec.path)
            .bind(key.spec.at.as_bytes())
            .bind(i64::from(key.spec.ignore_whitespace))
            .bind(key.blob.as_bytes())
            .bind(data)
            .bind(now)
            .execute(self.writer.pool())
            .await
            .map_err(map_sqlx_err)?;
            Ok(())
        })
    }

    fn load_cached_refs(&self, repo_id: i64) -> Result<Vec<Ref>> {
        smol::block_on(async {
            let rows = sqlx::query(
                "SELECT name, kind, target, upstream, ahead, behind
                 FROM ref_cache WHERE repo_id = ?1
                 ORDER BY name ASC",
            )
            .bind(repo_id)
            .fetch_all(&self.read_pool)
            .await
            .map_err(map_sqlx_err)?;

            let mut out = Vec::with_capacity(rows.len());
            for row in rows {
                let full_name: String = row.try_get("name").map_err(map_sqlx_err)?;
                let kind_raw: String = row.try_get("kind").map_err(map_sqlx_err)?;
                let target_bytes: Vec<u8> = row.try_get("target").map_err(map_sqlx_err)?;
                let upstream: Option<String> = row.try_get("upstream").map_err(map_sqlx_err)?;
                let ahead: Option<i64> = row.try_get("ahead").map_err(map_sqlx_err)?;
                let behind: Option<i64> = row.try_get("behind").map_err(map_sqlx_err)?;

                let (kind, is_head) = decode_ref_kind(&kind_raw);
                let short_name = derive_short_ref_name(&full_name);
                out.push(Ref {
                    full_name,
                    short_name,
                    kind,
                    target: CommitId::from_bytes(&target_bytes)?,
                    is_head,
                    upstream,
                    ahead: ahead.map(|v| v.max(0) as u32),
                    behind: behind.map(|v| v.max(0) as u32),
                });
            }
            Ok(out)
        })
    }

    fn save_cached_refs(&self, repo_id: i64, refs: &[Ref]) -> Result<()> {
        smol::block_on(async {
            let mut tx = self.writer.pool().begin().await.map_err(map_sqlx_err)?;
            sqlx::query("DELETE FROM ref_cache WHERE repo_id = ?1")
                .bind(repo_id)
                .execute(&mut *tx)
                .await
                .map_err(map_sqlx_err)?;
            tx.commit().await.map_err(map_sqlx_err)?;

            for chunk in refs.chunks(MAX_WRITE_BATCH_ROWS) {
                let mut batch_tx = self.writer.pool().begin().await.map_err(map_sqlx_err)?;
                for r in chunk {
                    sqlx::query(
                        "INSERT OR REPLACE INTO ref_cache
                         (repo_id, name, kind, target, upstream, ahead, behind)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    )
                    .bind(repo_id)
                    .bind(&r.full_name)
                    .bind(encode_ref_kind(r.kind, r.is_head))
                    .bind(r.target.as_bytes())
                    .bind(&r.upstream)
                    .bind(r.ahead.map(i64::from))
                    .bind(r.behind.map(i64::from))
                    .execute(&mut *batch_tx)
                    .await
                    .map_err(map_sqlx_err)?;
                }
                batch_tx.commit().await.map_err(map_sqlx_err)?;
            }
            Ok(())
        })
    }

    fn load_graph_snapshot(
        &self,
        repo_id: i64,
        scope: &str,
    ) -> Result<Option<CachedGraphSnapshot>> {
        smol::block_on(async {
            let row = sqlx::query(
                "SELECT fingerprint, oids, created_at
                 FROM graph_snapshot
                 WHERE repo_id = ?1 AND scope = ?2",
            )
            .bind(repo_id)
            .bind(scope)
            .fetch_optional(&self.read_pool)
            .await
            .map_err(map_sqlx_err)?;

            let Some(row) = row else {
                return Ok(None);
            };

            let fingerprint: Vec<u8> = row.try_get("fingerprint").map_err(map_sqlx_err)?;
            let oids_blob: Vec<u8> = row.try_get("oids").map_err(map_sqlx_err)?;
            let created_at: i64 = row.try_get("created_at").map_err(map_sqlx_err)?;

            let oid_len = self.detect_repo_oid_len(repo_id, &oids_blob).await?;
            let oids = decode_oid_list(&oids_blob, oid_len)?;

            Ok(Some(CachedGraphSnapshot {
                repo_id,
                scope: scope.to_string(),
                fingerprint,
                oids,
                created_at,
            }))
        })
    }

    fn save_graph_snapshot(&self, snapshot: &CachedGraphSnapshot) -> Result<()> {
        let oids_blob = encode_oid_list(&snapshot.oids);
        smol::block_on(async {
            sqlx::query(
                "INSERT INTO graph_snapshot (repo_id, scope, fingerprint, oids, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(repo_id, scope) DO UPDATE SET
                   fingerprint = excluded.fingerprint,
                   oids = excluded.oids,
                   created_at = excluded.created_at",
            )
            .bind(snapshot.repo_id)
            .bind(&snapshot.scope)
            .bind(&snapshot.fingerprint)
            .bind(&oids_blob)
            .bind(snapshot.created_at)
            .execute(self.writer.pool())
            .await
            .map_err(map_sqlx_err)?;
            Ok(())
        })
    }

    fn load_cached_commits(&self, repo_id: i64, oids: &[CommitId]) -> Result<Vec<CommitSummary>> {
        if oids.is_empty() {
            return Ok(Vec::new());
        }

        smol::block_on(async {
            let mut by_id = HashMap::with_capacity(oids.len());
            // SQLite limits host parameters per query (commonly 999 or 32766); chunk at 400.
            for chunk in oids.chunks(400) {
                let mut placeholders = String::with_capacity(chunk.len() * 3);
                for idx in 0..chunk.len() {
                    if idx > 0 {
                        placeholders.push(',');
                    }
                    placeholders.push('?');
                }
                let sql = format!(
                    "SELECT oid, parents, author_name, author_email, participants, author_time, committer_time, summary
                     FROM commit_cache
                     WHERE repo_id = ? AND participants IS NOT NULL AND oid IN ({placeholders})"
                );

                let mut query = sqlx::query(AssertSqlSafe(sql)).bind(repo_id);
                for id in chunk {
                    query = query.bind(id.as_bytes());
                }

                let rows = query
                    .fetch_all(&self.read_pool)
                    .await
                    .map_err(map_sqlx_err)?;

                for row in rows {
                    let oid_bytes: Vec<u8> = row.try_get("oid").map_err(map_sqlx_err)?;
                    let parents_bytes: Vec<u8> = row.try_get("parents").map_err(map_sqlx_err)?;
                    let id = CommitId::from_bytes(&oid_bytes)?;
                    let parents = decode_oid_list(&parents_bytes, id.byte_len())?;
                    let commit = CommitSummary {
                        id,
                        parents,
                        author_name: row.try_get("author_name").map_err(map_sqlx_err)?,
                        author_email: row.try_get("author_email").map_err(map_sqlx_err)?,
                        other_participants: serde_json::from_str(
                            row.try_get("participants").map_err(map_sqlx_err)?,
                        )
                        .map_err(|e| Error::Storage {
                            message: e.to_string(),
                        })?,
                        author_time: row.try_get("author_time").map_err(map_sqlx_err)?,
                        committer_time: row.try_get("committer_time").map_err(map_sqlx_err)?,
                        summary: row.try_get("summary").map_err(map_sqlx_err)?,
                    };
                    by_id.insert(id, commit);
                }
            }

            // Preserve the caller's exact topological display order.
            Ok(oids
                .iter()
                .filter_map(|id| by_id.get(id).cloned())
                .collect())
        })
    }

    fn upsert_cached_commits(
        &self,
        repo_id: i64,
        commits: &[CommitSummary],
        walk_epoch: i64,
    ) -> Result<()> {
        if commits.is_empty() {
            return Ok(());
        }

        smol::block_on(async {
            for chunk in commits.chunks(MAX_WRITE_BATCH_ROWS) {
                let mut tx = self.writer.pool().begin().await.map_err(map_sqlx_err)?;
                for c in chunk {
                    let parents_blob = encode_oid_list(&c.parents);
                    sqlx::query(
                        "INSERT INTO commit_cache
                         (repo_id, oid, parents, author_name, author_email, author_time, committer_time, summary, walk_epoch, participants)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                         ON CONFLICT(repo_id, oid) DO UPDATE SET
                           participants = excluded.participants, walk_epoch = excluded.walk_epoch",
                    )
                    .bind(repo_id)
                    .bind(c.id.as_bytes())
                    .bind(&parents_blob)
                    .bind(&c.author_name)
                    .bind(&c.author_email)
                    .bind(c.author_time)
                    .bind(c.committer_time)
                    .bind(&c.summary)
                    .bind(walk_epoch)
                    .bind(serde_json::to_string(&c.other_participants).map_err(|e| Error::Storage { message: e.to_string() })?)
                    .execute(&mut *tx)
                    .await
                    .map_err(map_sqlx_err)?;
                }
                tx.commit().await.map_err(map_sqlx_err)?;
            }
            Ok(())
        })
    }

    fn prune_stale_commits(&self, repo_id: i64, min_walk_epoch: i64) -> Result<u64> {
        smol::block_on(async {
            let res =
                sqlx::query("DELETE FROM commit_cache WHERE repo_id = ?1 AND walk_epoch < ?2")
                    .bind(repo_id)
                    .bind(min_walk_epoch)
                    .execute(self.writer.pool())
                    .await
                    .map_err(map_sqlx_err)?;
            Ok(res.rows_affected())
        })
    }

    fn clear_repo_caches(&self, repo_id: i64) -> Result<()> {
        smol::block_on(async {
            let mut tx = self.writer.pool().begin().await.map_err(map_sqlx_err)?;
            for table in ["commit_cache", "ref_cache", "graph_snapshot", "blame_cache"] {
                let sql = format!("DELETE FROM {table} WHERE repo_id = ?1");
                sqlx::query(AssertSqlSafe(sql))
                    .bind(repo_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(map_sqlx_err)?;
            }
            tx.commit().await.map_err(map_sqlx_err)?;
            Ok(())
        })
    }
}

impl SqliteStore {
    async fn detect_repo_oid_len(&self, repo_id: i64, oids_blob: &[u8]) -> Result<usize> {
        if oids_blob.is_empty() {
            return Ok(CommitId::SHA1_LEN);
        }
        let div20 = oids_blob.len().is_multiple_of(CommitId::SHA1_LEN);
        let div32 = oids_blob.len().is_multiple_of(CommitId::SHA256_LEN);
        match (div20, div32) {
            (true, false) => Ok(CommitId::SHA1_LEN),
            (false, true) => Ok(CommitId::SHA256_LEN),
            (true, true) => {
                let row = sqlx::query(
                    "SELECT length(oid) AS len FROM commit_cache WHERE repo_id = ?1 LIMIT 1",
                )
                .bind(repo_id)
                .fetch_optional(&self.read_pool)
                .await
                .map_err(map_sqlx_err)?;
                let detected = row
                    .and_then(|r| r.try_get::<i64, _>("len").ok())
                    .map(|v| v as usize)
                    .filter(|&v| v == CommitId::SHA1_LEN || v == CommitId::SHA256_LEN)
                    .unwrap_or(CommitId::SHA1_LEN);
                Ok(detected)
            }
            (false, false) => Err(Error::Storage {
                message: format!(
                    "invalid graph_snapshot.oids byte length {}",
                    oids_blob.len()
                ),
            }),
        }
    }
}

fn map_sqlx_err(err: sqlx::Error) -> Error {
    Error::Storage {
        message: err.to_string(),
    }
}

fn map_rusqlite_err(err: rusqlite::Error) -> Error {
    Error::Storage {
        message: err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::borrow::Cow;

    fn sample_oid(byte: u8) -> CommitId {
        CommitId::from_bytes(&[byte; 20]).unwrap()
    }

    #[test]
    fn rusqlite_connection_rejects_writes_with_sqlite_readonly() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("better-git.db")).unwrap();

        let guard = store.sync_reader.lock().unwrap();
        let err = guard
            .execute(
                "INSERT INTO app_state (key, value_json, updated_at) VALUES ('k', '{}', 1)",
                [],
            )
            .expect_err("rusqlite connection must reject writes");

        match err {
            rusqlite::Error::SqliteFailure(ffi_err, _) => {
                assert_eq!(ffi_err.code, rusqlite::ErrorCode::ReadOnly);
            }
            other => panic!("expected SQLITE_READONLY, got {other:?}"),
        }
    }

    #[test]
    fn runs_migrations_on_empty_db_and_upgrades_from_0001_to_0002() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("upgrade.db");

        // Simulate previous release having only 0001_app.sql applied.
        smol::block_on(async {
            let opts = base_sqlx_options(&db_path).create_if_missing(true);
            let pool = SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(opts)
                .await
                .unwrap();
            let v1_only = Migrator {
                migrations: Cow::Owned(vec![MIGRATOR.migrations[0].clone()]),
                ..Migrator::DEFAULT
            };
            v1_only.run(&pool).await.unwrap();
            sqlx::query(
                "INSERT INTO app_state (key, value_json, updated_at) VALUES ('open_tabs', '{\"open_paths\":[\"/tmp/a\"],\"active_path\":\"/tmp/a\"}', 42)",
            )
            .execute(&pool)
            .await
            .unwrap();
            pool.close().await;
        });

        // Opening SqliteStore must upgrade to 0002 while preserving 0001 data.
        let store = SqliteStore::open(&db_path).unwrap();
        let tabs = store.load_session_tabs().unwrap();
        assert_eq!(tabs.open_paths, vec![PathBuf::from("/tmp/a")]);
        assert_eq!(tabs.active_path, Some(PathBuf::from("/tmp/a")));

        // Verify 0002 cache tables exist and work.
        let handle = RepoHandle {
            workdir: PathBuf::from("/tmp/a"),
            common_dir: PathBuf::from("/tmp/a/.git"),
        };
        let repo = store.upsert_recent_repo(&handle, 100).unwrap();
        assert!(store.load_cached_refs(repo.id).unwrap().is_empty());
    }

    #[test]
    fn blame_cache_requires_matching_blob_and_options_and_expires() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("better-git.db");
        let store = SqliteStore::open(&path).unwrap();
        let handle = RepoHandle {
            workdir: dir.path().join("demo"),
            common_dir: dir.path().join("demo/.git"),
        };
        let repo_id = store.upsert_recent_repo(&handle, 1_000).unwrap().id;
        let spec = app_core::op::history::BlameSpec {
            at: sample_oid(1),
            path: "[example]".into(),
            ignore_whitespace: false,
        };
        let mut key = BlameKey {
            repo_id,
            spec: &spec,
            blob: sample_oid(2),
        };
        store.save_blame(&key, &[], 1_000).unwrap();
        assert_eq!(store.load_blame(&key, 2_000).unwrap(), Some(vec![]));
        key.blob = sample_oid(3);
        assert!(store.load_blame(&key, 3_000).unwrap().is_none());
        key.blob = sample_oid(2);
        let ignore = app_core::op::history::BlameSpec {
            ignore_whitespace: true,
            ..spec.clone()
        };
        key.spec = &ignore;
        assert!(store.load_blame(&key, 3_000).unwrap().is_none());
        drop(store);
        let store = SqliteStore::open(&path).unwrap();
        key.spec = &spec;
        assert!(store.load_blame(&key, 4_000).unwrap().is_none());
    }

    #[test]
    fn round_trips_repos_caches_snapshots_and_preserves_display_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("better-git.db")).unwrap();

        let handle = RepoHandle {
            workdir: dir.path().join("demo-repo"),
            common_dir: dir.path().join("demo-repo/.git"),
        };
        let rec = store.upsert_recent_repo(&handle, 1_000).unwrap();
        assert_eq!(rec.name, "demo-repo");
        assert!(!rec.is_pinned);

        store.set_repo_pinned(rec.id, true).unwrap();
        let listed = store.list_recent_repos().unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].is_pinned);

        // Command usage frecency persistence
        let u1 = store
            .record_command_usage("workspace.changes", 2_000)
            .unwrap();
        assert_eq!(u1.use_count, 1);
        let u2 = store
            .record_command_usage("workspace.changes", 3_000)
            .unwrap();
        assert_eq!(u2.use_count, 2);

        // Refs round trip including HEAD local branch marker
        let c_tip = sample_oid(0xaa);
        let c_root = sample_oid(0x11);
        let refs = vec![Ref {
            full_name: "refs/heads/main".to_string(),
            short_name: "main".to_string(),
            kind: RefKind::LocalBranch,
            target: c_tip,
            is_head: true,
            upstream: Some("origin/main".to_string()),
            ahead: Some(2),
            behind: Some(1),
        }];
        store.save_cached_refs(rec.id, &refs).unwrap();
        let loaded_refs = store.load_cached_refs(rec.id).unwrap();
        assert_eq!(loaded_refs, refs);

        // Commits & snapshot display order (tip 0xaa BEFORE root 0x11, opposite of byte sort)
        let commits = vec![
            CommitSummary {
                id: c_tip,
                parents: vec![c_root],
                author_name: "Alice".to_string(),
                author_email: "alice@example.com".to_string(),
                other_participants: vec![app_core::model::CommitParticipant {
                    name: "Bob".into(),
                    email: "bob@example.com".into(),
                }],
                author_time: 200,
                committer_time: 200,
                summary: "Tip commit".to_string(),
            },
            CommitSummary {
                id: c_root,
                parents: Vec::new(),
                author_name: "Alice".to_string(),
                author_email: "alice@example.com".to_string(),
                other_participants: vec![],
                author_time: 100,
                committer_time: 100,
                summary: "Initial commit".to_string(),
            },
        ];
        store.upsert_cached_commits(rec.id, &commits, 10).unwrap();
        let snap = CachedGraphSnapshot {
            repo_id: rec.id,
            scope: "all".to_string(),
            fingerprint: vec![1, 2, 3, 4],
            oids: vec![c_tip, c_root],
            created_at: 10,
        };
        store.save_graph_snapshot(&snap).unwrap();

        let loaded_snap = store
            .load_graph_snapshot(rec.id, "all")
            .unwrap()
            .expect("snapshot exists");
        assert_eq!(loaded_snap.oids, vec![c_tip, c_root]);

        let loaded_commits = store
            .load_cached_commits(rec.id, &loaded_snap.oids)
            .unwrap();
        assert_eq!(loaded_commits, commits);

        // 0002 entries have no participant metadata. Force a walk, then check
        // that its upsert backfills even previously cached immutable OIDs.
        smol::block_on(
            sqlx::query("UPDATE commit_cache SET participants = NULL").execute(store.writer.pool()),
        )
        .unwrap();
        assert!(
            store
                .load_cached_commits(rec.id, &loaded_snap.oids)
                .unwrap()
                .is_empty()
        );
        store.upsert_cached_commits(rec.id, &commits, 11).unwrap();
        assert_eq!(
            store
                .load_cached_commits(rec.id, &loaded_snap.oids)
                .unwrap(),
            commits
        );

        // Removing repo cascades to caches
        store.remove_recent_repo(rec.id).unwrap();
        assert!(store.list_recent_repos().unwrap().is_empty());
        assert!(store.load_cached_refs(rec.id).unwrap().is_empty());
    }
}
