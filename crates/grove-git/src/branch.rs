//! Local ref writes under CliWriter's common-directory lock. No force, no
//! guessing a remote, and no retry: a checkout hook can already have run.
use crate::{reader::open_repo, writer::run};
use git2::{Repository, RepositoryState};
use grove_core::{
    Error, Result,
    event::EventSink,
    model::{Ref, RefKind, RepoHandle},
    op::{BranchAction, BranchRequest},
};

fn invalid(message: &str) -> Error {
    Error::Config {
        message: message.into(),
    }
}

pub(super) fn local_name(name: &str) -> Result<&str> {
    if name.starts_with('-')
        || matches!(name, "HEAD" | "@")
        || name.contains('\0')
        || !git2::Reference::is_valid_name(&format!("refs/heads/{name}"))
    {
        return Err(invalid("Enter a valid local branch name."));
    }
    Ok(name)
}

pub(super) fn verify(repo: &Repository, reviewed: &Ref, kind: RefKind) -> Result<()> {
    let prefix = match kind {
        RefKind::LocalBranch => "refs/heads/",
        RefKind::RemoteBranch => "refs/remotes/",
        _ => return Err(invalid("Select a branch.")),
    };
    let stale = || invalid("Branch changed or disappeared. Refresh and review it again.");
    if reviewed.kind != kind
        || reviewed.full_name.strip_prefix(prefix) != Some(&reviewed.short_name)
        || reviewed.full_name.contains('\0')
    {
        return Err(stale());
    }
    let reference = repo
        .find_reference(&reviewed.full_name)
        .map_err(|_| stale())?;
    if reference
        .target()
        .is_none_or(|id| id.as_bytes() != reviewed.target.as_bytes())
    {
        return Err(stale());
    }
    if kind == RefKind::LocalBranch {
        local_name(&reviewed.short_name)?;
        let head = repo.find_reference("HEAD").map_err(|_| stale())?;
        let current = head.symbolic_target().map_err(|_| stale())? == Some(&reviewed.full_name);
        if current != reviewed.is_head {
            return Err(stale());
        }
    }
    Ok(())
}

pub(super) fn execute(
    handle: &RepoHandle,
    request: &BranchRequest,
    sink: &dyn EventSink,
) -> Result<()> {
    let repo = open_repo(handle)?;
    if repo.state() != RepositoryState::Clean {
        return Err(invalid(
            "Finish the Git operation in progress before editing branches.",
        ));
    }
    let source = &request.source;
    let kind = match request.action {
        BranchAction::Track(_) | BranchAction::SetUpstream(_) => RefKind::RemoteBranch,
        _ => RefKind::LocalBranch,
    };
    verify(&repo, source, kind)?;
    let name = &source.short_name;
    let git = |args: &[&str]| run(handle, args, None, sink);
    match &request.action {
        BranchAction::Create(new) => git(&[
            "branch",
            "--no-track",
            "--",
            local_name(new)?,
            &source.target.to_hex(),
        ]),
        BranchAction::Switch => git(&["switch", "--no-guess", "--no-overwrite-ignore", "--", name]),
        BranchAction::Rename(new) => git(&["branch", "-m", "--", name, local_name(new)?]),
        BranchAction::Delete if source.is_head => Err(invalid(
            "Switch away from the current branch before deleting it.",
        )),
        BranchAction::Delete => git(&["branch", "-d", "--", name]),
        BranchAction::Track(new) => git(&[
            "switch",
            "--no-overwrite-ignore",
            "--track",
            "-c",
            local_name(new)?,
            &source.full_name,
        ]),
        BranchAction::SetUpstream(local) => {
            verify(&repo, local, RefKind::LocalBranch)?;
            git(&[
                "branch",
                "--set-upstream-to",
                &source.full_name,
                "--",
                &local.short_name,
            ])
        }
    }
}
