//! Checked remote operations. Network writes are never retried automatically.
use crate::{
    Git2Reader,
    branch::{local_name, verify},
    reader::{git_err, open_repo},
    transport::run,
};
use grove_core::{
    Error, Result,
    event::EventSink,
    model::{PullStrategy, RefKind, RepoHandle},
    op::sync::{CreateRepo, Sync, Transfer},
    port::GitReader,
};

fn invalid(msg: &str) -> Error {
    Error::Config {
        message: msg.into(),
    }
}
fn validate_url(raw: &str) -> Result<()> {
    if raw.is_empty()
        || raw.starts_with('-')
        || raw.chars().any(char::is_control)
        || raw.contains("::")
    {
        return Err(invalid("Enter a valid repository URL or path."));
    }
    if raw.contains("://") {
        let url = url::Url::parse(raw).map_err(|_| invalid("Invalid URL"))?;
        if !matches!(url.scheme(), "https" | "http" | "ssh" | "git" | "file")
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || (url.scheme() != "ssh" && !url.username().is_empty())
        {
            return Err(invalid(
                "Use a repository URL without embedded credentials or query parameters.",
            ));
        }
    }
    Ok(())
}
pub(super) fn remotes(handle: &RepoHandle) -> Result<Vec<String>> {
    let repo = open_repo(handle)?;
    let list = repo.remotes().map_err(|e| git_err("list remotes", e))?;
    Ok(list.iter().flatten().flatten().map(str::to_owned).collect())
}

pub(super) fn execute(
    handle: &RepoHandle,
    request: &Sync,
    transfer: &Transfer,
    sink: &dyn EventSink,
) -> Result<()> {
    let repo = open_repo(handle)?;
    let git = |args: &[&str]| run(&handle.workdir, args, transfer, sink);
    let check = |remote: &str| {
        if remote.starts_with('-') || remote.contains('\0') || !git2::Remote::is_valid_name(remote)
        {
            return Err(invalid("Invalid remote name."));
        }
        if !matches!(request, Sync::Add(..)) && repo.find_remote(remote).is_err() {
            return Err(invalid("Select an existing remote."));
        }
        Ok(())
    };
    let fetch = |remote: &str| {
        check(remote)?;
        git(&["fetch", "--atomic", "--progress", "--", remote])
    };
    match request {
        Sync::Fetch { remote, prune } => {
            let mut args = vec![
                "fetch",
                "--progress",
                if *prune { "--prune" } else { "--no-prune" },
            ];
            if let Some(name) = remote {
                check(name)?;
                args.extend(["--atomic", "--", name]);
            } else {
                args.push("--all");
            }
            git(&args)
        }
        Sync::Pull {
            remote,
            branch,
            current,
            strategy,
        } => {
            check(remote)?;
            local_name(branch)?;
            verify(&repo, current, RefKind::LocalBranch)?;
            if !current.is_head
                || repo.state() != git2::RepositoryState::Clean
                || !Git2Reader.status(handle)?.is_empty()
            {
                return Err(Error::DirtyWorktree);
            }
            let mut args = vec!["pull", "--progress", "--no-autostash", "--no-edit"];
            match strategy {
                PullStrategy::Merge => args.extend(["--no-rebase", "--ff"]),
                PullStrategy::Rebase => args.extend(["--rebase", "--ff"]),
                PullStrategy::FfOnly => args.extend(["--no-rebase", "--ff-only"]),
            }
            args.extend(["--", remote, branch]);
            git(&args)
        }
        Sync::Push {
            remote,
            branch,
            local,
            lease,
            track,
        } => {
            local_name(branch)?;
            verify(&repo, local, RefKind::LocalBranch)?;
            fetch(remote)?;
            verify(&repo, local, RefKind::LocalBranch)?;
            let dst = format!("refs/heads/{branch}");
            let spec = format!("{}:{dst}", local.full_name);
            let mut args = vec!["push", "--progress", "--no-follow-tags"];
            let guard;
            if let Some(expected) = lease {
                guard = format!("--force-with-lease={dst}:{}", expected.to_hex());
                args.push(&guard);
            }
            if *track {
                args.push("--set-upstream")
            }
            args.extend(["--", remote, &spec]);
            git(&args)
        }
        Sync::Tags(remote) => {
            fetch(remote)?;
            git(&["push", "--progress", "--tags", "--", remote])
        }
        Sync::Rename {
            remote,
            branch,
            new,
            expected,
        } => {
            local_name(branch)?;
            local_name(new)?;
            if new == branch {
                return Err(invalid("Choose a different branch name."));
            }
            check(remote)?;
            // An explicit source ref fails the fetch when the reviewed branch
            // was deleted. A normal fetch could leave a stale tracking ref.
            git(&[
                "fetch",
                "--atomic",
                "--progress",
                "--",
                remote,
                &format!("refs/heads/{branch}"),
            ])?;
            // Git treats an existing destination at the same oid as up-to-date,
            // so also reject that case before sending the atomic ref update.
            if repo
                .find_reference(&format!("refs/remotes/{remote}/{new}"))
                .is_ok()
            {
                return Err(invalid("The remote destination already exists."));
            }
            git(&[
                "push",
                "--atomic",
                "--no-follow-tags",
                "--progress",
                &format!(
                    "--force-with-lease=refs/heads/{branch}:{}",
                    expected.to_hex()
                ),
                &format!("--force-with-lease=refs/heads/{new}:"),
                "--",
                remote,
                &format!("{}:refs/heads/{new}", expected.to_hex()),
                &format!(":refs/heads/{branch}"),
            ])
        }
        Sync::Delete {
            remote,
            branch,
            expected,
        } => {
            local_name(branch)?;
            fetch(remote)?;
            git(&[
                "push",
                "--progress",
                &format!(
                    "--force-with-lease=refs/heads/{branch}:{}",
                    expected.to_hex()
                ),
                "--",
                remote,
                &format!(":refs/heads/{branch}"),
            ])
        }
        Sync::Add(name, url) | Sync::SetUrl(name, url) => {
            check(name)?;
            validate_url(url)?;
            git(&[
                "remote",
                if matches!(request, Sync::Add(..)) {
                    "add"
                } else {
                    "set-url"
                },
                "--",
                name,
                url,
            ])
        }
        Sync::Remove(name) => {
            check(name)?;
            git(&["remote", "remove", "--", name])
        }
    }
}

pub(super) fn create(req: &CreateRepo, transfer: &Transfer, sink: &dyn EventSink) -> Result<()> {
    let path = &req.destination;
    let parent = path
        .parent()
        .filter(|p| p.is_dir() && path.is_absolute())
        .ok_or_else(|| invalid("Choose an absolute destination with an existing parent."))?;
    let dest = path
        .to_str()
        .ok_or_else(|| invalid("Invalid destination."))?;
    if let Some(url) = &req.source {
        validate_url(url)?;
        let mut args = vec!["clone", "--progress"];
        if req.recursive {
            args.push("--recurse-submodules")
        }
        args.extend(["--", url, dest]);
        run(parent, &args, transfer, sink)
    } else {
        if path.join(".git").exists() || git2::Repository::open(path).is_ok() {
            return Err(invalid("Repository already exists."));
        }
        run(parent, &["init", "--", dest], transfer, sink)
    }
}
