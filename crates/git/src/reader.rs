//! Structured read-only Git queries backed by `git2` (`FR-HIST-01..04, 10`, `FR-DIFF-01..05, 10`).
//!
//! Note: `git2::Repository` handles are opened per operation on the calling
//! worker thread because libgit2's `Repository` is not `Sync`.

use app_core::model::{
    Change, ChangeGroup, ChangedFile, ChangesSnapshot, CommitBase, CommitDetails, CommitId,
    CommitParticipant, CommitSummary, Diff, DiffHunkSummary, DiffScopePreference, DiffSpec,
    DiffTarget, FileChangeKind, FileDiff, FileSpecialHint, GraphScopeMode, Ref, RefKind,
    RemoteHost, RepoHandle, RulerMarkKind, StagedEntry, UndoTarget, WalkSpec, WhitespaceMode,
    compute_ruler_marks,
};
use app_core::op::history::{BlameBlock, BlameSpec};
use app_core::op::recovery::{RecoveryImpact, ReflogEntry};
use app_core::port::GitReader;
use app_core::{Error, Result};
use git2::{
    BranchType, Commit, Delta, DiffDelta, DiffFindOptions, DiffOptions, ErrorCode, FileMode, Oid,
    Patch, Repository, Sort,
};

/// Thread-safe `GitReader` adapter opening short-lived `git2::Repository` handles.
#[derive(Debug, Clone, Default)]
pub struct Git2Reader;

impl Git2Reader {
    pub fn new() -> Self {
        Self
    }
}

impl GitReader for Git2Reader {
    fn tracked_files(&self, repo: &RepoHandle) -> Result<Vec<String>> {
        let index = open_repo(repo)?
            .index()
            .map_err(|e| git_err("open index", e))?;
        let mut paths: Vec<_> = index
            .iter()
            .filter(|e| matches!(e.mode, 0o100644 | 0o100755))
            .filter_map(|e| String::from_utf8(e.path).ok())
            .collect();
        paths.dedup();
        Ok(paths)
    }
    fn file_history(
        &self,
        repo: &RepoHandle,
        at: CommitId,
        path: &str,
    ) -> Result<Vec<app_core::op::history::FileRevision>> {
        crate::archaeology::file_history(repo, at, path)
    }
    fn file_oid(&self, repo: &RepoHandle, at: CommitId, path: &str) -> Result<CommitId> {
        let git = open_repo(repo)?;
        oid_to_commit_id(crate::archaeology::file_oid(&git, at, path)?)
    }
    fn blame(&self, repo: &RepoHandle, spec: &BlameSpec) -> Result<Vec<BlameBlock>> {
        crate::archaeology::blame(repo, spec)
    }
    fn file_text(&self, repo: &RepoHandle, at: CommitId, path: &str) -> Result<String> {
        crate::archaeology::file_text(repo, at, path)
    }
    fn line_history(
        &self,
        repo: &RepoHandle,
        at: CommitId,
        path: &str,
        line: usize,
    ) -> Result<Vec<app_core::op::history::LineRevision>> {
        crate::archaeology::line_history(repo, at, path, line)
    }
    fn search_commits(
        &self,
        repo: &RepoHandle,
        query: &str,
    ) -> Result<Vec<app_core::op::history::SearchHit>> {
        crate::search::search(repo, query)
    }
    fn reflog(&self, repo: &RepoHandle, name: &str) -> Result<Vec<ReflogEntry>> {
        crate::recovery::reflog(repo, name)
    }
    fn recovery_impact(
        &self,
        repo: &RepoHandle,
        head: CommitId,
        target: CommitId,
    ) -> Result<RecoveryImpact> {
        crate::recovery::impact(repo, head, target)
    }
    fn compare(
        &self,
        repo: &RepoHandle,
        a: CommitId,
        b: CommitId,
    ) -> Result<app_core::op::history::Comparison> {
        crate::history::compare(repo, a, b)
    }
    fn conflict(
        &self,
        repo: &RepoHandle,
        path: &str,
    ) -> Result<app_core::op::resolution::ConflictFile> {
        crate::resolution::read(repo, path)
    }
    fn progress(&self, repo: &RepoHandle) -> Result<Option<app_core::op::integration::Progress>> {
        crate::integration::progress(repo)
    }
    fn stamp(&self, repo: &RepoHandle, file: &Change) -> Result<app_core::model::WorktreeStamp> {
        crate::discard::stamp(repo, &file.path)
            .filter(|_| file.is_discardable())
            .ok_or_else(|| app_core::Error::Unsupported {
                message: format!("Cannot safely discard {:?}", file.path),
            })
    }
    fn ignore_text(&self, repo: &RepoHandle) -> Result<Option<String>> {
        crate::texts::ignore_text(repo)
    }
    fn messages(&self, repo: &RepoHandle, template: bool) -> Result<Vec<String>> {
        crate::texts::messages(repo, template)
    }
    fn changes(&self, repo: &RepoHandle) -> Result<ChangesSnapshot> {
        let repo = Repository::open(&repo.workdir).map_err(|e| git_err("open working tree", e))?;
        let head = match repo.head() {
            Ok(reference) => Some(
                reference
                    .peel_to_commit()
                    .map_err(|e| git_err("read HEAD", e))?,
            ),
            Err(e) if e.code() == ErrorCode::UnbornBranch => None,
            Err(e) => return Err(git_err("read HEAD", e)),
        };
        let branch = repo
            .find_reference("HEAD")
            .and_then(|r| r.symbolic_target().map(|name| name.map(str::to_owned)))
            .map_err(|e| git_err("read current branch", e))?;
        let mut staged = Vec::new();
        let mut opts = git2::StatusOptions::new();
        opts.include_untracked(true)
            .recurse_untracked_dirs(true)
            .include_ignored(false)
            .renames_head_to_index(true)
            .update_index(false);
        let statuses = repo
            .statuses(Some(&mut opts))
            .map_err(|e| git_err("status", e))?;
        let mut rows = Vec::new();
        for entry in statuses.iter() {
            let flags = entry.status();
            if flags.is_conflicted() {
                rows.push(Change {
                    group: ChangeGroup::Conflicted,
                    path: entry
                        .path()
                        .map_err(|e| git_err("conflict path", e))?
                        .to_owned(),
                    old_path: None,
                    kind: FileChangeKind::Modified,
                });
                continue;
            }
            let worktree_group = if flags.is_wt_new() {
                ChangeGroup::Untracked
            } else {
                ChangeGroup::Unstaged
            };
            for (group, delta) in [
                (ChangeGroup::Staged, entry.head_to_index()),
                (worktree_group, entry.index_to_workdir()),
            ] {
                let Some(delta) = delta else { continue };
                // Never pass a lossy replacement path to a write command.
                for file in [delta.old_file(), delta.new_file()] {
                    if file
                        .path_bytes()
                        .is_some_and(|p| std::str::from_utf8(p).is_err())
                    {
                        return Err(Error::Unsupported {
                            message: "non-UTF-8 working tree path".into(),
                        });
                    }
                }
                let (kind, _) = classify_delta(&delta);
                let (path, old_path) = extract_delta_paths(&delta, kind);
                if group == ChangeGroup::Staged {
                    staged.push(StagedEntry {
                        path: path.clone(),
                        old_path: old_path.clone(),
                        oid: delta.new_file().id().to_string(),
                        mode: delta.new_file().mode().into(),
                    });
                }
                rows.push(Change {
                    group,
                    path,
                    old_path,
                    kind,
                });
            }
        }
        rows.sort_by(|a, b| (a.group, &a.path).cmp(&(b.group, &b.path)));
        staged.sort_by(|a, b| a.path.cmp(&b.path));
        let undo = match (&head, &branch) {
            (Some(commit), Some(branch))
                if branch.starts_with("refs/heads/") && commit.parent_count() == 1 =>
            {
                // A shallow boundary need not have a locally available parent.
                commit
                    .parent(0)
                    .ok()
                    .map(|parent| -> Result<_> {
                        Ok(UndoTarget {
                            branch: branch.clone(),
                            head: oid_to_commit_id(commit.id())?,
                            parent: oid_to_commit_id(parent.id())?,
                        })
                    })
                    .transpose()?
            }
            _ => None,
        };
        Ok(ChangesSnapshot {
            undo,
            rows,
            base: CommitBase {
                head: head
                    .as_ref()
                    .map(|c| oid_to_commit_id(c.id()))
                    .transpose()?,
                branch,
                staged,
            },
            previous_message: head
                .as_ref()
                .and_then(|c| c.message().ok())
                .map(str::to_owned),
            operation_in_progress: repo.state() != git2::RepositoryState::Clean,
        })
    }

