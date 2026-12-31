//! Mutations always run through the host Git, never a shell or libgit2.
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::{Duration, Instant};

use app_core::event::{CommandRecord, EventSink, RepoEvent};
use app_core::model::{ChangeGroup, RepoHandle};
use app_core::op::{CommitMode, Operation};
use app_core::port::{GitReader, GitWriter};
use app_core::shared::Shared;
use app_core::{Error, Result};
use regex::Regex;

use crate::Git2Reader;

#[derive(Default)]
pub struct CliWriter {
    locks: Mutex<HashMap<PathBuf, Weak<Mutex<()>>>>,
}

impl CliWriter {
    fn repo_lock(&self, repo: &RepoHandle) -> Shared<()> {
        let key = repo
            .common_dir
            .canonicalize()
            .unwrap_or_else(|_| repo.common_dir.clone());

        let mut locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());

        locks.retain(|_, weak| weak.strong_count() > 0);

        let weak = locks.entry(key).or_default();

        match weak.upgrade() {
            Some(lock) => Shared::from(lock),
            None => {
                let lock = Shared::new(());
                *weak = Arc::downgrade(lock.as_ref());
                lock
            }
        }
    }
}

use app_core::op::sync::{CreateRepo, Sync, Transfer};
impl GitWriter for CliWriter {
    fn remotes(&self, repo: &RepoHandle) -> Result<Vec<String>> {
        crate::sync::remotes(repo)
    }
    fn sync(
        &self,
        repo: &RepoHandle,
        request: &Sync,
        transfer: &Transfer,
        sink: &dyn EventSink,
    ) -> Result<()> {
        let lock = self.repo_lock(repo);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        crate::sync::execute(repo, request, transfer, sink)
    }
    fn create(
        &self,
        request: &CreateRepo,
        transfer: &Transfer,
        sink: &dyn EventSink,
    ) -> Result<()> {
        crate::sync::create(request, transfer, sink)
    }
    fn execute(&self, repo: &RepoHandle, op: &Operation, sink: &dyn EventSink) -> Result<()> {
        let lock = self.repo_lock(repo);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut args = vec!["--literal-pathspecs"];
        match op {
            Operation::Integration(request) => {
                return crate::integration::execute(repo, request, sink);
            }
            Operation::Branch(request) => return crate::branch::execute(repo, request, sink),
            Operation::SaveStash(req) => return crate::stash::save(repo, req, sink),
            Operation::ManageStash(req) => return crate::stash::manage(repo, req, sink),
            Operation::StashUnstaged(message) => {
                let snap = Git2Reader.changes(repo)?;
                if message.trim().is_empty()
                    || message.contains('\0')
                    || !snap.can_commit()
                    || snap.base.head.is_none()
                    || !snap.rows.iter().any(|f| f.group == ChangeGroup::Unstaged)
                {
                    return Err(Error::Unsupported { message: "Stashing requires a message, an existing commit and unstaged changes outside of an in-progress Git operation.".into() });
                }
                return run(
                    repo,
                    &[
                        "stash",
                        "push",
                        "--keep-index",
                        "--include-untracked",
                        "--message",
                        message,
                    ],
                    None,
                    sink,
                );
            }
            Operation::ToggleStage(files) => {
                let staged = files
                    .first()
                    .is_some_and(|f| f.group == ChangeGroup::Staged);
                if staged {
                    args.extend(["reset", "-q", "--"]);
                } else {
                    args.extend(["add", "--"]);
                }
                for file in files {
                    if let Some(old) = &file.old_path {
                        args.push(old);
                    }
                    args.push(&file.path);
                }
            }
            Operation::DiscardFiles(base, files) => {
                return crate::discard::batch(repo, base, files, sink);
            }
            Operation::SaveIgnore { original, text } => {
                return crate::texts::save_ignore(repo, original, text);
            }
            Operation::StageSelection(_) => {
                args.extend(["apply", "--cached", "--whitespace=nowarn", "-"]);
            }
            Operation::Discard(req) => return crate::discard::execute(repo, req, sink),
            Operation::UndoCommit(target) => {
                let snapshot = Git2Reader.changes(repo)?;
                if !snapshot.can_commit() || snapshot.undo.as_ref() != Some(target) {
                    return Err(Error::Unsupported {
                        message: "Cannot undo: branch or commit changed, or a Git operation is in progress. Refresh and review again.".into(),
                    });
                }
                // Compare-and-swap the reviewed local ref. Unlike reset HEAD~1,
                // this cannot accidentally rewind a newer tip or edit the index.
                return run(
                    repo,
                    &[
                        "update-ref",
                        "--no-deref",
                        "-m",
                        "Better Git: undo last commit",
                        &target.branch,
                        &target.parent.to_hex(),
                        &target.head.to_hex(),
                    ],
                    None,
                    sink,
                );
            }
            Operation::Commit(request) => {
                let message = request.message()?;
                let snapshot = Git2Reader.changes(repo)?;
                if snapshot.base != request.base {
                    return Err(Error::Config {
                        message:
                            "HEAD or staged content changed. Refresh and review before committing."
                                .into(),
                    });
                }
                if !snapshot.can_commit() {
                    return Err(Error::Unsupported {
                        message: "resolve conflicts and finish the current Git operation first"
                            .into(),
                    });
                }
                args.extend(["commit", "--quiet", "--file=-"]);
                match request.mode {
                    CommitMode::New if snapshot.base.staged.is_empty() => {
                        return Err(Error::Config {
                            message: "stage changes before committing".into(),
                        });
                    }
                    CommitMode::New => (),
                    CommitMode::Amend | CommitMode::Reword => {
                        if snapshot.base.head.is_none() {
                            return Err(Error::Config {
                                message: "no previous commit to amend".into(),
                            });
                        }
                        args.push("--amend");
                        if request.mode == CommitMode::Reword {
                            args.push("--only");
                        }
                    }
                }
                if request.sign_off {
                    args.push("--signoff");
                }
                // A failed hook may already have side effects. Never replay a commit.
                return run(repo, &args, Some(message.as_bytes()), sink);
            }
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut delay = Duration::from_millis(40);
        loop {
            let patch = match op {
                Operation::ToggleStage(files) => {
                    // An external process may change the rows while we back off on index.lock.
                    let rows = Git2Reader.status(repo)?;
                    let current = rows
                        .iter()
                        .map(|f| ((f.group, f.path.as_str()), f))
                        .collect::<std::collections::BTreeMap<_, _>>();
                    let staged = files
                        .first()
                        .is_some_and(|f| f.group == ChangeGroup::Staged);
                    if files.is_empty()
                        || files.iter().any(|f| {
                            f.group == ChangeGroup::Conflicted
                                || (f.group == ChangeGroup::Staged) != staged
                                || current.get(&(f.group, f.path.as_str())).copied() != Some(f)
                        })
                    {
                        return Err(Error::Unsupported {
                            message:
                                "Select current non-conflicted files on one side of the index."
                                    .into(),
                        });
                    }
                    None
                }
                Operation::StageSelection(request) => Some(crate::partial::build(repo, request)?),
                _ => None,
            };
            let result = run(repo, &args, patch.as_deref(), sink);
            if !matches!(&result, Err(Error::Git { stderr, .. }) if stderr.contains("index.lock") && stderr.contains("File exists"))
            {
                return result;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::RepoBusy);
            }
            std::thread::sleep(delay.min(remaining));
            delay = (delay * 2).min(Duration::from_millis(400));
        }
    }
}

