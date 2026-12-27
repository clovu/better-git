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
    op::stash::{SaveStash, StashAction, StashRequest},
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

fn verify_slot(git: &git2::Repository, request: &StashRequest) -> Result<()> {
    let expected = crate::reader::commit_id_to_oid(&request.id)?;
    let name = "refs/stash";
    let err = |e| git_err("check stash list", e);
    if !git.reference_has_log(name).map_err(err)?
        || git
            .reflog(name)
            .map_err(err)?
            .get(request.position)
            .map(|row| row.id_new())
            != Some(expected)
    {
        return Err(reject(
            "The stash list changed. Reopen Stashes and select the entry again.",
        ));
    }
    Ok(())
}

// Git may merge tracked changes before failing on an untracked collision.
// Refuse this predictable partial restore before touching the worktree.
fn check_untracked(repo: &RepoHandle, git: &git2::Repository, req: &StashRequest) -> Result<()> {
    let err = |e| git_err("check saved untracked paths", e);
    let commit = git
        .find_commit(crate::reader::commit_id_to_oid(&req.id)?)
        .map_err(err)?;
    if commit.parent_count() < 3 {
        return Ok(());
    }
    let tree = commit.parent(2).and_then(|p| p.tree()).map_err(err)?;
    let additions = git
        .diff_tree_to_tree(None, Some(&tree), None)
        .map_err(err)?;
    if let Some(path) = crate::recovery::blocked_addition(repo, &additions)? {
        return Err(reject(&format!(
            "Stash kept. Move this local path aside before restoring: {path}"
        )));
    }
    Ok(())
}

pub(super) fn manage(
    repo: &RepoHandle,
    request: &StashRequest,
    sink: &dyn EventSink,
) -> Result<()> {
    let git = open_repo(repo)?;
    if request.action != StashAction::Drop {
        let snap = Git2Reader.changes(repo)?;
        if !snap.can_commit() || snap.base != request.base || snap.base.head.is_none() {
            return Err(reject(
                "Cannot apply: HEAD or index changed, or an operation is in progress. Review Changes first.",
            ));
        }
        verify_slot(&git, request)?;
        // Apply the immutable object, not a mutable stash@{n}. Restore both
        // versions of partially staged files, even when popping the stash.
        check_untracked(repo, &git, request)?;
        if crate::writer::run(
            repo,
            &["stash", "apply", "--index", &request.id.to_hex()],
            None,
            sink,
        )
        .is_err()
        {
            let conflict = Git2Reader
                .status(repo)
                .is_ok_and(|rows| rows.iter().any(|r| r.group == ChangeGroup::Conflicted));
            return Err(reject(if conflict {
                "Stash kept. Resolve the conflicts in Changes before continuing."
            } else {
                "Stash kept. Git could not restore all files and staging. Check Changes and Git Output before retrying."
            }));
        }
        if request.action == StashAction::Apply {
            return Ok(());
        }
    }
    // Never attempt a drop after a conflict or if another process moved the
    // selector during apply. Recheck under the shared repository writer lock.
    let drop = || {
        verify_slot(&git, request)?;
        crate::writer::run(
            repo,
            &["stash", "drop", &format!("stash@{{{}}}", request.position)],
            None,
            sink,
        )
    };
    match (request.action, drop()) {
        (StashAction::Pop, Err(_)) => Err(reject(
            "Changes applied, but the stash could not be dropped. Review Stashes before retrying.",
        )),
        (_, result) => result,
    }
}