    fn head_oid(&self, repo: &RepoHandle) -> Result<Option<CommitId>> {
        let git_repo = open_repo(repo)?;
        match git_repo.head() {
            Ok(head) => match head.peel_to_commit() {
                Ok(commit) => Ok(Some(oid_to_commit_id(commit.id())?)),
                Err(_) => Ok(None),
            },
            Err(err) if matches!(err.code(), ErrorCode::UnbornBranch | ErrorCode::NotFound) => {
                Ok(None)
            }
            Err(err) => Err(git_err("resolve HEAD", err)),
        }
    }

    fn remote_host(&self, handle: &RepoHandle) -> RemoteHost {
        let Ok(repo) = open_repo(handle) else {
            return RemoteHost::Unknown;
        };
        let Ok(remotes) = repo.remotes() else {
            return RemoteHost::Unknown;
        };
        if remotes.is_empty() {
            return RemoteHost::Local;
        }
        repo.find_remote("origin")
            .ok()
            .or_else(|| repo.find_remote(remotes.get(0).ok()??).ok())
            .and_then(|remote| remote.url().ok().and_then(parse_remote_host))
            .map(RemoteHost::Hosted)
            .unwrap_or_default()
    }

    fn refs(&self, repo: &RepoHandle) -> Result<Vec<Ref>> {
        let git_repo = open_repo(repo)?;
        let head_ref = git_repo.head().ok();
        let head_full_name = head_ref
            .as_ref()
            .and_then(|r| r.name().ok().map(ToOwned::to_owned));
        let is_detached = git_repo.head_detached().unwrap_or(false);

        let mut out = Vec::new();

        if is_detached
            && let Some(head) = &head_ref
            && let Ok(commit) = head.peel_to_commit()
        {
            out.push(Ref {
                full_name: "HEAD".to_string(),
                short_name: "HEAD".to_string(),
                kind: RefKind::Head,
                target: oid_to_commit_id(commit.id())?,
                is_head: true,
                upstream: None,
                ahead: None,
                behind: None,
            });
        }

        // Local branches with upstream and ahead/behind tracking counts.
        let local_branches = git_repo
            .branches(Some(BranchType::Local))
            .map_err(|err| git_err("list local branches", err))?;
        for entry in local_branches {
            let (branch, _) = entry.map_err(|err| git_err("read local branch", err))?;
            let Some(short_name) = branch.name().ok().flatten().map(ToOwned::to_owned) else {
                continue;
            };
            let reference = branch.get();
            let Ok(full_name) = reference.name().map(ToOwned::to_owned) else {
                continue;
            };
            let Ok(commit) = reference.peel_to_commit() else {
                continue;
            };
            let target = oid_to_commit_id(commit.id())?;
            let is_head = !is_detached && head_full_name.as_deref() == Some(full_name.as_str());

            let (upstream, ahead, behind) = match branch.upstream() {
                Ok(up_branch) => {
                    let up_name = up_branch.name().ok().flatten().map(ToOwned::to_owned);
                    let (ahead, behind) = match up_branch.get().peel_to_commit() {
                        Ok(up_commit) => git_repo
                            .graph_ahead_behind(commit.id(), up_commit.id())
                            .map(|(a, b)| (Some(a as u32), Some(b as u32)))
                            .unwrap_or((None, None)),
                        Err(_) => (None, None),
                    };
                    (up_name, ahead, behind)
                }
                Err(_) => (None, None, None),
            };

            out.push(Ref {
                full_name,
                short_name,
                kind: RefKind::LocalBranch,
                target,
                is_head,
                upstream,
                ahead,
                behind,
            });
        }

        // Remote-tracking branches (skipping symbolic `<remote>/HEAD` pointers).
        let remote_branches = git_repo
            .branches(Some(BranchType::Remote))
            .map_err(|err| git_err("list remote branches", err))?;
        for entry in remote_branches {
            let (branch, _) = entry.map_err(|err| git_err("read remote branch", err))?;
            let Some(short_name) = branch.name().ok().flatten().map(ToOwned::to_owned) else {
                continue;
            };
            let reference = branch.get();
            if reference.symbolic_target().ok().flatten().is_some() || short_name.ends_with("/HEAD")
            {
                continue;
            }
            let Ok(full_name) = reference.name().map(ToOwned::to_owned) else {
                continue;
            };
            let Ok(commit) = reference.peel_to_commit() else {
                continue;
            };
            out.push(Ref {
                full_name,
                short_name,
                kind: RefKind::RemoteBranch,
                target: oid_to_commit_id(commit.id())?,
                is_head: false,
                upstream: None,
                ahead: None,
                behind: None,
            });
        }

        // Tags (both lightweight and annotated tags peeled to commits).
        let tag_refs = git_repo
            .references_glob("refs/tags/*")
            .map_err(|err| git_err("list tags", err))?;
        for entry in tag_refs {
            let Ok(reference) = entry else {
                continue;
            };
            let Ok(full_name) = reference.name().map(ToOwned::to_owned) else {
                continue;
            };
            let Ok(commit) = reference.peel_to_commit() else {
                continue;
            };
            let short_name = full_name
                .strip_prefix("refs/tags/")
                .unwrap_or(&full_name)
                .to_string();
            out.push(Ref {
                full_name,
                short_name,
                kind: RefKind::Tag,
                target: oid_to_commit_id(commit.id())?,
                is_head: false,
                upstream: None,
                ahead: None,
                behind: None,
            });
        }

        out.sort_by(|a, b| {
            b.is_head
                .cmp(&a.is_head)
                .then_with(|| a.kind.cmp(&b.kind))
                .then_with(|| a.short_name.cmp(&b.short_name))
        });
        Ok(out)
    }

