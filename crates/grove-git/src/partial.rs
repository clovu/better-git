//! Construct a single-file edit from the reviewed, unfiltered source coordinates.
use std::path::Path;

use grove_core::model::{
    ChangeGroup, DEFAULT_MAX_DIFF_FILE_BYTES, DiffScopePreference as Scope, DiffSpec, DiffTarget,
    FileChangeKind, FileDiff, RepoHandle, WhitespaceMode,
};
use grove_core::op::{PatchSelection, SourceLine, StageSelection};
use grove_core::port::GitReader;
use grove_core::{Error, Result};

use crate::Git2Reader;
use crate::reader::{git_err, open_repo};

fn invalid() -> Error {
    Error::Unsupported {
        message: "Diff or selection changed. Refresh and select changed lines again.".into(),
    }
}

pub(super) fn build(repo: &RepoHandle, request: &StageSelection) -> Result<Vec<u8>> {
    let file = &request.file;
    if request.scope == Scope::All
        || request.scope != file.scope()
        || file.group == ChangeGroup::Conflicted
        || !Git2Reader.status(repo)?.contains(file)
    {
        return Err(invalid());
    }
    let preview = Git2Reader.diff(
        repo,
        &DiffSpec {
            target: DiffTarget::Changes {
                scope: request.scope,
                path: file.path.clone(),
                old_path: file.old_path.clone(),
            },
            context_lines: request.context_lines,
            whitespace: WhitespaceMode::None,
            max_file_bytes: DEFAULT_MAX_DIFF_FILE_BYTES,
            force_large_files: false,
        },
    )?;
    let [diff] = preview.files.as_slice() else {
        return Err(invalid());
    };
    if diff.file.path != file.path
        || diff.patch != request.reviewed_patch
        || diff.hint.is_some()
        || diff.patch.contains(['\0', '\u{fffd}'])
        || diff.hunks.is_empty()
        || !matches!(
            diff.file.kind,
            FileChangeKind::Added
                | FileChangeKind::Deleted
                | FileChangeKind::Modified
                | FileChangeKind::Renamed
        )
    {
        return Err(invalid());
    }
    let reverse = request.scope == Scope::Staged;
    let create = matches!(
        (reverse, diff.file.kind),
        (false, FileChangeKind::Added) | (true, FileChangeKind::Deleted)
    );
    let remove = matches!(
        (reverse, diff.file.kind),
        (true, FileChangeKind::Added) | (false, FileChangeKind::Deleted)
    );
    let git = open_repo(repo)?;
    let index = git.index().map_err(|e| git_err("read index", e))?;
    let path = Path::new(&file.path);
    let (before, mode) = match index.get_path(path, 0) {
        Some(entry) if !create && matches!(entry.mode, 0o100644 | 0o100755) => {
            let blob = git
                .find_blob(entry.id)
                .map_err(|e| git_err("read index blob", e))?;
            if blob.size() > DEFAULT_MAX_DIFF_FILE_BYTES || blob.is_binary() {
                return Err(invalid());
            }
            (blob.content().to_vec(), entry.mode)
        }
        None if create => {
            let prefix = if reverse {
                "deleted file mode "
            } else {
                "new file mode "
            };
            let mode = match diff
                .patch
                .lines()
                .take_while(|l| !l.starts_with("@@ "))
                .find_map(|l| l.strip_prefix(prefix))
            {
                Some("100644") => 0o100644,
                Some("100755") => 0o100755,
                _ => return Err(invalid()),
            };
            (vec![], mode)
        }
        _ => return Err(invalid()),
    };
    let after = project(&before, diff, request.selection, reverse)?;
    if before == after {
        return Err(invalid());
    }
    // Keep the current index path and mode even when unstaging edits to a rename.
    Ok(file_patch(
        &file.path,
        mode,
        &before,
        &after,
        create,
        remove && after.is_empty(),
    ))
}

struct Line<'a> {
    kind: u8,
    old: Option<usize>,
    new: Option<usize>,
    text: &'a [u8],
    hunk: usize,
}

impl Line<'_> {
    fn matches(&self, pos: SourceLine) -> bool {
        match pos {
            SourceLine::Old(n) => self.old == Some(n),
            SourceLine::New(n) => self.new == Some(n),
        }
    }
}