pub(super) fn run(
    repo: &RepoHandle,
    args: &[&str],
    input: Option<&[u8]>,
    sink: &dyn EventSink,
) -> Result<()> {
    run_with_index(repo, args, input, None, sink)
}

pub(super) fn run_with_index(
    repo: &RepoHandle,
    args: &[&str],
    input: Option<&[u8]>,
    index: Option<&std::path::Path>,
    sink: &dyn EventSink,
) -> Result<()> {
    let started_at = std::time::SystemTime::now();
    let start = Instant::now();
    let mut git = Command::new("git");
    git.current_dir(&repo.workdir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .env("GIT_EDITOR", "true")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .args(args);
    if let Some(index) = index {
        git.env("GIT_INDEX_FILE", index);
    }
    let output = if let Some(bytes) = input {
        git.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                let mut stdin = child.stdin.take().expect("piped stdin");
                // Drain hook output while supplying the message, even for large inputs.
                std::thread::scope(|scope| {
                    let sender = scope.spawn(move || stdin.write_all(bytes));
                    let out = child.wait_with_output()?;
                    let sent = sender.join().expect("git stdin thread");
                    if out.status.success() {
                        sent?;
                    }
                    Ok(out)
                })
            })
    } else {
        git.output()
    };
    let (exit_code, stdout, stderr) = match output {
        Ok(out) => (
            out.status.code(),
            redact(&String::from_utf8_lossy(&out.stdout)),
            redact(&String::from_utf8_lossy(&out.stderr)),
        ),
        Err(e) => (None, String::new(), redact(&e.to_string())),
    };
    let mut command = String::from(if index.is_some() {
        "[temporary index] git"
    } else {
        "git"
    });
    for arg in args {
        command.push(' ');
        let safe = redact(arg);
        if safe.contains(char::is_whitespace) || safe.contains(['"', '\'']) {
            command.push_str(&format!("{safe:?}"));
        } else {
            command.push_str(&safe);
        }
    }
    sink.emit(RepoEvent::CommandExecuted(CommandRecord {
        command_line: command.clone(),
        working_dir: repo.workdir.clone(),
        started_at,
        duration: start.elapsed(),
        exit_code,
        stdout,
        stderr: stderr.clone(),
    }));
    if exit_code == Some(0) {
        Ok(())
    } else {
        Err(Error::Git {
            command,
            exit_code,
            stderr,
        })
    }
}

fn redact(text: &str) -> String {
    static CREDENTIAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)([a-z][a-z0-9+.-]*://)[^/\s@]+@|((?:authorization|proxy-authorization):\s*(?:basic|bearer)?\s*|(?:password|access_token|token|api_key)=)[^\s&]+"
    ).unwrap()
    });
    CREDENTIAL
        .replace_all(text, "${1}${2}[redacted]")
        .into_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn redacts_output_and_args() {
        let text = super::redact(
            "https://a:b@example.test/?token=secret&x=1\nAuthorization: Bearer private",
        );
        assert!(!text.contains("a:b") && !text.contains("secret") && !text.contains("private"));
        assert!(text.contains("example.test"));
    }
}
