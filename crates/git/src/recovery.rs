//! Read reflogs independently of graph filters and cached refs. The discarded
//! tip may be unreachable from every ref and may even have been pruned.
use crate::reader::{commit_id_to_oid, git_err, open_repo};
use app_core::{
    Error, Result,
    model::{CommitId, RepoHandle},
    op::recovery::{RecoveryImpact, ReflogEntry},
};

pub(super) fn reflog(handle: &RepoHandle, name: &str) -> Result<Vec<ReflogEntry>> {
    if name != "HEAD"
        && (!name.starts_with("refs/")
            || name.contains('\0')
            || !git2::Reference::is_valid_name(name))
    {
        return Err(Error::Unsupported {
            message: "Choose a valid reference.".into(),
        });
    }
    let repo = open_repo(handle)?;
    let err = |e| git_err("read reflog", e);
    // git_reflog_read creates a missing log. This is a read-only operation.
    if !repo.reference_has_log(name).map_err(err)? {
        return Ok(Vec::new());
    }
    let log = repo.reflog(name).map_err(err)?;
    log.iter()
        .map(|entry| {
            let oid = entry.id_new();
            let summary = repo.find_commit(oid).ok().map(|c| {
                String::from_utf8_lossy(c.summary_bytes().unwrap_or_default()).into_owned()
            });
            Ok(ReflogEntry {
                id: CommitId::from_bytes(oid.as_bytes())?,
                action: String::from_utf8_lossy(entry.message_bytes().unwrap_or_default())
                    .into_owned(),
                time: entry.committer().when().seconds(),
                summary,
            })
        })
        .collect()
}

pub(super) fn impact(
    handle: &RepoHandle,
    head: CommitId,
    target: CommitId,
) -> Result<RecoveryImpact> {
    let repo = open_repo(handle)?;
    let err = |e| git_err("preview recovery", e);
    let (a, b) = (commit_id_to_oid(&head)?, commit_id_to_oid(&target)?);
    let (removed, added) = repo.graph_ahead_behind(a, b).map_err(err)?;
    let (files, blocked_path) = check_paths(handle, &repo, head, target)?;
    Ok(RecoveryImpact {
        removed,
        added,
        files,
        blocked_path,
    })
}

/// Git's reset --keep can silently replace ignored files. Inspect only paths
/// being introduced, including symlinks and file/directory obstructions. Never
/// walk through a symlink or require unrelated build output to be removed.
pub(super) fn check_paths(
    handle: &RepoHandle,
    repo: &git2::Repository,
    head: CommitId,
    target: CommitId,
) -> Result<(usize, Option<String>)> {
    let err = |e| git_err("check recovery paths", e);
    let tree = |id| repo.find_commit(id).and_then(|c| c.tree()).map_err(err);
    let before = tree(commit_id_to_oid(&head)?)?;
    let after = tree(commit_id_to_oid(&target)?)?;
    let diff = repo
        .diff_tree_to_tree(Some(&before), Some(&after), None)
        .map_err(err)?;
    Ok((diff.deltas().len(), blocked_addition(handle, &diff)?))
}

/// Shared preflight for restores: a new path may collide with ignored data
/// or pass through an existing symlink to a different directory.
pub(super) fn blocked_addition(
    handle: &RepoHandle,
    diff: &git2::Diff<'_>,
) -> Result<Option<String>> {
    for delta in diff.deltas().filter(|d| d.status() == git2::Delta::Added) {
        let file = delta.new_file();
        let Some(path) = file.path() else {
            return Err(Error::Unsupported {
                message: "Cannot verify a restore path.".into(),
            });
        };
        let mut current = std::path::PathBuf::new();
        for part in path.components() {
            current.push(part);
            match handle.workdir.join(&current).symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Ok(m) if m.is_dir() && current != path => continue,
                _ => return Ok(Some(current.display().to_string())),
            }
        }
    }
    Ok(None)
}