    fn walk(
        &self,
        repo: &RepoHandle,
        spec: &WalkSpec,
        on_batch: &mut dyn FnMut(Vec<CommitSummary>),
    ) -> Result<()> {
        let git_repo = open_repo(repo)?;
        let mut revwalk = git_repo
            .revwalk()
            .map_err(|err| git_err("init revwalk", err))?;
        revwalk
            .set_sorting(Sort::TOPOLOGICAL | Sort::TIME)
            .map_err(|err| git_err("configure revwalk sorting", err))?;
        if spec.filter.first_parent {
            revwalk
                .simplify_first_parent()
                .map_err(|err| git_err("simplify revwalk first-parent", err))?;
        }

        let pushed = push_walk_roots(&git_repo, &mut revwalk, spec)?;
        if pushed == 0 {
            return Ok(());
        }

        let first_limit = spec.first_batch_size.max(1);
        let next_limit = spec.batch_size.max(1);
        let mut current_limit = first_limit;
        let mut batch = Vec::with_capacity(current_limit);

        for (emitted, oid_res) in revwalk.enumerate() {
            if spec.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if let Some(max) = spec.max_count
                && emitted >= max
            {
                break;
            }

            let oid = oid_res.map_err(|err| git_err("iterate revwalk", err))?;
            let commit = git_repo
                .find_commit(oid)
                .map_err(|err| git_err("find commit in walk", err))?;
            batch.push(commit_to_summary(&commit)?);

            if batch.len() >= current_limit {
                current_limit = next_limit;
                let ready = std::mem::replace(&mut batch, Vec::with_capacity(current_limit));
                on_batch(ready);
            }
        }

        if !batch.is_empty() {
            on_batch(batch);
        }
        Ok(())
    }

    fn commit_details(&self, repo: &RepoHandle, id: &CommitId) -> Result<CommitDetails> {
        let git_repo = open_repo(repo)?;
        let oid = commit_id_to_oid(id)?;
        let commit = git_repo
            .find_commit(oid)
            .map_err(|err| git_err(&format!("find commit {id}"), err))?;

        let summary_info = commit_to_summary(&commit)?;
        let committer = commit.committer();
        let committer_name = String::from_utf8_lossy(committer.name_bytes()).into_owned();
        let committer_email = String::from_utf8_lossy(committer.email_bytes()).into_owned();
        let message = String::from_utf8_lossy(commit.message_bytes()).into_owned();

        let new_tree = commit
            .tree()
            .map_err(|err| git_err("load commit tree", err))?;
        let old_tree = if commit.parent_count() > 0 {
            Some(
                commit
                    .parent(0)
                    .and_then(|p| p.tree())
                    .map_err(|err| git_err("load first-parent tree", err))?,
            )
        } else {
            None
        };

        let mut diff_opts = DiffOptions::new();
        let mut git_diff = git_repo
            .diff_tree_to_tree(old_tree.as_ref(), Some(&new_tree), Some(&mut diff_opts))
            .map_err(|err| git_err("diff commit trees", err))?;
        let mut find_opts = DiffFindOptions::new();
        find_opts.renames(true);
        git_diff
            .find_similar(Some(&mut find_opts))
            .map_err(|err| git_err("detect renames", err))?;

        let num_deltas = git_diff.deltas().len();
        let mut files = Vec::with_capacity(num_deltas);
        for idx in 0..num_deltas {
            let Some(delta) = git_diff.get_delta(idx) else {
                continue;
            };
            let (kind, is_submodule) = classify_delta(&delta);
            let (path, old_path) = extract_delta_paths(&delta, kind);
            let is_binary = !is_submodule && delta_is_binary(&git_repo, &delta);

            let (additions, deletions) = if is_submodule {
                submodule_stats(&delta)
            } else if is_binary {
                (0, 0)
            } else {
                match Patch::from_diff(&git_diff, idx) {
                    Ok(Some(patch)) => patch
                        .line_stats()
                        .map(|(_, a, d)| (a as u32, d as u32))
                        .unwrap_or((0, 0)),
                    _ => (0, 0),
                }
            };

            files.push(ChangedFile {
                path,
                old_path,
                kind,
                additions,
                deletions,
                is_binary,
                is_submodule,
            });
        }

        Ok(CommitDetails {
            summary_info,
            committer_name,
            committer_email,
            message,
            files,
        })
    }

