//! Structured read-only Git queries backed by `git2` (`FR-HIST-01..04, 10`, `FR-DIFF-01..05, 10`).
//!
//! Note: `git2::Repository` handles are opened per operation on the calling
//! worker thread because libgit2's `Repository` is not `Sync`.

use git2::{
    BranchType, Commit, Delta, DiffDelta, DiffFindOptions, DiffOptions, ErrorCode, FileMode, Oid,
    Patch, Repository, Sort,
};
use grove_core::model::{
    ChangedFile, CommitDetails, CommitId, CommitSummary, Diff, DiffHunkSummary, DiffSpec,
    DiffTarget, FileChangeKind, FileDiff, FileSpecialHint, GraphScopeMode, Ref, RefKind,
    RepoHandle, RulerMarkKind, WalkSpec, WhitespaceMode, compute_ruler_marks,
};
use grove_core::port::GitReader;
use grove_core::{Error, Result};

/// Thread-safe `GitReader` adapter opening short-lived `git2::Repository` handles.
#[derive(Debug, Clone, Default)]
pub struct Git2Reader;

impl Git2Reader {
    pub fn new() -> Self {
        Self
    }
}

impl GitReader for Git2Reader {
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

            let (additions, deletions) = if is_submodule || is_binary {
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

    let mut git_diff = git_repo
        .diff_tree_to_tree(old_tree.as_ref(), Some(&new_tree), Some(&mut diff_opts))
        .map_err(|err| git_err("diff commit trees", err))?;
    let mut find_opts = DiffFindOptions::new();
    find_opts.renames(true);
    git_diff
        .find_similar(Some(&mut find_opts))
        .map_err(|err| git_err("detect renames in diff", err))?;

    let num_deltas = git_diff.deltas().len();
    let mut files = Vec::new();
    let mut total_additions = 0u32;
    let mut total_deletions = 0u32;

    for idx in 0..num_deltas {
        let Some(delta) = git_diff.get_delta(idx) else {
            continue;
        };
        let (kind, is_submodule) = classify_delta(&delta);
        let (path, old_path) = extract_delta_paths(&delta, kind);

        if let Some(target_path) = filter_path
            && path != target_path
            && old_path.as_deref() != Some(target_path)
        {
            continue;
        }

        let old_oid_raw = delta.old_file().id();
        let new_oid_raw = delta.new_file().id();

        if is_submodule {
            let old_oid = (!old_oid_raw.is_zero())
                .then(|| oid_to_commit_id(old_oid_raw))
                .transpose()?;
            let new_oid = (!new_oid_raw.is_zero())
                .then(|| oid_to_commit_id(new_oid_raw))
                .transpose()?;
            let patch = synthesize_submodule_patch(&path, old_oid.as_ref(), new_oid.as_ref());
            files.push(FileDiff {
                file: ChangedFile {
                    path,
                    old_path,
                    kind,
                    additions: u32::from(new_oid.is_some()),
                    deletions: u32::from(old_oid.is_some()),
                    is_binary: false,
                    is_submodule: true,
                },
                patch,
                hunks: Vec::new(),
                ruler_marks: Vec::new(),
                total_new_lines: 1,
                hint: Some(FileSpecialHint::SubmodulePointer { old_oid, new_oid }),
            });
            continue;
        }

        let old_blob = (!old_oid_raw.is_zero())
            .then(|| git_repo.find_blob(old_oid_raw).ok())
            .flatten();
        let new_blob = (!new_oid_raw.is_zero())
            .then(|| git_repo.find_blob(new_oid_raw).ok())
            .flatten();

        let old_size = old_blob.as_ref().map(|b| b.size() as u64);
        let new_size = new_blob.as_ref().map(|b| b.size() as u64);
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

        let maybe_patch = Patch::from_diff(&git_diff, idx)
            .map_err(|err| git_err(&format!("build patch for `{path}`"), err))?;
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
        total_additions = total_additions.saturating_add(additions);
        total_deletions = total_deletions.saturating_add(deletions);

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

    Ok(Diff {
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

fn open_repo(handle: &RepoHandle) -> Result<Repository> {
    Repository::open(&handle.workdir)
        .or_else(|_| Repository::open(&handle.common_dir))
        .map_err(|err| git_err(&format!("open {}", handle.workdir.display()), err))
}

fn oid_to_commit_id(oid: Oid) -> Result<CommitId> {
    CommitId::from_bytes(oid.as_bytes())
}

fn commit_id_to_oid(id: &CommitId) -> Result<Oid> {
    Oid::from_bytes(id.as_bytes()).map_err(|err| git_err("convert CommitId to git2::Oid", err))
}

fn commit_to_summary(commit: &Commit<'_>) -> Result<CommitSummary> {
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
        Delta::Added => FileChangeKind::Added,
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

fn synthesize_submodule_patch(
    path: &str,
    old_oid: Option<&CommitId>,
    new_oid: Option<&CommitId>,
) -> String {
    let mut out =
        format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n");
    if let Some(old) = old_oid {
        out.push_str(&format!("-Subproject commit {old}\n"));
    }
    if let Some(new) = new_oid {
        out.push_str(&format!("+Subproject commit {new}\n"));
    }
    out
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

fn git_err(context: &str, err: git2::Error) -> Error {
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
    use grove_core::model::GraphFilter;
    use grove_core::port::GitEnvironment as _;
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    fn run_git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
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
            cancel: grove_core::CancellationToken::new(),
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
