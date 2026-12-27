//! Stash the reviewed paths only. Git's path-limited stash includes the entire
//! index in both parents, even when it leaves unrelated staged files in place.
use crate::{
    Git2Reader,
    reader::{git_err, open_repo},
    writer::run_with_index,
};
use app_core::{
    Error, Result,
    event::EventSink,
    model::{Change, ChangeGroup, RepoHandle},
    op::stash::SaveStash,
    port::GitReader,
};
use std::{collections::BTreeSet, path::Path};

fn reject(message: &str) -> Error {
    Error::Unsupported {
        message: message.into(),
    }
}
fn io_error(e: std::io::Error) -> Error {
    Error::Storage {
        message: e.to_string(),
    }
}

fn paths<'a>(rows: impl Iterator<Item = &'a Change>) -> BTreeSet<&'a str> {
    rows.flat_map(|r| r.old_path.as_deref().into_iter().chain([r.path.as_str()]))
        .collect()
}
fn pathspec(paths: &BTreeSet<&str>) -> Vec<u8> {
    paths.iter().flat_map(|p| p.bytes().chain([0])).collect()
}

type Paths<'a> = BTreeSet<&'a str>;

fn validate<'a>(
    snap: &'a app_core::model::ChangesSnapshot,
    request: &SaveStash,
    selected: &Paths<'_>,
) -> Result<Paths<'a>> {
    if request.message.trim().is_empty()
        || request.message.contains(['\n', '\r', '\0'])
        || request.files.is_empty()
    {
        return Err(reject(
            "Enter a stash message and choose at least one file.",
        ));
    }
    if snap.base != request.base || snap.base.head.is_none() || !snap.can_commit() {
        return Err(reject("HEAD or index changed. Review the files again."));
    }
    let mut excluded = Vec::new();
    let mut reviewed = request.files.iter();
    for row in &snap.rows {
        if selected.contains(row.path.as_str())
            || row
                .old_path
                .as_deref()
                .is_some_and(|p| selected.contains(p))
        {
            if reviewed.next() != Some(row) {
                return Err(reject("The file selection changed. Review it again."));
            }
        } else if row.group == ChangeGroup::Staged {
            excluded.push(row);
        }
    }
    if reviewed.next().is_some() {
        return Err(reject(
            "One of these files has changed status. Review the files again.",
        ));
    }
    Ok(paths(excluded.into_iter()))
}

fn reset(
    repo: &RepoHandle,
    files: &Paths<'_>,
    index: Option<&Path>,
    sink: &dyn EventSink,
) -> Result<()> {
    run_with_index(
        repo,
        &[
            "--literal-pathspecs",
            "reset",
            "-q",
            "HEAD",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ],
        Some(&pathspec(files)),
        index,
        sink,
    )
}

fn absent(repo: &RepoHandle, files: &Paths<'_>) -> bool {
    files.iter().all(|p| {
        matches!(repo.workdir.join(p).symlink_metadata(),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound)
    })
}

fn push(
    repo: &RepoHandle,
    request: &SaveStash,
    active: &Paths<'_>,
    index: Option<&Path>,
    sink: &dyn EventSink,
) -> Result<()> {
    let git = open_repo(repo)?;
    let mut args = vec![
        "--literal-pathspecs",
        "stash",
        "push",
        "--message",
        request.message.trim(),
    ];
    if request
        .files
        .iter()
        .any(|r| r.group == ChangeGroup::Untracked)
    {
        args.push("--include-untracked");
    }
    let input = if active.is_empty() {
        args.push("--staged");
        None
    } else {
        args.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        Some(pathspec(active))
    };
    let previous = git.refname_to_id("refs/stash").ok();
    run_with_index(repo, &args, input.as_deref(), index, sink)?;
    if git.refname_to_id("refs/stash").ok() == previous {
        return Err(reject(
            "No new stash was created. Refresh and check your selection.",
        ));
    }
    Ok(())
}

fn restore_deleted(repo: &RepoHandle, cleanup: &Paths<'_>, sink: &dyn EventSink) -> Result<()> {
    if !absent(repo, cleanup) {
        return Err(reject(
            "Stash saved, but a new local file blocks cleanup. Review your changes.",
        ));
    }
    run_with_index(
        repo,
        &[
            "--literal-pathspecs",
            "restore",
            "--source=HEAD",
            "--worktree",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ],
        Some(&pathspec(cleanup)),
        None,
        sink,
    )
}

pub(super) fn save(repo: &RepoHandle, request: &SaveStash, sink: &dyn EventSink) -> Result<()> {
    let snap = Git2Reader.changes(repo)?;
    let selected = paths(request.files.iter());
    let excluded = validate(&snap, request, &selected)?;
    let git = open_repo(repo)?;
    let temp = if excluded.is_empty() {
        None
    } else {
        let dir = tempfile::tempdir().map_err(io_error)?;
        let index = dir.path().join("index");
        std::fs::copy(git.path().join("index"), &index).map_err(io_error)?;
        reset(repo, &excluded, Some(&index), sink)?;
        Some((dir, index))
    };
    // A staged deletion (including the old side of a rename) is already
    // captured by the index, but is not a valid pathspec for stash push.
    let index = git.index().map_err(|e| git_err("read index", e))?;
    let staged = paths(
        request
            .files
            .iter()
            .filter(|r| r.group == ChangeGroup::Staged),
    );
    let deleted = staged
        .iter()
        .copied()
        .filter(|p| index.get_path(Path::new(p), 0).is_none())
        .collect::<BTreeSet<_>>();
    if !absent(repo, &deleted) {
        return Err(reject(
            "A locally recreated file blocks a staged deletion. Move the local copy aside first.",
        ));
    }
    let active = selected
        .difference(&deleted)
        .copied()
        .collect::<BTreeSet<_>>();
    push(
        repo,
        request,
        &active,
        temp.as_ref().map(|(_, i)| i.as_path()),
        sink,
    )?;
    let cleanup = !active.is_empty() && !deleted.is_empty();
    if cleanup {
        restore_deleted(repo, &deleted, sink)?;
    }
    if temp.is_some() && !staged.is_empty() {
        // Git updated only the disposable index. Never unstage a concurrent edit.
        if Git2Reader.changes(repo)?.base != request.base {
            return Err(reject(
                "Stash saved, but the index changed. Check staged files before continuing.",
            ));
        }
        reset(repo, &staged, None, sink).map_err(|_| {
            reject("Stash saved. Could not clear the selected staged files; review the index.")
        })?;
    } else if cleanup {
        reset(repo, &deleted, None, sink)?;
    }
    Ok(())
}
