# 04 · Storage model

> Version 0.1 draft · 2026-12-11 · Status: under review
>
> Related documents: [Product requirements](01-product-requirements.md) · [Architecture](02-architecture.md) · [UI design](03-ui-design.md) · [Roadmap](05-roadmap.md)
> The schema will evolve with the milestones. This document is the initial design of the two migrations 0001 and 0002.

## 1. Data classification and principles

| Data | Location | Reason |
|---|---|---|
| User preferences | `settings.toml` | Users edit it by hand; it has to be readable and portable |
| Application state and caches | `better-git.db` (SQLite) | Written automatically by the program and changes frequently |
| Remote credentials | git's credential helper | No need to reimplement it; on macOS that is the keychain |

Four principles:

1. **Caches can be cleared at any time.** Clearing them changes nothing except speed.
2. **There is only one writer.** This is guaranteed by how connections are opened, not by convention.
3. **The interface thread never touches storage.** All reads and writes happen in the background.
4. **Preferences and state are kept apart.** What the user changes deliberately goes in TOML; what the program records automatically goes in SQLite.

## 2. File locations

Layout for new installations on macOS:

```
~/Library/Application Support/Better Git/
├── settings.toml        User preferences
├── keymap.json          The user's key binding overrides (optional)
├── themes/              User themes (optional)
└── better-git.db        SQLite database (with -wal and -shm)

~/Library/Logs/Better Git/
└── better-git.log       Log
```

- The database lives in Application Support rather than Caches because it also holds the user's application state (recent repositories, layouts).
- When the Better Git data directory is absent, Better Git uses the existing Grove data directory if available. It opens an existing `grove.db` in place when `better-git.db` is absent. Logs go to the Better Git log directory.
- Paths are computed by `directories`. Paths on Linux and Windows are not guaranteed in v0.1; they are measured and recorded in M0.

## 3. SQLite

### 3.1 Connection rules

| Connection | Library | Purpose | Count | How it is opened |
|---|---|---|---|---|
| Write | sqlx | Migrations and all writes | 1 | `SqlitePool` with `max_connections = 1` |
| Read, asynchronous | sqlx | Queries at runtime | 2 to 4 | `SqlitePool`, with `PRAGMA query_only = ON` set on the connections |
| Read, synchronous | rusqlite | A few reads on the startup path | 1 | `SQLITE_OPEN_READ_ONLY` |

- The rusqlite connection is read-only by construction. Any attempt to write returns `SQLITE_READONLY`, and a test guarantees this.
- The write connection may appear in exactly one place inside `store`. Every new write has to go through it.
- Large writes are committed in batches of no more than 5,000 rows.

### 3.2 PRAGMAs

Set on every connection when it is established:

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous  = NORMAL;
PRAGMA busy_timeout = 5000;
PRAGMA foreign_keys = ON;
```

WAL lets reads proceed without blocking writes. `busy_timeout` is a last line of defense and should never trigger under normal conditions.

### 3.3 Migrations

- Only `sqlx::migrate!` is used. Migration files live in `migrations/` at the repository root and are named like `0001_app.sql`.
- Published migrations are append-only and are never modified.
- When the application starts, migrations run as soon as the write connection is ready, before any other connection is opened.
- Tests cover two cases: running every migration on an empty database, and upgrading a database from the previous release.

### 3.4 Schema

#### 0001_app.sql

```sql
CREATE TABLE repos (
  id             INTEGER PRIMARY KEY,
  path           TEXT    NOT NULL UNIQUE,             -- normalized absolute path
  name           TEXT    NOT NULL,
  common_dir     TEXT,                                -- git common dir, shared between worktrees
  is_pinned      INTEGER NOT NULL DEFAULT 0 CHECK (is_pinned IN (0, 1)),
  last_opened_at INTEGER,                             -- Unix milliseconds
  created_at     INTEGER NOT NULL
) STRICT;

CREATE TABLE repo_state (                             -- interface state of one repository
  repo_id         INTEGER PRIMARY KEY REFERENCES repos(id) ON DELETE CASCADE,
  selected_ref    TEXT,
  selected_commit TEXT,
  sidebar_json    TEXT    NOT NULL DEFAULT '{}',      -- which groups are expanded, the filter text
  layout_json     TEXT    NOT NULL DEFAULT '{}',      -- panel layout
  updated_at      INTEGER NOT NULL
) STRICT;