    fn diff(&self, repo: &RepoHandle, spec: &DiffSpec) -> Result<Diff> {
        let git_repo = open_repo(repo)?;
        match &spec.target {
            DiffTarget::Group(group) => {
                let mut opts = diff_options(spec);
                opts.include_typechange(true);
                let diff = match group {
                    ChangeGroup::Staged => {
                        let tree = match git_repo.head() {
                            Ok(head) => {
                                Some(head.peel_to_tree().map_err(|e| git_err("HEAD tree", e))?)
                            }
                            Err(e) if e.code() == ErrorCode::UnbornBranch => None,
                            Err(e) => return Err(git_err("resolve HEAD", e)),
                        };
                        git_repo.diff_tree_to_index(tree.as_ref(), None, Some(&mut opts))
                    }
                    ChangeGroup::Unstaged | ChangeGroup::Untracked => {
                        if *group == ChangeGroup::Untracked {
                            opts.include_untracked(true)
                                .recurse_untracked_dirs(true)
                                .show_untracked_content(true);
                        }
                        git_repo.diff_index_to_workdir(None, Some(&mut opts))
                    }
                    ChangeGroup::Conflicted => {
                        return Err(Error::Unsupported {
                            message: "Open a conflict to resolve it.".into(),
                        });
                    }
                }
                .map_err(|e| git_err("diff group", e))?;
                collect_diff(&git_repo, diff, None, spec)
            }
            DiffTarget::Changes {
                scope,
                path,
                old_path,
            } => {
                let stamp = || {
                    if *scope == DiffScopePreference::Unstaged
                        && spec.whitespace == WhitespaceMode::None
                    {
                        crate::discard::stamp(repo, path)
                    } else {
                        None
                    }
                };
                let before = stamp();
                let mut opts = diff_options(spec);
                opts.disable_pathspec_match(true)
                    .pathspec(path.as_str())
                    .include_typechange(true);
                if let Some(old) = old_path {
                    opts.pathspec(old.as_str());
                }
                if *scope != DiffScopePreference::Staged {
                    opts.include_untracked(true)
                        .recurse_untracked_dirs(true)
                        .show_untracked_content(true);
                }
                let tree = match scope {
                    DiffScopePreference::Unstaged => None,
                    _ => match git_repo.head() {
                        Ok(head) => Some(head.peel_to_tree().map_err(|e| git_err("HEAD tree", e))?),
                        Err(e) if e.code() == ErrorCode::UnbornBranch => None,
                        Err(e) => return Err(git_err("resolve HEAD", e)),
                    },
                };
                let diff = match scope {
                    DiffScopePreference::Unstaged => {
                        git_repo.diff_index_to_workdir(None, Some(&mut opts))
                    }
                    DiffScopePreference::Staged => {
                        git_repo.diff_tree_to_index(tree.as_ref(), None, Some(&mut opts))
                    }
                    DiffScopePreference::All => {
                        git_repo.diff_tree_to_workdir_with_index(tree.as_ref(), Some(&mut opts))
                    }
                }
                .map_err(|e| git_err("diff changes", e))?;
                let mut preview = collect_diff(&git_repo, diff, Some(path), spec)?;
                if before.is_some() && before == stamp() {
                    preview.worktree = before;
                }
                Ok(preview)
            }
            DiffTarget::Commit {
                commit,
                parent,
                path,
            } => diff_commit(&git_repo, commit, parent.as_ref(), path.as_deref(), spec),
        }
    }
}

fn diff_commit(
    git_repo: &Repository,
    commit_id: &CommitId,
    explicit_parent: Option<&CommitId>,
    filter_path: Option<&str>,
    spec: &DiffSpec,
) -> Result<Diff> {
    let commit_oid = commit_id_to_oid(commit_id)?;
    let commit = git_repo
        .find_commit(commit_oid)
        .map_err(|err| git_err(&format!("find commit {commit_id}"), err))?;
    let new_tree = commit
        .tree()
        .map_err(|err| git_err("load commit tree", err))?;

    let old_tree = if let Some(parent_id) = explicit_parent {
        let parent_oid = commit_id_to_oid(parent_id)?;
        let parent_commit = git_repo
            .find_commit(parent_oid)
            .map_err(|err| git_err(&format!("find parent commit {parent_id}"), err))?;
        Some(
            parent_commit
                .tree()
                .map_err(|err| git_err("load explicit parent tree", err))?,
        )
    } else if commit.parent_count() > 0 {
        Some(
            commit
                .parent(0)
                .and_then(|p| p.tree())
                .map_err(|err| git_err("load first-parent tree", err))?,
        )
    } else {
        None
    };

    let mut diff_opts = diff_options(spec);
    let git_diff = git_repo
        .diff_tree_to_tree(old_tree.as_ref(), Some(&new_tree), Some(&mut diff_opts))
        .map_err(|err| git_err("diff commit trees", err))?;
    collect_diff(git_repo, git_diff, filter_path, spec)
}

fn diff_options(spec: &DiffSpec) -> DiffOptions {
    let mut diff_opts = DiffOptions::new();
    diff_opts.context_lines(spec.context_lines);
    diff_opts.indent_heuristic(true);
    match spec.whitespace {
        WhitespaceMode::None => {}
        WhitespaceMode::IgnoreChanges => {
            diff_opts.ignore_whitespace_change(true);
        }
        WhitespaceMode::IgnoreAll => {
            diff_opts.ignore_whitespace(true);
        }
        WhitespaceMode::IgnoreBlankLines => {
            diff_opts.ignore_blank_lines(true);
        }
        WhitespaceMode::IgnoreEol => {
            diff_opts.ignore_whitespace_eol(true);
        }
    }

    diff_opts
}

