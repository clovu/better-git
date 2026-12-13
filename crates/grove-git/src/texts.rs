//! Explicit, bounded text reads for the composer and root ignore editor.
use crate::reader::open_repo;
use grove_core::{Error, Result, model::RepoHandle};
use std::{fs, io::Write, path::Path};
const LIMIT: usize = 1024 * 1024;
fn error(e: impl ToString) -> Error {
    Error::Config {
        message: e.to_string(),
    }
}
fn read(path: &Path) -> Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.is_file() && m.len() <= LIMIT as u64 => {
            let text = fs::read_to_string(path).map_err(error)?;
            if text.contains('\0') {
                return Err(error("Binary text is not supported"));
            }
            Ok(Some(text))
        }
        _ => Err(error(format!(
            "Expected a regular text file up to 1 MiB: {}",
            path.display()
        ))),
    }
}
pub fn ignore_text(repo: &RepoHandle) -> Result<Option<String>> {
    read(&repo.workdir.join(".gitignore"))
}
pub fn save_ignore(repo: &RepoHandle, original: &Option<String>, text: &str) -> Result<()> {
    if text.len() > LIMIT || text.contains('\0') {
        return Err(error("Invalid or oversized .gitignore"));
    }
    let path = repo.workdir.join(".gitignore");
    let mut temp = tempfile::NamedTempFile::new_in(&repo.workdir).map_err(error)?;
    temp.write_all(text.as_bytes()).map_err(error)?;
    if &ignore_text(repo)? != original {
        return Err(error(
            ".gitignore changed externally. Reopen it before saving.",
        ));
    }
    if original.is_some() {
        temp.as_file()
            .set_permissions(fs::symlink_metadata(&path).map_err(error)?.permissions())
            .map_err(error)?;
        temp.persist(path).map_err(error)?;
    } else {
        temp.persist_noclobber(path).map_err(error)?;
    }
    Ok(())
}
pub fn messages(repo: &RepoHandle, template: bool) -> Result<Vec<String>> {
    let git = open_repo(repo)?;
    if template {
        let config = git.config().map_err(error)?;
        let path = config
            .get_path("commit.template")
            .map_err(|_| error("Set commit.template in your Git configuration first."))?;
        let text =
            read(&repo.workdir.join(path))?.ok_or_else(|| error("Commit template not found"))?;
        let prefix = config
            .get_string("core.commentChar")
            .ok()
            .filter(|v| v != "auto")
            .unwrap_or_else(|| "#".into());
        let message = text
            .lines()
            .filter(|l| !l.starts_with(&prefix))
            .collect::<Vec<_>>()
            .join("\n");
        return Ok(vec![message.trim_end().to_owned()]);
    }
    let mut messages = Vec::new();
    let mut next = git.head().and_then(|r| r.peel_to_commit()).ok();
    for _ in 0..10 {
        let Some(commit) = next else { break };
        if let Some(msg) = commit.message().ok().filter(|m| m.len() <= LIMIT) {
            messages.push(msg.trim_end().to_owned());
        }
        next = commit.parent(0).ok();
    }
    Ok(messages)
}
