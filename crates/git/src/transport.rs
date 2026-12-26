//! Network commands have a stricter logging policy than local commands. Neither
//! the arguments nor server/helper output may enter the command history.
use app_core::{
    Error, Result,
    event::{CommandRecord, EventSink, RepoEvent},
    op::sync::Transfer,
};
use std::{
    io::{BufReader, Read},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime},
};

fn diagnostic(line: &str) -> Option<&'static str> {
    [
        (
            "stale info",
            "The remote changed since review. Fetch and review again.",
        ),
        (
            "non-fast-forward",
            "Remote history diverged. Review and integrate before pushing.",
        ),
        (
            "fetch first",
            "The remote has newer commits. Pull and review first.",
        ),
        (
            "Authentication failed",
            "Authentication failed. Check your Git credential helper.",
        ),
        (
            "Permission denied",
            "Permission denied. Check repository access and SSH agent.",
        ),
        (
            "Could not resolve",
            "Could not resolve host. Check the remote URL and connection.",
        ),
        (
            "not found",
            "Repository or ref not found. Check the URL and permissions.",
        ),
        (
            "already exists",
            "The destination or remote already exists.",
        ),
        ("CONFLICT", "Resolve conflicts in Changes."),
        (
            "Not possible to fast-forward",
            "Fast-forward refused. Choose merge or rebase.",
        ),
        (
            "does not appear to be a git repository",
            "Check the remote path and access permissions.",
        ),
    ]
    .into_iter()
    .find_map(|(needle, msg)| line.contains(needle).then_some(msg))
}
fn drain(stream: impl Read, transfer: &Transfer) -> Option<&'static str> {
    let mut error = None;
    let mut buf = Vec::new();
    for byte in BufReader::new(stream)
        .bytes()
        .map_while(std::result::Result::ok)
    {
        if !matches!(byte, b'\r' | b'\n') {
            if buf.len() < 2048 {
                buf.push(byte)
            }
            continue;
        }
        let line = String::from_utf8_lossy(&buf);
        error = error.or_else(|| diagnostic(&line));
        let line = line.trim_start_matches("remote: ");
        for phase in [
            "Counting objects",
            "Compressing objects",
            "Receiving objects",
            "Writing objects",
            "Resolving deltas",
            "Updating files",
        ] {
            if let Some(rest) = line.strip_prefix(phase).and_then(|s| s.strip_prefix(':'))
                && let Some((pct, _)) = rest.split_once('%')
                && let Ok(pct) = pct.trim().parse::<u8>()
                && pct <= 100
            {
                transfer.report(format!("{phase} · {pct}%"));
            }
        }
        buf.clear();
    }
    error.or_else(|| diagnostic(&String::from_utf8_lossy(&buf)))
}

#[cfg(unix)]
fn terminate(child: &mut Child) {
    use rustix::process::{Pid, Signal, kill_process_group};
    if let Some(pid) = Pid::from_raw(child.id() as i32) {
        // Give Git time to remove its own lock files. Keep the leader unreaped
        // until the group is gone so that its id cannot be recycled.
        let _ = kill_process_group(pid, Signal::TERM);
        thread::sleep(Duration::from_millis(400));
        let _ = kill_process_group(pid, Signal::KILL);
    }
    let _ = child.kill();
}
#[cfg(not(unix))]
fn terminate(child: &mut Child) {
    let _ = child.kill();
}

pub(super) fn run(
    dir: &Path,
    args: &[&str],
    transfer: &Transfer,
    sink: &dyn EventSink,
) -> Result<()> {
    if transfer.cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let command = format!("git {}", args[0]);
    transfer.report(format!("{command}…"));
    let start = Instant::now();
    let started_at = SystemTime::now();
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(target_os = "macos")]
    if let Some(exe) = ASKPASS.get() {
        cmd.env("BETTER_GIT_ASKPASS", "1")
            .env("GIT_ASKPASS", exe)
            .env("SSH_ASKPASS", exe)
            .env("SSH_ASKPASS_REQUIRE", "force");
    }
    let failed = |e: std::io::Error| Error::Git {
        command: command.clone(),
        exit_code: None,
        stderr: e.to_string(),
    };
    let mut child = cmd.spawn().map_err(failed)?;
    let pipe = child.stderr.take().unwrap();
    let progress = transfer.clone();
    let reader = thread::spawn(move || drain(pipe, &progress));
    let mut cancelled = false;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(failed)? {
            break status;
        }
        if transfer.cancel.is_cancelled() {
            cancelled = true;
            terminate(&mut child);
            break child.wait().map_err(failed)?;
        }
        thread::sleep(Duration::from_millis(30));
    };
    let reason = reader.join().ok().flatten();
    let stderr = if cancelled {
        "Cancelled. Check remote state before retrying."
    } else if status.success() {
        ""
    } else {
        reason
            .unwrap_or("Git operation failed. Check the remote, credentials and repository state.")
    }
    .to_owned();
    let exit_code = status.code();
    sink.emit(RepoEvent::CommandExecuted(CommandRecord {
        command_line: command.clone(),
        working_dir: dir.into(),
        started_at,
        duration: start.elapsed(),
        exit_code,
        stdout: String::new(),
        stderr: stderr.clone(),
    }));
    if cancelled {
        Err(Error::Cancelled)
    } else if status.success() {
        Ok(())
    } else {
        Err(Error::Git {
            command,
            exit_code,
            stderr,
        })
    }
}

#[cfg(target_os = "macos")]
pub(crate) static ASKPASS: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