fn collect_diff(
    git_repo: &Repository,
    mut git_diff: git2::Diff<'_>,
    filter_path: Option<&str>,
    spec: &DiffSpec,
) -> Result<Diff> {
    // Status only detects renames in the index. Pairing deleted and new
    // worktree paths here would move files across the two Files groups.
    if !matches!(
        spec.target,
        DiffTarget::Group(ChangeGroup::Unstaged | ChangeGroup::Untracked)
    ) {
        let mut find_opts = DiffFindOptions::new();
        find_opts.renames(true);
        git_diff
            .find_similar(Some(&mut find_opts))
            .map_err(|err| git_err("detect renames in diff", err))?;
    }

    let num_deltas = git_diff.deltas().len();
    let mut files = Vec::new();

    for idx in 0..num_deltas {
        let Some(delta) = git_diff.get_delta(idx) else {
            continue;
        };
        if let DiffTarget::Group(group) = spec.target
            && (delta.status() == Delta::Conflicted
                || (group == ChangeGroup::Untracked) != (delta.status() == Delta::Untracked))
        {
            continue;
        }
        let (kind, is_submodule) = classify_delta(&delta);
        let (path, old_path) = extract_delta_paths(&delta, kind);

        if let Some(target_path) = filter_path
            && path != target_path
            && old_path.as_deref() != Some(target_path)
        {
            continue;
        }

        if is_submodule {
            files.push(submodule_diff(&delta, path, old_path)?);
            continue;
        }

        let old_oid_raw = delta.old_file().id();
        let new_oid_raw = delta.new_file().id();
        let old_blob = (!old_oid_raw.is_zero())
            .then(|| git_repo.find_blob(old_oid_raw).ok())
            .flatten();
        let new_blob = (!new_oid_raw.is_zero())
            .then(|| git_repo.find_blob(new_oid_raw).ok())
            .flatten();

        let old_size = old_blob.as_ref().map(|b| b.size() as u64);
        let new_size = new_blob
            .as_ref()
            .map(|b| b.size() as u64)
            .or_else(|| delta.new_file().exists().then(|| delta.new_file().size()));
        // Worktree blobs are not usually present in the object database. libgit2
        // only sets their binary flag after materializing the patch.
        let worktree_patch = if new_oid_raw.is_zero()
            && new_size
                .is_some_and(|size| spec.force_large_files || size <= spec.max_file_bytes as u64)
        {
            Some(
                Patch::from_diff(&git_diff, idx)
                    .map_err(|err| git_err("build worktree patch", err))?,
            )
        } else {
            None
        };
        let is_binary = delta.flags().is_binary()
            || old_blob.as_ref().is_some_and(git2::Blob::is_binary)
            || new_blob.as_ref().is_some_and(git2::Blob::is_binary);

        if is_binary {
            files.push(FileDiff {
                file: ChangedFile {
                    path,
                    old_path,
                    kind,
                    additions: 0,
                    deletions: 0,
                    is_binary: true,
                    is_submodule: false,
                },
                patch: String::new(),
                hunks: Vec::new(),
                ruler_marks: Vec::new(),
                total_new_lines: 0,
                hint: Some(FileSpecialHint::Binary { old_size, new_size }),
            });
            continue;
        }

        let max_bytes = old_size.unwrap_or(0).max(new_size.unwrap_or(0));
        if !spec.force_large_files && max_bytes > spec.max_file_bytes as u64 {
            files.push(FileDiff {
                file: ChangedFile {
                    path,
                    old_path,
                    kind,
                    additions: 0,
                    deletions: 0,
                    is_binary: false,
                    is_submodule: false,
                },
                patch: String::new(),
                hunks: Vec::new(),
                ruler_marks: Vec::new(),
                total_new_lines: 0,
                hint: Some(FileSpecialHint::TooLarge {
                    byte_size: max_bytes,
                    limit_bytes: spec.max_file_bytes,
                }),
            });
            continue;
        }

        let maybe_patch = match worktree_patch {
            Some(patch) => patch,
            None => Patch::from_diff(&git_diff, idx)
                .map_err(|err| git_err(&format!("build patch for `{path}`"), err))?,
        };
        let Some(mut patch) = maybe_patch else {
            files.push(FileDiff {
                file: ChangedFile {
                    path,
                    old_path,
                    kind,
                    additions: 0,
                    deletions: 0,
                    is_binary: false,
                    is_submodule: false,
                },
                patch: String::new(),
                hunks: Vec::new(),
                ruler_marks: Vec::new(),
                total_new_lines: 0,
                hint: None,
            });
            continue;
        };

        let (_, adds, dels) = patch
            .line_stats()
            .map_err(|err| git_err("compute patch line stats", err))?;
        let additions = adds as u32;
        let deletions = dels as u32;

        let num_hunks = patch.num_hunks();
        let mut hunks = Vec::with_capacity(num_hunks);
        for h_idx in 0..num_hunks {
            let (hunk, lines_in_hunk) = patch
                .hunk(h_idx)
                .map_err(|err| git_err("read patch hunk", err))?;
            let mut hunk_adds = 0u32;
            let mut hunk_dels = 0u32;
            for l_idx in 0..lines_in_hunk {
                let line = patch
                    .line_in_hunk(h_idx, l_idx)
                    .map_err(|err| git_err("read patch line", err))?;
                match line.origin() {
                    '+' => hunk_adds += 1,
                    '-' => hunk_dels += 1,
                    _ => {}
                }
            }
            let mark_kind = if hunk_adds > 0 && hunk_dels == 0 {
                RulerMarkKind::Added
            } else if hunk_dels > 0 && hunk_adds == 0 {
                RulerMarkKind::Deleted
            } else {
                RulerMarkKind::Modified
            };
            hunks.push(DiffHunkSummary {
                header: String::from_utf8_lossy(hunk.header())
                    .trim_end()
                    .to_string(),
                old_start: hunk.old_start(),
                old_lines: hunk.old_lines(),
                new_start: hunk.new_start(),
                new_lines: hunk.new_lines(),
                additions: hunk_adds,
                deletions: hunk_dels,
                kind: mark_kind,
            });
        }

        let total_new_lines = new_blob
            .as_ref()
            .map(|b| count_lines(b.content()))
            .or_else(|| {
                hunks
                    .last()
                    .map(|h| h.new_start.saturating_add(h.new_lines))
            })
            .unwrap_or(0);
        let ruler_marks = compute_ruler_marks(&hunks, total_new_lines);
        let buf = patch
            .to_buf()
            .map_err(|err| git_err("format patch text", err))?;
        let patch_text = String::from_utf8_lossy(&buf).into_owned();

        files.push(FileDiff {
            file: ChangedFile {
                path,
                old_path,
                kind,
                additions,
                deletions,
                is_binary: false,
                is_submodule: false,
            },
            patch: patch_text,
            hunks,
            ruler_marks,
            total_new_lines,
            hint: None,
        });
    }

    let (total_additions, total_deletions) = files.iter().fold((0u32, 0u32), |(adds, dels), fd| {
        (
            adds.saturating_add(fd.file.additions),
            dels.saturating_add(fd.file.deletions),
        )
    });
    Ok(Diff {
        worktree: None,
        files,
        total_additions,
        total_deletions,
    })
}

