//! File queries are anchored at an immutable revision. Never read a worktree file.
use crate::reader::{commit_id_to_oid, git_err, open_repo};
use app_core::{
    Error, Result,
    model::{CommitId, DEFAULT_MAX_DIFF_FILE_BYTES, RepoHandle},
    op::history::{BlameBlock, BlameSpec, FileRevision, SearchHit},
};
use std::{path::Path, process::Command};

fn unavailable(message: &str) -> Error {
    Error::Unsupported {
        message: message.into(),
    }
}

fn output(command: &mut Command, name: &str) -> Result<Vec<u8>> {
    let out = command
        .output()
        .map_err(|e| git_failure(name, None, e.to_string()))?;
    if !out.status.success() {
        return Err(git_failure(
            name,
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).trim().into(),
        ));
    }
    Ok(out.stdout)
}

fn git_failure(name: &str, exit_code: Option<i32>, stderr: String) -> Error {
    Error::Git {
        command: name.into(),
        exit_code,
        stderr,
    }
}

pub(super) fn file_history(
    repo: &RepoHandle,
    at: CommitId,
    path: &str,
) -> Result<Vec<FileRevision>> {
    let data = output(
        Command::new("git").current_dir(&repo.workdir).args([
            "--literal-pathspecs",
            "log",
            "--follow",
            "--find-renames",
            "--no-color",
            "--no-notes",
            "--no-show-signature",
            "-z",
            "--format=%H%x00%an%x00%cs%x00%s",
            "--name-status",
            &at.to_hex(),
            "--",
            path,
        ]),
        "git log --follow",
    )?;
    parse_history(&data)
}

// With --follow, Git emits the historical path alongside every change. Paths
// can contain tabs and newlines, so only NULs may be used as field separators.
fn parse_history(data: &[u8]) -> Result<Vec<FileRevision>> {
    let mut fields = data.split(|b| *b == 0);
    let mut rows = Vec::new();
    let malformed = || unavailable("Incomplete file history record.");
    while let Some(hash) = fields.next() {
        if hash.is_empty() {
            continue;
        }
        let mut next = || fields.next().ok_or_else(malformed);
        let commit = SearchHit {
            id: CommitId::from_hex(&String::from_utf8_lossy(hash))?,
            author: String::from_utf8_lossy(next()?).into_owned(),
            date: String::from_utf8_lossy(next()?).into_owned(),
            subject: String::from_utf8_lossy(next()?).into_owned(),
        };
        let status = next()?.strip_prefix(b"\n").ok_or_else(malformed)?;
        let mut read_path = || {
            std::str::from_utf8(next()?)
                .map(str::to_owned)
                .map_err(|_| unavailable("Non-UTF-8 file name."))
        };
        let previous_path = matches!(status.first(), Some(b'R' | b'C'))
            .then(&mut read_path)
            .transpose()?;
        rows.push(FileRevision {
            commit,
            path: read_path()?,
            previous_path,
            deleted: status == b"D",
        });
    }
    Ok(rows)
}

pub(super) fn file_oid(git: &git2::Repository, at: CommitId, path: &str) -> Result<git2::Oid> {
    let tree = git
        .find_commit(commit_id_to_oid(&at)?)
        .and_then(|c| c.tree())
        .map_err(|e| git_err("read commit tree", e))?;
    let entry = tree
        .get_path(Path::new(path))
        .map_err(|e| git_err("find file at revision", e))?;
    Ok(entry.id())
}

pub(super) fn file_text(repo: &RepoHandle, at: CommitId, path: &str) -> Result<String> {
    let git = open_repo(repo)?;
    let blob = git
        .find_blob(file_oid(&git, at, path)?)
        .map_err(|e| git_err("read file at revision", e))?;
    if blob.size() > DEFAULT_MAX_DIFF_FILE_BYTES {
        return Err(unavailable("File exceeds the 1.5 MiB preview limit."));
    }
    if blob.is_binary() {
        return Err(unavailable("Binary file. No text preview available."));
    }
    String::from_utf8(blob.content().to_vec()).map_err(|_| unavailable("File is not UTF-8 text."))
}

pub(super) fn line_history(
    repo: &RepoHandle,
    at: CommitId,
    path: &str,
    line: usize,
) -> Result<Vec<app_core::op::history::LineRevision>> {
    use app_core::op::history::LineRevision;
    if line == 0 {
        return Err(unavailable("Choose a line number starting at 1."));
    }
    let data = output(
        Command::new("git").current_dir(&repo.workdir).args([
            "--literal-pathspecs",
            "log",
            "--no-color",
            "--no-notes",
            "--no-ext-diff",
            "--no-textconv",
            "--no-show-signature",
            "--format=%x00%H%x00%an%x00%cs%x00%s%x00",
            "-L",
            &format!("{line},{line}:{path}"),
            &at.to_hex(),
            "--",
        ]),
        "git log -L",
    )?;
    let data = String::from_utf8_lossy(&data);
    let fields = data.split('\0').skip(1).collect::<Vec<_>>();
    let (records, rest) = fields.as_chunks::<5>();
    if !rest.is_empty() {
        return Err(unavailable("Incomplete line history record."));
    }
    records
        .iter()
        .map(|[hash, author, date, subject, patch]| {
            let commit = SearchHit {
                id: CommitId::from_hex(hash)?,
                author: author.to_string(),
                date: date.to_string(),
                subject: subject.to_string(),
            };
            let edits = patch
                .lines()
                .skip_while(|line| !line.starts_with("@@ "))
                .filter(|line| line.starts_with(['+', '-']))
                .map(str::to_owned)
                .collect();
            Ok(LineRevision { commit, edits })
        })
        .collect()
}

pub(super) fn blame(repo: &RepoHandle, spec: &BlameSpec) -> Result<Vec<BlameBlock>> {
    let git = open_repo(repo)?;
    let mut options = git2::BlameOptions::new();
    options
        .newest_commit(commit_id_to_oid(&spec.at)?)
        .ignore_whitespace(spec.ignore_whitespace);
    let hunks = git
        .blame_file(Path::new(&spec.path), Some(&mut options))
        .map_err(|e| git_err("blame file", e))?;
    let mut blocks: Vec<BlameBlock> = Vec::new();
    for hunk in hunks.iter() {
        let id = hunk.final_commit_id();
        if let Some(last) = blocks.last_mut()
            && last.commit.id.as_bytes() == id.as_bytes()
        {
            last.count += hunk.lines_in_hunk();
            continue;
        }
        let commit = git
            .find_commit(id)
            .map_err(|e| git_err("read blame commit", e))?;
        blocks.push(BlameBlock {
            first: hunk.final_start_line(),
            count: hunk.lines_in_hunk(),
            commit: crate::reader::commit_to_summary(&commit)?,
        });
    }
    Ok(blocks)
}
