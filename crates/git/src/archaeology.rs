//! File queries are anchored at an immutable revision. Never read a worktree file.
use crate::reader::{commit_id_to_oid, git_err, open_repo};
use app_core::{
    Error, Result,
    model::{CommitId, DEFAULT_MAX_DIFF_FILE_BYTES, RepoHandle},
    op::history::{FileRevision, SearchHit},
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

pub(super) fn file_text(repo: &RepoHandle, at: CommitId, path: &str) -> Result<String> {
    let git = open_repo(repo)?;
    let tree = git
        .find_commit(commit_id_to_oid(&at)?)
        .and_then(|c| c.tree())
        .map_err(|e| git_err("read commit tree", e))?;
    let entry = tree
        .get_path(Path::new(path))
        .map_err(|e| git_err("find file at revision", e))?;
    let blob = git
        .find_blob(entry.id())
        .map_err(|e| git_err("read file at revision", e))?;
    if blob.size() > DEFAULT_MAX_DIFF_FILE_BYTES {
        return Err(unavailable("File exceeds the 1.5 MiB preview limit."));
    }
    if blob.is_binary() {
        return Err(unavailable("Binary file. No text preview available."));
    }
    String::from_utf8(blob.content().to_vec()).map_err(|_| unavailable("File is not UTF-8 text."))
}