fn push_walk_roots(
    git_repo: &Repository,
    revwalk: &mut git2::Revwalk<'_>,
    spec: &WalkSpec,
) -> Result<usize> {
    let mut pushed = 0usize;
    match &spec.filter.mode {
        GraphScopeMode::AllBranches => {
            if let Ok(head) = git_repo.head()
                && let Ok(commit) = head.peel_to_commit()
                && revwalk.push(commit.id()).is_ok()
            {
                pushed += 1;
            }
            if let Ok(refs) = git_repo.references_glob("refs/heads/*") {
                for reference in refs.flatten() {
                    if let Ok(commit) = reference.peel_to_commit()
                        && revwalk.push(commit.id()).is_ok()
                    {
                        pushed += 1;
                    }
                }
            }
            if !spec.filter.hide_remotes
                && let Ok(refs) = git_repo.references_glob("refs/remotes/*")
            {
                for reference in refs.flatten() {
                    if reference.symbolic_target().ok().flatten().is_some()
                        || reference.name().is_ok_and(|n| n.ends_with("/HEAD"))
                    {
                        continue;
                    }
                    if let Ok(commit) = reference.peel_to_commit()
                        && revwalk.push(commit.id()).is_ok()
                    {
                        pushed += 1;
                    }
                }
            }
            if let Ok(refs) = git_repo.references_glob("refs/tags/*") {
                for reference in refs.flatten() {
                    if let Ok(commit) = reference.peel_to_commit()
                        && revwalk.push(commit.id()).is_ok()
                    {
                        pushed += 1;
                    }
                }
            }
        }
        GraphScopeMode::CurrentBranch => {
            if let Ok(head) = git_repo.head()
                && let Ok(commit) = head.peel_to_commit()
            {
                revwalk
                    .push(commit.id())
                    .map_err(|err| git_err("push HEAD to revwalk", err))?;
                pushed += 1;
            }
        }
        GraphScopeMode::Ref(ref_spec) => {
            let commit = if let Ok(reference) = git_repo.find_reference(ref_spec) {
                reference
                    .peel_to_commit()
                    .map_err(|err| git_err(&format!("peel ref `{ref_spec}`"), err))?
            } else {
                git_repo
                    .revparse_single(ref_spec)
                    .and_then(|obj| obj.peel_to_commit())
                    .map_err(|err| git_err(&format!("resolve ref `{ref_spec}`"), err))?
            };
            revwalk
                .push(commit.id())
                .map_err(|err| git_err(&format!("push `{ref_spec}` to revwalk"), err))?;
            pushed += 1;
        }
    }
    Ok(pushed)
}

pub(super) fn open_repo(handle: &RepoHandle) -> Result<Repository> {
    Repository::open(&handle.workdir)
        .or_else(|_| Repository::open(&handle.common_dir))
        .map_err(|err| git_err(&format!("open {}", handle.workdir.display()), err))
}

fn oid_to_commit_id(oid: Oid) -> Result<CommitId> {
    CommitId::from_bytes(oid.as_bytes())
}

pub(super) fn commit_id_to_oid(id: &CommitId) -> Result<Oid> {
    Oid::from_bytes(id.as_bytes()).map_err(|err| git_err("convert CommitId to git2::Oid", err))
}

fn parse_remote_host(remote: &str) -> Option<String> {
    if remote.contains("://") {
        return url::Url::parse(remote)
            .ok()?
            .host_str()
            .map(str::to_ascii_lowercase);
    }
    // SCP-style SSH: [user@]host:owner/repo.git
    let (authority, _) = remote.split_once(':')?;
    if authority.contains('/') {
        return None;
    }
    Some(authority.rsplit('@').next()?.to_ascii_lowercase())
}

fn other_participants(commit: &Commit<'_>, author_email: &str) -> Vec<CommitParticipant> {
    let mut others = Vec::<CommitParticipant>::new();
    let mut add = |name: &str, email: &str| {
        let email = email.trim();
        if email.eq_ignore_ascii_case(author_email.trim())
            || others.iter().any(|p| p.email.eq_ignore_ascii_case(email))
        {
            return;
        }
        others.push(CommitParticipant {
            name: name.trim().into(),
            email: email.into(),
        });
    };
    // Parse only actual trailers, not attribution examples in the message body.
    if commit.message_bytes().contains(&b'<')
        && let Ok(trailers) = git2::message_trailers_bytes(commit.message_bytes())
    {
        for (key, value) in trailers.iter() {
            if key.eq_ignore_ascii_case(b"Co-authored-by")
                && let Ok(value) = std::str::from_utf8(value)
                && let Some((name, email)) = value
                    .trim()
                    .strip_suffix('>')
                    .and_then(|v| v.rsplit_once('<'))
                && !email.trim().is_empty()
            {
                add(name, email);
            }
        }
    }
    let committer = commit.committer();
    add(
        &String::from_utf8_lossy(committer.name_bytes()),
        &String::from_utf8_lossy(committer.email_bytes()),
    );
    others
}

pub(super) fn commit_to_summary(commit: &Commit<'_>) -> Result<CommitSummary> {
    let id = oid_to_commit_id(commit.id())?;
    let parents = commit
        .parent_ids()
        .map(oid_to_commit_id)
        .collect::<Result<Vec<_>>>()?;
    let author = commit.author();
    let author_name = String::from_utf8_lossy(author.name_bytes()).into_owned();
    let author_email = String::from_utf8_lossy(author.email_bytes()).into_owned();
    let author_time = author.when().seconds();
    let committer_time = commit.committer().when().seconds();
    let summary = commit
        .summary_bytes()
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();

    Ok(CommitSummary {
        id,
        parents,
        author_name,
        other_participants: other_participants(commit, &author_email),
        author_email,
        author_time,
        committer_time,
        summary,
    })
}

fn classify_delta(delta: &DiffDelta<'_>) -> (FileChangeKind, bool) {
    if delta.old_file().mode() == FileMode::Commit || delta.new_file().mode() == FileMode::Commit {
        return (FileChangeKind::Submodule, true);
    }
    let kind = match delta.status() {
        Delta::Added | Delta::Untracked => FileChangeKind::Added,
        Delta::Deleted => FileChangeKind::Deleted,
        Delta::Renamed => FileChangeKind::Renamed,
        Delta::Copied => FileChangeKind::Copied,
        Delta::Typechange => FileChangeKind::TypeChange,
        _ => FileChangeKind::Modified,
    };
    (kind, false)
}

