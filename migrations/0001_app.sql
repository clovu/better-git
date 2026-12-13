-- Application state schema (docs/04-storage-model.md §3.4)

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
  sidebar_json    TEXT    NOT NULL DEFAULT '{}',      -- expanded groups and filter text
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