CREATE TABLE app_state (                              -- global key-value state
  key        TEXT PRIMARY KEY,
  value_json TEXT    NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;

CREATE TABLE command_usage (                          -- ranking input for the command palette
  command_id   TEXT PRIMARY KEY,
  use_count    INTEGER NOT NULL DEFAULT 0,
  last_used_at INTEGER NOT NULL
) STRICT;
```

Keys of `app_state`: `window.bounds`, `window.tabs` (tab order and the active tab), `ui.zoom`.

#### 0002_cache.sql

```sql
CREATE TABLE commit_cache (                           -- parsed commit data, immutable by OID
  repo_id        INTEGER NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
  oid            BLOB    NOT NULL,                    -- raw OID bytes, 20 or 32 bytes
  parents        BLOB    NOT NULL,                    -- parent OIDs concatenated in order
  author_name    TEXT    NOT NULL,
  author_email   TEXT    NOT NULL,
  author_time    INTEGER NOT NULL,                    -- Unix seconds
  committer_time INTEGER NOT NULL,                    -- Unix seconds
  summary        TEXT    NOT NULL,
  walk_epoch     INTEGER NOT NULL,                    -- the walk that last saw this commit
  PRIMARY KEY (repo_id, oid)
) STRICT;

CREATE INDEX idx_commit_cache_time
  ON commit_cache (repo_id, committer_time DESC);

CREATE TABLE ref_cache (                              -- snapshot of the refs
  repo_id  INTEGER NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
  name     TEXT    NOT NULL,                          -- for example refs/heads/main
  kind     TEXT    NOT NULL,                          -- local, remote, tag, other
  target   BLOB    NOT NULL,
  upstream TEXT,
  ahead    INTEGER,
  behind   INTEGER,
  PRIMARY KEY (repo_id, name)
) STRICT;

CREATE TABLE graph_snapshot (                         -- display order of the commit graph
  repo_id     INTEGER NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
  scope       TEXT    NOT NULL,                       -- walk scope: all, current, or a specific ref
  fingerprint BLOB    NOT NULL,                       -- digest of the ref set and the sort options
  oids        BLOB    NOT NULL,                       -- OIDs in display order
  created_at  INTEGER NOT NULL,
  PRIMARY KEY (repo_id, scope)
) STRICT;

CREATE TABLE blame_cache (
  repo_id      INTEGER NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
  path         TEXT    NOT NULL,
  rev          BLOB    NOT NULL,
  options_hash INTEGER NOT NULL,                      -- hash of options such as ignore whitespace
  blob_oid     BLOB    NOT NULL,                      -- OID of the file content, used for validation
  result_blob  BLOB    NOT NULL,                      -- serialized blame result
  computed_at  INTEGER NOT NULL,
  last_used_at INTEGER NOT NULL,
  PRIMARY KEY (repo_id, path, rev, options_hash)
) STRICT;
```

#### 0003_commit_participants.sql

`commit_cache.participants` stores the additional co-authors and distinct committer as a JSON array of names and emails. A `NULL` value marks an old cache entry for backfilling on the next walk. Avatar images are cached only in memory.

All tables are `STRICT`. Timestamps are always integers: milliseconds for application state, seconds for times that come from git.

### 3.5 Cache lifecycle

**commit_cache**

- Commit content is immutable by OID, so the cache never becomes invalid; it only expires.
- During a full walk, each row carries the `walk_epoch` of that walk. When the walk ends, rows with an older epoch are deleted.
- The cache of a repository not opened for 90 days is deleted entirely.

**ref_cache and graph_snapshot**

- Together they deliver "visible within 500ms when reopening".
- After the repository is opened, the real refs are read and a fingerprint is computed. When the fingerprint matches `graph_snapshot`, the cached order is used directly.
- When it does not match, the old snapshot is rendered first and marked "Updating…", then replaced once the background recomputation finishes.
- `ref_cache` is replaced in full on every refresh.

**blame_cache**

- On a hit, `blob_oid` is used to check whether the file content has changed.
- Entries unused for 30 days are deleted at startup.

**Capacity**

- A repository with 100,000 commits takes about 15MB of cache.
- The global limit is 2,000,000 commits. Beyond that, the cache of the least recently opened repository is evicted.
- The settings offer "Clear cache", which empties the four cache tables and runs `VACUUM`.

### 3.6 Query conventions

- SQL always uses bound parameters; strings are never concatenated into it.
- Queries are checked at runtime (`sqlx::query`, `query_as`), not with the compile-time macros, so that builds do not depend on a database file.
- The display order of the commit graph is computed in memory by `core`. The role of `commit_cache` is to avoid parsing commit objects again:
  - When a repository is opened, all of its `(oid, parents)` rows are read at once and used for ordering.
  - Summaries of visible rows are queried in batches by OID.
- "Read all parents" is on the critical path of opening a repository. It is benchmarked in M1 with a target of no more than 100ms.

### 3.7 Startup sequence

1. Read `settings.toml`.
2. Open the sqlx write connection and run migrations.
3. Open the sqlx read connections and the rusqlite read-only connection.
4. Use rusqlite to read `app_state` and `repos`, and restore the window and tabs.
5. Show the window.

## 4. Preferences file

### 4.1 What goes where

| `settings.toml` | `better-git.db` |
|---|---|
| Appearance, density, fonts | Recently opened repositories |
| Default Git behavior | Window position and tabs |
| Default diff options | Layout and selection per repository |
| Key binding preset | Command usage counts |
| Log level | Commit cache |

The test: what a user would edit by hand in a text editor goes in TOML; what the program records automatically goes in SQLite.

### 4.2 Complete example

Every key has a default. When the file does not exist, all defaults apply.

```toml
[appearance]
mode = "system"              # system | light | dark
theme_light = "Better Git Light"
theme_dark = "Better Git Dark"
density = "comfortable"      # comfortable | compact
code_font_size = 12
translucency = true

[general]
language = "system"          # system | en-US | …; locale list undecided
reopen_tabs = true           # restore the previous tabs at startup
confirm_discard = true

[git]
history_avatars = false      # opt in to GitHub avatar requests for History
fetch_on_open = true
prune_on_fetch = false
default_pull = "merge"       # merge | rebase | ff_only
force_with_lease = true

[diff]
layout = "side_by_side"      # side_by_side | unified
scope = "all"                # all | unstaged | staged
ignore_whitespace = "none"   # none | changes | eol | all
context_lines = 3
tab_width = 4
word_wrap = false
syntax_highlight = true

[advanced]
log_level = "info"
```

### 4.3 Writing rules

- Writing preserves comments, blank lines, and unknown keys added by the user.
- Unknown keys are kept as they are and noted once in the log. This lets configuration files from older and newer versions coexist.
- When the file is corrupt, it is not overwritten. Better Git starts with the default values and tells the user.

## 5. Credentials

Better Git stores no credentials itself and leaves all of them to git.

| Situation | Handling |
|---|---|
| HTTPS | Handled by git's credential helper. On macOS the default is osxkeychain |
| SSH | Handled by the system ssh. ssh-agent is recommended |
| User input needed | `GIT_ASKPASS` and `SSH_ASKPASS` point to Better Git's own helper entry point, and Better Git shows a dialog |
| Credential management in the settings | Shows the helper currently in effect; offers "Update credentials" and "Remove credentials", which call `git credential approve` and `git credential reject` |

The helper entry point talks to the running Better Git through a local socket. The dialog is designed in M3.

## 6. Privacy and cleanup

| Storage | What is recorded | What is never recorded |
|---|---|---|
| `better-git.db` | Repository paths, interface state, commit metadata (author, time, summary), blame results | File contents, credentials |
| `settings.toml` | Preferences | — |
| Logs | Operations and errors | Credentials, file contents |

The settings offer three actions: clear the cache; remove a repository from the list (which also deletes its interface state and cache); and show the data directory in Finder.

## 7. Test checklist

| Test | Assertion |
|---|---|
| Migration | Both an empty database and a database from an older version upgrade to the latest |
| Read-only | Writing through the rusqlite connection returns `SQLITE_READONLY` |
| Concurrency | One writer and several readers work at the same time without `SQLITE_BUSY` |
| Cache | After all cache tables are cleared, every query still returns correct results |
| Referential cascade | After a repository is removed, its state and cache are deleted with it |
| Preferences | A read-write round trip keeps comments and unknown keys; a corrupt file is never overwritten |
