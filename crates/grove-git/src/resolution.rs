//! Only regular, bounded UTF-8 conflicts. Other cases stay with external tools.
use crate::{discard::stamp, reader::open_repo, writer::run};
use grove_core::{
    Error, Result,
    event::EventSink,
    model::{DEFAULT_MAX_DIFF_FILE_BYTES, RepoHandle},
    op::{
        integration::Sequence,
        resolution::{ConflictFile, has_markers},
    },
};
use std::{fs, io::Write, path::Path};
fn unsupported() -> Error {
    Error::Unsupported{message:"Expected a regular UTF-8 text conflict. Resolve this file externally, then stage it with Git.".into()}
}
fn io(err: std::io::Error) -> Error {
    Error::Config {
        message: err.to_string(),
    }
}
pub(super) fn read(handle: &RepoHandle, path: &str) -> Result<ConflictFile> {
    let repo = open_repo(handle)?;
    let index = repo.index().map_err(|_| unsupported())?;
    let stamp = stamp(handle, path)
        .filter(|s| s.content.is_some())
        .ok_or_else(unsupported)?;
    let c = index
        .conflict_get(Path::new(path))
        .map_err(|_| unsupported())?;
    let content = |entry: git2::IndexEntry| {
        if !matches!(entry.mode, 0o100644 | 0o100755) || entry.path != path.as_bytes() {
            return Err(unsupported());
        }
        let blob = repo.find_blob(entry.id).map_err(|_| unsupported())?;
        if blob.size() > DEFAULT_MAX_DIFF_FILE_BYTES || blob.is_binary() {
            return Err(unsupported());
        }
        String::from_utf8(blob.content().to_vec()).map_err(|_| unsupported())
    };
    let text = fs::read_to_string(handle.workdir.join(path)).map_err(io)?;
    if text.contains('\0') {
        return Err(unsupported());
    }
    let progress = crate::integration::progress(handle)?;
    let rebasing = progress
        .as_ref()
        .is_some_and(|p| p.sequence == Sequence::Rebase);
    let short = |id: &str| {
        repo.references().ok()?.flatten().find_map(|r| {
            if !r.is_branch() && !r.is_remote() {
                return None;
            }
            (r.target()?.to_string() == id)
                .then(|| r.shorthand().ok().map(str::to_owned))
                .flatten()
        })
    };
    let labels = if rebasing {
        let read = |key: &str| {
            fs::read_to_string(repo.path().join("rebase-merge").join(key))
                .unwrap_or_default()
                .trim()
                .trim_start_matches("refs/heads/")
                .to_owned()
        };
        [
            format!(
                "Target · {}",
                short(&read("onto")).unwrap_or_else(|| "HEAD".into())
            ),
            format!("Your commit · {}", read("head-name")),
        ]
    } else {
        let current = repo
            .head()
            .ok()
            .and_then(|r| r.shorthand().ok().map(str::to_owned))
            .unwrap_or_else(|| "HEAD".into());
        let incoming = progress
            .as_ref()
            .and_then(|p| short(&p.incoming))
            .unwrap_or_else(|| "Incoming".into());
        [current, incoming]
    };
    Ok(ConflictFile {
        stamp,
        text,
        left: content(c.our.ok_or_else(unsupported)?)?,
        right: content(c.their.ok_or_else(unsupported)?)?,
        base: c.ancestor.map(content).transpose()?,
        labels,
        rebasing,
    })
}

pub(super) fn apply(
    handle: &RepoHandle,
    review: &ConflictFile,
    text: &str,
    sink: &dyn EventSink,
) -> Result<()> {
    let name = &review.stamp.path;
    if text.contains('\0') || text.len() > DEFAULT_MAX_DIFF_FILE_BYTES || has_markers(text) {
        return Err(Error::Unsupported {
            message: "Check result size and remove remaining conflict markers before staging."
                .into(),
        });
    }
    if read(handle, name)? != *review {
        return Err(Error::Unsupported {
            message: "File or index changed since review. Your edits have not been applied.".into(),
        });
    }
    let path = handle.workdir.join(name);
    let mut tmp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or_else(unsupported)?).map_err(io)?;
    tmp.write_all(text.as_bytes()).map_err(io)?;
    tmp.as_file()
        .set_permissions(fs::symlink_metadata(&path).map_err(io)?.permissions())
        .map_err(io)?;
    if stamp(handle, name).as_ref() != Some(&review.stamp) {
        return Err(unsupported());
    }
    tmp.persist(path).map_err(|e| io(e.error))?;
    run(
        handle,
        &["--literal-pathspecs", "add", "--", name],
        None,
        sink,
    )
}
