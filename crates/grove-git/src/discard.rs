//! Worktree-only writes. Validate the reviewed file and index under the repo lock.
use std::fs;
use std::path::{Component, Path};

use git2::{ObjectType, Oid};
use grove_core::event::EventSink;
use grove_core::model::{
    ChangeGroup, DEFAULT_MAX_DIFF_FILE_BYTES, DiffScopePreference, DiffSpec, DiffTarget,
    FileChangeKind, RepoHandle, WhitespaceMode, WorktreeStamp,
};
use grove_core::op::DiscardRequest;
use grove_core::port::GitReader;
use grove_core::{Error, Result};

use crate::Git2Reader;
use crate::partial::{file_patch, project};
use crate::reader::{git_err, open_repo};
use crate::writer::run;

/// Do not follow a replaced parent directory or treat a directory as one file.
pub(super) fn stamp(repo: &RepoHandle, path: &str) -> Option<WorktreeStamp> {
    let mut full = repo.workdir.clone();
    let mut parts = Path::new(path).components().peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return None;
        };
        full.push(name);
        match fs::symlink_metadata(&full) {
            Ok(m) if parts.peek().is_some() && m.is_dir() => continue,
            Ok(m)
                if parts.peek().is_none()
                    && m.is_file()
                    && m.len() <= DEFAULT_MAX_DIFF_FILE_BYTES as u64 =>
            {
                #[cfg(unix)]
                let mode = std::os::unix::fs::PermissionsExt::mode(&m.permissions());
                #[cfg(not(unix))]
                let mode = 0o100644;
                return Some(WorktreeStamp {
                    path: path.into(),
                    content: Some(Oid::hash_file(ObjectType::Blob, full).ok()?.to_string()),
                    mode,
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Some(WorktreeStamp {
                    path: path.into(),
                    content: None,
                    mode: 0,
                });
            }
            _ => return None,
        }
    }
    None
}

fn invalid() -> Error {
    Error::Unsupported {
        message: "Cannot discard: file, index or branch changed, or the selection is unsupported. Refresh and review again.".into(),
    }
}

pub(super) fn execute(repo: &RepoHandle, req: &DiscardRequest, sink: &dyn EventSink) -> Result<()> {
    let file = &req.file;
    let snapshot = Git2Reader.changes(repo)?;
    if !snapshot.can_commit()
        || snapshot.base != req.base
        || !snapshot.rows.contains(file)
        || !file.is_discardable()
        || req.worktree.path != file.path
        || (file.kind == FileChangeKind::Deleted) != req.worktree.content.is_none()
    {
        return Err(invalid());
    }
    let git = open_repo(repo)?;
    let index = git.index().map_err(|e| git_err("read index", e))?;
    let entry = index.get_path(Path::new(&file.path), 0);
    let untracked = file.group == ChangeGroup::Untracked;
    if untracked != entry.is_none()
        || entry
            .as_ref()
            .is_some_and(|e| !matches!(e.mode, 0o100644 | 0o100755))
    {
        return Err(invalid());
    }
    let Some(selection) = req.selection else {
        if stamp(repo, &file.path).as_ref() != Some(&req.worktree) {
            return Err(invalid());
        }
        let args = if untracked {
            ["--literal-pathspecs", "clean", "-f", "--", &file.path]
        } else {
            [
                "--literal-pathspecs",
                "restore",
                "--worktree",
                "--",
                &file.path,
            ]
        };
        return run(repo, &args, None, sink);
    };
    let preview = Git2Reader.diff(
        repo,
        &DiffSpec {
            target: DiffTarget::Changes {
                scope: DiffScopePreference::Unstaged,
                path: file.path.clone(),
                old_path: None,
            },
            context_lines: req.context_lines,
            whitespace: WhitespaceMode::None,
            max_file_bytes: DEFAULT_MAX_DIFF_FILE_BYTES,
            force_large_files: false,
        },
    )?;
    let [diff] = preview.files.as_slice() else {
        return Err(invalid());
    };
    if preview.worktree.as_ref() != Some(&req.worktree)
        || diff.file.path != file.path
        || diff.file.kind != file.kind
        || diff.hint.is_some()
        || diff.patch != req.reviewed_patch
        || diff.patch.contains(['\0', '\u{fffd}'])
    {
        return Err(invalid());
    }
    let create = file.kind == FileChangeKind::Deleted;
    let before = if create {
        Vec::new()
    } else {
        fs::read(repo.workdir.join(&file.path)).map_err(|_| invalid())?
    };
    if before.len() > DEFAULT_MAX_DIFF_FILE_BYTES {
        return Err(invalid());
    }
    let after = project(&before, diff, selection, true)?;
    if before == after {
        return Err(invalid());
    }
    let mode = entry.map_or(0o100644, |e| e.mode);
    let patch = file_patch(
        &file.path,
        mode,
        &before,
        &after,
        create,
        untracked && after.is_empty(),
    );
    if stamp(repo, &file.path).as_ref() != Some(&req.worktree) {
        return Err(invalid());
    }
    run(
        repo,
        &[
            "-c",
            "apply.ignoreWhitespace=no",
            "apply",
            "--whitespace=nowarn",
            "-",
        ],
        Some(&patch),
        sink,
    )
}

/// Preflight the entire selection before the first mutation. A mixed batch
/// requires two Git commands; never run clean if restore failed.
pub(super) fn batch(
    repo: &RepoHandle,
    base: &grove_core::model::CommitBase,
    files: &[(grove_core::model::Change, WorktreeStamp)],
    sink: &dyn EventSink,
) -> Result<()> {
    let snapshot = Git2Reader.changes(repo)?;
    if files.is_empty() || !snapshot.can_commit() || &snapshot.base != base {
        return Err(invalid());
    }
    let index = open_repo(repo)?
        .index()
        .map_err(|e| git_err("read index", e))?;
    let mut restore = vec!["--literal-pathspecs", "restore", "--worktree", "--"];
    let mut clean = vec!["--literal-pathspecs", "clean", "-f", "--"];
    let mut seen = std::collections::HashSet::new();
    for (file, expected) in files {
        if !seen.insert(&file.path)
            || !file.is_discardable()
            || !snapshot.rows.contains(file)
            || (file.kind == FileChangeKind::Deleted) != expected.content.is_none()
            || stamp(repo, &file.path).as_ref() != Some(expected)
        {
            return Err(invalid());
        }
        match (file.group, index.get_path(Path::new(&file.path), 0)) {
            (ChangeGroup::Untracked, None) => clean.push(&file.path),
            (ChangeGroup::Unstaged, Some(entry)) if matches!(entry.mode, 0o100644 | 0o100755) => {
                restore.push(&file.path)
            }
            _ => return Err(invalid()),
        }
    }
    if restore.len() > 4 {
        run(repo, &restore, None, sink)?;
    }
    if clean.len() > 4 {
        for (file, expected) in files
            .iter()
            .filter(|(f, _)| f.group == ChangeGroup::Untracked)
        {
            if stamp(repo, &file.path).as_ref() != Some(expected) {
                return Err(invalid());
            }
        }
        run(repo, &clean, None, sink)?;
    }
    Ok(())
}
