-- Rebuildable repository caches (docs/04-storage-model.md §3.4)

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
  fingerprint BLOB    NOT NULL,                       -- digest of the ref set and sort options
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