/// Parse only libgit2's freshly rendered hunks. Preserve CR bytes and attach
/// each missing-newline marker to the immediately preceding source line.
fn lines(diff: &FileDiff) -> Result<Vec<Line<'_>>> {
    let mut input = diff
        .patch
        .split_inclusive('\n')
        .skip_while(|l| !l.starts_with("@@ "))
        .peekable();
    let mut result = Vec::new();
    for (hunk, h) in diff.hunks.iter().enumerate() {
        if !input.next().is_some_and(|l| l.starts_with("@@ ")) {
            return Err(invalid());
        }
        let (mut old, mut new) = (h.old_start as usize, h.new_start as usize);
        while input.peek().is_some_and(|l| !l.starts_with("@@ ")) {
            let (&kind, mut text) = input
                .next()
                .unwrap()
                .as_bytes()
                .split_first()
                .ok_or_else(invalid)?;
            if !matches!(kind, b' ' | b'+' | b'-') {
                return Err(invalid());
            }
            if input
                .next_if(|l| l.starts_with("\\ No newline at end of file"))
                .is_some()
            {
                text = text.strip_suffix(b"\n").ok_or_else(invalid)?;
            }
            let has_old = kind != b'+';
            let has_new = kind != b'-';
            result.push(Line {
                kind,
                old: has_old.then_some(old),
                new: has_new.then_some(new),
                text,
                hunk,
            });
            old += usize::from(has_old);
            new += usize::from(has_new);
        }
        if old != (h.old_start + h.old_lines) as usize
            || new != (h.new_start + h.new_lines) as usize
        {
            return Err(invalid());
        }
    }
    if input.next().is_some() {
        return Err(invalid());
    }
    Ok(result)
}

pub(super) fn project(
    before: &[u8],
    diff: &FileDiff,
    selection: PatchSelection,
    reverse: bool,
) -> Result<Vec<u8>> {
    let lines = lines(diff)?;
    let range = match selection {
        PatchSelection::Hunk(_) => None,
        PatchSelection::Lines(a, b) | PatchSelection::UnifiedLines(a, b) => {
            let locate = |pos| {
                lines
                    .iter()
                    .position(|line| line.matches(pos))
                    .ok_or_else(invalid)
            };
            let (a, b) = (locate(a)?, locate(b)?);
            Some(a.min(b)..=a.max(b))
        }
    };
    let mut source = before.split_inclusive(|b| *b == b'\n');
    let mut next = 1;
    let mut after = Vec::new();
    for (ix, line) in lines.iter().enumerate() {
        let selected = match selection {
            PatchSelection::Hunk(h) => h == line.hunk,
            PatchSelection::UnifiedLines(..) => range.as_ref().is_some_and(|r| r.contains(&ix)),
            PatchSelection::Lines(a, b) => {
                range.as_ref().is_some_and(|r| r.contains(&ix))
                    && match (a, b) {
                        (SourceLine::Old(_), SourceLine::Old(_)) => line.old.is_some(),
                        (SourceLine::New(_), SourceLine::New(_)) => line.new.is_some(),
                        _ => true,
                    }
            }
        };
        let input = if reverse { line.new } else { line.old };
        // For zero-context insertions, first copy the gap preceding this hunk.
        let h = &diff.hunks[line.hunk];
        let (start, count) = if reverse {
            (h.new_start, h.new_lines)
        } else {
            (h.old_start, h.old_lines)
        };
        let boundary = start as usize + usize::from(count == 0);
        while next < boundary {
            after.extend_from_slice(source.next().ok_or_else(invalid)?);
            next += 1;
        }
        if let Some(n) = input {
            if n != next || source.next() != Some(line.text) {
                return Err(invalid());
            }
            next += 1;
        }
        if line.kind == b' ' || selected != input.is_some() {
            if !after.is_empty() && !after.ends_with(b"\n") {
                return Err(Error::Unsupported {
                    message: "Select both sides of the final line without a newline.".into(),
                });
            }
            after.extend_from_slice(line.text);
        }
    }
    for text in source {
        after.extend_from_slice(text);
    }
    Ok(after)
}

// Use a full preimage so Git checks the original content, not just a few lines
// of potentially repeated context. No rename or mode change is replayed.
pub(super) fn file_patch(
    path: &str,
    mode: u32,
    before: &[u8],
    after: &[u8],
    create: bool,
    remove: bool,
) -> Vec<u8> {
    let mut escaped = String::new();
    for &b in path.as_bytes() {
        if (b' '..=b'~').contains(&b) && !matches!(b, b'"' | b'\\') {
            escaped.push(b as char);
        } else {
            escaped.push_str(&format!("\\{b:03o}"));
        }
    }
    let a = format!("\"a/{escaped}\"");
    let b = format!("\"b/{escaped}\"");
    let mut header = format!("diff --git {a} {b}\n");
    if create {
        header.push_str(&format!("new file mode {mode:o}\n"));
    }
    if remove {
        header.push_str(&format!("deleted file mode {mode:o}\n"));
    }
    let old = if create { "/dev/null" } else { &a };
    let new = if remove { "/dev/null" } else { &b };
    let range = |data: &[u8]| {
        format!(
            "{},{}",
            usize::from(!data.is_empty()),
            data.split_inclusive(|c| *c == b'\n').count()
        )
    };
    header.push_str(&format!(
        "--- {old}\n+++ {new}\n@@ -{} +{} @@\n",
        range(before),
        range(after)
    ));
    let mut patch = header.into_bytes();
    for (prefix, data) in [(b'-', before), (b'+', after)] {
        for text in data.split_inclusive(|c| *c == b'\n') {
            patch.push(prefix);
            patch.extend_from_slice(text);
            if !text.ends_with(b"\n") {
                patch.extend_from_slice(b"\n\\ No newline at end of file\n");
            }
        }
    }
    patch
}