fn extract_delta_paths(delta: &DiffDelta<'_>, kind: FileChangeKind) -> (String, Option<String>) {
    let old_p = delta
        .old_file()
        .path()
        .map(|p| p.to_string_lossy().into_owned());
    let new_p = delta
        .new_file()
        .path()
        .map(|p| p.to_string_lossy().into_owned());

    match kind {
        FileChangeKind::Deleted => (old_p.or(new_p).unwrap_or_default(), None),
        FileChangeKind::Renamed | FileChangeKind::Copied => {
            let path = new_p.clone().or_else(|| old_p.clone()).unwrap_or_default();
            let old_distinct = old_p.filter(|o| Some(o) != new_p.as_ref());
            (path, old_distinct)
        }
        _ => (new_p.or(old_p).unwrap_or_default(), None),
    }
}

fn delta_is_binary(repo: &Repository, delta: &DiffDelta<'_>) -> bool {
    if delta.flags().is_binary() {
        return true;
    }
    for oid in [delta.old_file().id(), delta.new_file().id()] {
        if !oid.is_zero()
            && let Ok(blob) = repo.find_blob(oid)
            && blob.is_binary()
        {
            return true;
        }
    }
    false
}

fn submodule_stats(delta: &DiffDelta<'_>) -> (u32, u32) {
    let old = delta.old_file().id();
    let new = delta.new_file().id();
    if old == new {
        return (0, 0);
    }
    (u32::from(!new.is_zero()), u32::from(!old.is_zero()))
}

fn submodule_diff(
    delta: &DiffDelta<'_>,
    path: String,
    old_path: Option<String>,
) -> Result<FileDiff> {
    let pointer = |id: Oid| (!id.is_zero()).then(|| oid_to_commit_id(id)).transpose();
    let old_oid = pointer(delta.old_file().id())?;
    let new_oid = pointer(delta.new_file().id())?;
    let (additions, deletions) = submodule_stats(delta);
    let mut patch = String::new();
    let mut hunks = Vec::new();
    if old_oid != new_oid {
        let (header, kind) = match (old_oid, new_oid) {
            (None, _) => ("@@ -0,0 +1 @@", RulerMarkKind::Added),
            (_, None) => ("@@ -1 +0,0 @@", RulerMarkKind::Deleted),
            _ => ("@@ -1 +1 @@", RulerMarkKind::Modified),
        };
        patch = format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n{header}\n");
        if let Some(old) = old_oid {
            patch.push_str(&format!("-Subproject commit {old}\n"));
        }
        if let Some(new) = new_oid {
            patch.push_str(&format!("+Subproject commit {new}\n"));
        }
        hunks.push(DiffHunkSummary {
            header: header.into(),
            old_start: deletions,
            old_lines: deletions,
            new_start: additions,
            new_lines: additions,
            additions,
            deletions,
            kind,
        });
    }
    let total_new_lines = u32::from(new_oid.is_some());
    Ok(FileDiff {
        file: ChangedFile {
            path,
            old_path,
            kind: FileChangeKind::Submodule,
            additions,
            deletions,
            is_binary: false,
            is_submodule: true,
        },
        patch,
        ruler_marks: compute_ruler_marks(&hunks, total_new_lines),
        hunks,
        total_new_lines,
        hint: Some(FileSpecialHint::SubmodulePointer { old_oid, new_oid }),
    })
}

fn count_lines(bytes: &[u8]) -> u32 {
    if bytes.is_empty() {
        return 0;
    }
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count() as u32;
    if bytes.last() == Some(&b'\n') {
        newlines
    } else {
        newlines.saturating_add(1)
    }
}

