//! Read Git's per-worktree sequencer state, including operations begun outside Better Git.
use crate::{
    Git2Reader,
    branch::verify,
    reader::{git_err, open_repo},
    writer::run,
};
use app_core::{
    Error, Result,
    event::EventSink,
    model::{RefKind, RepoHandle},
    op::integration::{Control, Integration, Progress, Sequence, Strategy},
    port::GitReader,
};
use git2::RepositoryState as State;

fn reject(reason: &str) -> Error {
    Error::Unsupported {
        message: reason.to_owned(),
    }
}

pub(super) fn progress(handle: &RepoHandle) -> Result<Option<Progress>> {
    let repo = open_repo(handle)?;
    let (sequence, marker) = match repo.state() {
        State::Rebase | State::RebaseInteractive | State::RebaseMerge => {
            (Sequence::Rebase, "REBASE_HEAD")
        }
        State::Merge => (Sequence::Merge, "MERGE_HEAD"),
        State::CherryPick | State::CherryPickSequence => (Sequence::CherryPick, "CHERRY_PICK_HEAD"),
        State::Revert | State::RevertSequence => (Sequence::Revert, "REVERT_HEAD"),
        _ => return Ok(None),
    };
    let read = |path: &str| {
        std::fs::read_to_string(repo.path().join(path))
            .ok()
            .map(|s| s.trim().to_owned())
    };
    let step = [
        ("rebase-merge/msgnum", "rebase-merge/end"),
        ("rebase-apply/next", "rebase-apply/last"),
    ]
    .into_iter()
    .find_map(|(a, b)| Some((read(a)?.parse().ok()?, read(b)?.parse().ok()?)));
    let index = repo.index().map_err(|e| git_err("open index", e))?;
    let mut conflicts = Vec::new();
    for item in index
        .conflicts()
        .map_err(|e| git_err("read conflicts", e))?
    {
        let c = item.map_err(|e| git_err("read conflict", e))?;
        if let Some(entry) = c.our.or(c.their).or(c.ancestor) {
            conflicts.push(String::from_utf8_lossy(&entry.path).into_owned());
        }
    }
    Ok(Some(Progress {
        sequence,
        step,
        conflicts,
        head: Git2Reader.head_oid(handle)?,
        incoming: read(marker).unwrap_or_default(),
    }))
}

pub(super) fn execute(
    handle: &RepoHandle,
    request: &Integration,
    sink: &dyn EventSink,
) -> Result<()> {
    let repo = open_repo(handle)?;
    let git = |args: &[&str]| run(handle, args, None, sink);
    match request {
        Integration::Revisions(request) => crate::history::execute(handle, request, sink),
        Integration::Resolve(file, text) => crate::resolution::apply(handle, file, text, sink),
        Integration::Start {
            current,
            incoming,
            strategy,
        } => {
            if !current.is_head
                || current.full_name == incoming.full_name
                || repo.state() != State::Clean
            {
                return Err(reject(
                    "Select a different branch and finish the current operation first.",
                ));
            }
            verify(&repo, current, RefKind::LocalBranch)?;
            verify(&repo, incoming, incoming.kind)?;
            if !Git2Reader.status(handle)?.is_empty() {
                return Err(Error::DirtyWorktree);
            }
            let name = &incoming.full_name;
            match strategy {
                Strategy::FastForward => {
                    git(&["merge", "--no-overwrite-ignore", "--ff-only", name])
                }
                Strategy::MergeCommit => git(&[
                    "merge",
                    "--no-overwrite-ignore",
                    "--no-ff",
                    "--no-edit",
                    name,
                ]),
                Strategy::Squash => git(&["merge", "--no-overwrite-ignore", "--squash", name]),
                Strategy::Rebase => git(&["rebase", "--no-autostash", "--no-update-refs", name]),
            }
        }
        Integration::Control(expected, action) => {
            if progress(handle)?.as_ref() != Some(expected) {
                return Err(reject(
                    "The Git operation changed. Review the current step again.",
                ));
            }
            let arg = match action {
                Control::Continue if !expected.conflicts.is_empty() => {
                    return Err(reject("Resolve and stage the remaining conflicts first."));
                }
                Control::Skip if expected.sequence == Sequence::Merge => {
                    return Err(reject("A merge cannot be skipped."));
                }
                Control::Continue => "--continue",
                Control::Skip => "--skip",
                Control::Abort => "--abort",
            };
            git(&[expected.sequence.command(), arg])
        }
    }
}
