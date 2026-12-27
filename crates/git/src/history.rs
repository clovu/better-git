//! Walk both sides independently; the graph may be filtered or only partially loaded.
use crate::{
    Git2Reader,
    branch::local_name,
    reader::{commit_id_to_oid, git_err, open_repo},
    writer::run,
};
use app_core::{
    Error, Result,
    event::EventSink,
    model::{CommitId, RepoHandle},
    op::history::{Comparison, ResetMode, RevisionAction, RevisionRequest},
    port::GitReader,
};

pub(super) fn compare(handle: &RepoHandle, left: CommitId, right: CommitId) -> Result<Comparison> {
    let repo = open_repo(handle)?;
    let err = |e| git_err("compare revisions", e);
    let side = |from, to| -> Result<Vec<String>> {
        let mut walk = repo.revwalk().map_err(err)?;
        walk.push(from).map_err(err)?;
        walk.hide(to).map_err(err)?;
        walk.map(|id| {
            let commit = repo.find_commit(id.map_err(err)?).map_err(err)?;
            Ok(format!(
                "{:.9}  {}",
                commit.id().to_string(),
                commit.summary().ok().flatten().unwrap_or_default()
            ))
        })
        .collect()
    };
    let (a, b) = (commit_id_to_oid(&left)?, commit_id_to_oid(&right)?);
    let tree = |id| repo.find_commit(id).and_then(|c| c.tree()).map_err(err);
    let diff = repo
        .diff_tree_to_tree(Some(&tree(a)?), Some(&tree(b)?), None)
        .map_err(err)?;
    let files = diff
        .deltas()
        .map(|delta| {
            format!(
                "{:?}  {}",
                delta.status(),
                delta
                    .new_file()
                    .path()
                    .unwrap_or_else(|| std::path::Path::new("?"))
                    .display()
            )
        })
        .collect();
    Ok(Comparison {
        ahead: side(a, b)?,
        behind: side(b, a)?,
        files,
    })
}
fn reject(reason: &str) -> Error {
    Error::Unsupported {
        message: reason.to_owned(),
    }
}
pub(super) fn execute(
    handle: &RepoHandle,
    request: &RevisionRequest,
    sink: &dyn EventSink,
) -> Result<()> {
    let repo = open_repo(handle)?;
    let snapshot = Git2Reader.changes(handle)?;
    if !snapshot.can_commit()
        || snapshot.base.head != Some(request.head)
        || snapshot.base.branch != request.branch
    {
        return Err(reject(
            "HEAD or operation changed. Review the selection again.",
        ));
    }
    let ids: Vec<_> = request.ids.iter().map(CommitId::to_hex).collect();
    let [id] = ids.as_slice() else {
        if ids.is_empty()
            || !matches!(
                request.action,
                RevisionAction::Pick | RevisionAction::Revert
            )
        {
            return Err(reject("Select one commit."));
        }
        return replay(handle, request, &ids, sink);
    };
    let git = |args: &[&str]| run(handle, args, None, sink);
    match &request.action {
        RevisionAction::Pick | RevisionAction::Revert => replay(handle, request, &ids, sink),
        RevisionAction::Detach => git(&["switch", "--no-overwrite-ignore", "--detach", id]),
        RevisionAction::Branch(name) => git(&[
            "switch",
            "--no-overwrite-ignore",
            "--no-track",
            "-c",
            local_name(name)?,
            id,
        ]),
        RevisionAction::RecoverBranch(name) => {
            git(&["branch", "--no-track", "--", local_name(name)?, id])
        }
        RevisionAction::Restore(impact) => {
            if request.branch.is_none() || request.head == request.ids[0] {
                return Err(reject("Select a different commit on an attached branch."));
            }
            if !snapshot.rows.is_empty() {
                return Err(Error::DirtyWorktree);
            }
            let current = Git2Reader.recovery_impact(handle, request.head, request.ids[0])?;
            if let Some(path) = current.blocked_path {
                return Err(reject(&format!("Move {path} aside before restoring.")));
            }
            if current != *impact {
                return Err(reject("History changed. Review recovery again."));
            }
            git(&["reset", "--keep", id, "--"])
        }
        RevisionAction::Reset(mode) => {
            if *mode == ResetMode::Keep
                && let (_, Some(path)) =
                    crate::recovery::check_paths(handle, &repo, request.head, request.ids[0])?
            {
                return Err(reject(&format!("Move {path} aside before resetting.")));
            }
            if *mode == ResetMode::Hard {
                let mut opts = git2::StatusOptions::new();
                opts.include_ignored(true).include_untracked(true);
                if !snapshot.rows.is_empty()
                    || !repo
                        .statuses(Some(&mut opts))
                        .map_err(|e| git_err("check reset safety", e))?
                        .is_empty()
                {
                    return Err(Error::DirtyWorktree);
                }
            }
            git(&["reset", mode.flag(), id, "--"])
        }
    }
}
fn replay(
    handle: &RepoHandle,
    request: &RevisionRequest,
    ids: &[String],
    sink: &dyn EventSink,
) -> Result<()> {
    if !Git2Reader.status(handle)?.is_empty() {
        return Err(Error::DirtyWorktree);
    }
    let mut args = vec![
        if request.action == RevisionAction::Pick {
            "cherry-pick"
        } else {
            "revert"
        },
        "--no-edit",
    ];
    args.extend(ids.iter().map(String::as_str));
    run(handle, &args, None, sink)
}