pub(super) fn git_err(context: &str, err: git2::Error) -> Error {
    Error::Git {
        command: context.to_string(),
        exit_code: None,
        stderr: err.message().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SystemGitEnvironment;
    use app_core::model::GraphFilter;
    use app_core::port::GitEnvironment as _;
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    fn run_git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .args([
                "-c",
                "commit.gpgSign=false",
                "-c",
                "tag.gpgSign=false",
                "-c",
                "core.hooksPath=.git/no-hooks",
            ])
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "Alice")
            .env("GIT_AUTHOR_EMAIL", "alice@example.com")
            .env("GIT_COMMITTER_NAME", "Alice")
            .env("GIT_COMMITTER_EMAIL", "alice@example.com")
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .expect("git command should execute");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn submodule_counts_agree_across_history_and_diff() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        run_git(root, &["init", "-b", "main"]);
        let repo = SystemGitEnvironment.discover_repo(root).unwrap();
        let reader = Git2Reader;
        for (step, pointer, expected) in [
            ("add", Some("1"), (1, 0)),
            ("update", Some("2"), (1, 1)),
            ("delete", None, (0, 1)),
        ] {
            if let Some(digit) = pointer {
                let entry = format!("160000,{},vendor/library", digit.repeat(40));
                run_git(root, &["update-index", "--add", "--cacheinfo", &entry]);
            } else {
                run_git(root, &["update-index", "--force-remove", "vendor/library"]);
            }
            fs::write(root.join("log"), format!("{step}\n")).unwrap();
            run_git(root, &["add", "log"]);
            run_git(root, &["commit", "-m", step]);
            let head = reader.head_oid(&repo).unwrap().unwrap();
            let details = reader.commit_details(&repo, &head).unwrap();
            let link = details.files.iter().find(|f| f.is_submodule).unwrap();
            assert_eq!((link.additions, link.deletions), expected, "{step}");
            let scoped = DiffSpec::for_commit_file(head, None, Some(link.path.clone()));
            let one = reader.diff(&repo, &scoped).unwrap();
            assert_eq!(&one.files[0].file, link);
            assert_eq!((one.total_additions, one.total_deletions), expected);
            let file = &one.files[0];
            assert_eq!(file.hunks.len(), 1);
            let hunk = &file.hunks[0];
            assert_eq!((hunk.new_lines, hunk.old_lines), expected);
            assert!(file.patch.contains(&hunk.header));
            assert_eq!(file.ruler_marks.len(), 1);
            assert_eq!(file.ruler_marks[0].kind, hunk.kind);
            let all = reader
                .diff(&repo, &DiffSpec::for_commit_file(head, None, None))
                .unwrap();
            assert_eq!(all.total_additions, expected.0 + 1);
            assert_eq!(all.files.iter().map(|f| f.hunks.len()).sum::<usize>(), 2);
            assert_eq!(all.total_deletions, expected.1 + u32::from(step != "add"));
        }
    }

    #[test]
    fn history_participants_and_remote_host() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        run_git(root, &["init", "-b", "main"]);
        run_git(
            root,
            &[
                "commit",
                "--allow-empty",
                "--author",
                "Bob <bob@example.com>",
                "-m",
                "Example\n\nCo-authored-by: Not a trailer <skip@example.com>\n\nSome body text.\n\nCo-authored-by: Carol <carol@example.com>\nco-authored-by: Alias <BOB@EXAMPLE.COM>\nCo-authored-by: Alias <CAROL@example.com>\nSigned-off-by: Dave <dave@example.com>",
            ],
        );
        let handle = SystemGitEnvironment.discover_repo(root).unwrap();
        let reader = Git2Reader;
        let head = reader.head_oid(&handle).unwrap().unwrap();
        let summary = reader.commit_details(&handle, &head).unwrap().summary_info;
        assert_eq!(summary.author_name, "Bob");
        assert_eq!(
            summary
                .other_participants
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["Carol", "Alice"]
        );
        assert_eq!(reader.remote_host(&handle), RemoteHost::Local);
        run_git(
            root,
            &["remote", "add", "upstream", "https://example.org/o/r.git"],
        );
        assert_eq!(
            reader.remote_host(&handle),
            RemoteHost::Hosted("example.org".into())
        );
        run_git(root, &["remote", "add", "origin", "git@GitHub.com:o/r.git"]);
        assert_eq!(
            reader.remote_host(&handle),
            RemoteHost::Hosted("github.com".into())
        );
        assert_eq!(
            parse_remote_host("ssh://git@github.com:22/o/r.git").as_deref(),
            Some("github.com")
        );
    }

    #[test]
    fn reads_refs_walks_commits_and_computes_diffs_with_special_hints() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        run_git(root, &["init", "-b", "main"]);

        // Commit 1 (root): text file + binary file
        fs::write(root.join("hello.txt"), "line 1\nline 2\nline 3\n").unwrap();
        fs::write(root.join("icon.bin"), [0u8, 159, 146, 150, 0, 1, 2]).unwrap();
        run_git(root, &["add", "."]);
        run_git(root, &["commit", "-m", "feat: initial commit"]);

        // Tag v0.1.0
        run_git(root, &["tag", "v0.1.0"]);

        // Commit 2: rename + whitespace/content edit + oversized file
        fs::remove_file(root.join("hello.txt")).unwrap();
        fs::write(
            root.join("greeting.txt"),
            "line 1\n  line 2  \nline 3\nline 4\n",
        )
        .unwrap();
        fs::write(root.join("big.txt"), "x\n".repeat(1_024)).unwrap();
        run_git(root, &["add", "-A"]);
        run_git(root, &["commit", "-m", "refactor: rename and expand"]);

        let env = SystemGitEnvironment::new();
        let handle = env.discover_repo(root).unwrap();
        let reader = Git2Reader::new();

        // HEAD & refs
        let head = reader.head_oid(&handle).unwrap().expect("HEAD exists");
        let refs = reader.refs(&handle).unwrap();
        assert!(refs.iter().any(|r| r.short_name == "main" && r.is_head));
        assert!(
            refs.iter()
                .any(|r| r.short_name == "v0.1.0" && r.kind == RefKind::Tag)
        );

        // Streaming walk with small batch size
        let mut batches = Vec::new();
        let spec = WalkSpec {
            filter: GraphFilter::default(),
            first_batch_size: 1,
            batch_size: 1,
            max_count: None,
            cancel: app_core::CancellationToken::new(),
        };
        reader
            .walk(&handle, &spec, &mut |batch| batches.push(batch))
            .unwrap();
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0][0].id, head);
        assert_eq!(batches[0][0].summary, "refactor: rename and expand");
        let root_id = batches[1][0].id;

        // Commit details including rename detection
        let details = reader.commit_details(&handle, &head).unwrap();
        assert_eq!(details.summary_info.author_name, "Alice");
        assert!(details.files.iter().any(|f| f.path == "greeting.txt"
            && f.old_path.as_deref() == Some("hello.txt")
            && f.kind == FileChangeKind::Renamed));

        // Binary file hint on root commit
        let root_diff = reader
            .diff(
                &handle,
                &DiffSpec::for_commit_file(root_id, None, Some("icon.bin".to_string())),
            )
            .unwrap();
        assert_eq!(root_diff.files.len(), 1);
        assert!(matches!(
            root_diff.files[0].hint,
            Some(FileSpecialHint::Binary { .. })
        ));

        // Oversized file hint when max_file_bytes is small, and forced render
        let mut large_spec = DiffSpec::for_commit_file(head, None, Some("big.txt".to_string()));
        large_spec.max_file_bytes = 256;
        let gated = reader.diff(&handle, &large_spec).unwrap();
        assert!(matches!(
            gated.files[0].hint,
            Some(FileSpecialHint::TooLarge {
                limit_bytes: 256,
                ..
            })
        ));
        large_spec.force_large_files = true;
        let forced = reader.diff(&handle, &large_spec).unwrap();
        assert!(forced.files[0].hint.is_none());
        assert!(!forced.files[0].patch.is_empty());

        // Single-file renamed diff with whitespace ignore
        let mut ws_spec = DiffSpec::for_commit_file(head, None, Some("greeting.txt".to_string()));
        let full_text_diff = reader.diff(&handle, &ws_spec).unwrap();
        assert_eq!(full_text_diff.files.len(), 1);
        assert_eq!(full_text_diff.files[0].file.kind, FileChangeKind::Renamed);
        assert_eq!(full_text_diff.files[0].file.additions, 2); // `  line 2  ` + `line 4`

        ws_spec.whitespace = WhitespaceMode::IgnoreAll;
        let ignored_ws_diff = reader.diff(&handle, &ws_spec).unwrap();
        assert_eq!(ignored_ws_diff.files[0].file.additions, 1); // only `line 4`
        assert!(!ignored_ws_diff.files[0].ruler_marks.is_empty());
    }
}
