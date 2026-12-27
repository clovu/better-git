//! Git adapter implementing `core` ports (`docs/02-architecture.md` §4.2).
//!
//! Provides host `git` version detection (`NFR-REL-03`), repository discovery,
//! and structured read-only queries (`Git2Reader`) backed by `git2`.

mod archaeology;
mod branch;
mod discard;
mod history;
mod integration;
mod partial;
pub mod reader;
mod recovery;
mod resolution;
mod search;
mod stash;
mod sync;
mod texts;
mod transport;
mod watcher;
mod writer;
pub use watcher::NotifyWatcher;
pub use writer::CliWriter;

use std::path::Path;
use std::process::Command;

use app_core::model::{GitVersion, RepoHandle};
use app_core::port::GitEnvironment;
use app_core::{Error, Result};

pub use reader::Git2Reader;

/// Default `GitEnvironment` backed by the system `git` binary and `git2`.
#[derive(Debug, Clone, Default)]
pub struct SystemGitEnvironment;

impl SystemGitEnvironment {
    pub fn new() -> Self {
        Self
    }
}

impl GitEnvironment for SystemGitEnvironment {
    fn detect_git_version(&self) -> Result<GitVersion> {
        let output = Command::new("git")
            .arg("--version")
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .map_err(|err| Error::Git {
                command: "git --version".to_string(),
                exit_code: None,
                stderr: err.to_string(),
            })?;

        if !output.status.success() {
            return Err(Error::Git {
                command: "git --version".to_string(),
                exit_code: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_git_version_output(&stdout)
    }

    fn discover_repo(&self, path: &Path) -> Result<RepoHandle> {
        let repo = git2::Repository::discover(path).map_err(|err| Error::Git {
            command: format!("discover {}", path.display()),
            exit_code: None,
            stderr: err.message().to_string(),
        })?;

        let common_dir = repo.commondir().to_path_buf();
        let workdir = repo
            .workdir()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| repo.path().to_path_buf());

        Ok(RepoHandle {
            workdir,
            common_dir,
        })
    }
}

/// Parse output such as `git version 2.56.1` or `git version 2.39.5 (Apple Git-154)`.
pub fn parse_git_version_output(raw: &str) -> Result<GitVersion> {
    let version_token = raw
        .split_whitespace()
        .find(|tok| tok.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .ok_or_else(|| Error::Unsupported {
            message: format!("unrecognized `git --version` output: `{}`", raw.trim()),
        })?;

    let mut nums = version_token.split('.').map(|seg| {
        let digits: String = seg.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u32>()
    });

    let major = nums
        .next()
        .and_then(std::result::Result::ok)
        .ok_or_else(|| Error::Unsupported {
            message: format!("missing major git version in `{}`", raw.trim()),
        })?;
    let minor = nums.next().and_then(std::result::Result::ok).unwrap_or(0);
    let patch = nums.next().and_then(std::result::Result::ok).unwrap_or(0);

    Ok(GitVersion {
        major,
        minor,
        patch,
    })
}

/// Opt in only from an executable that implements the Better Git askpass entry point.
#[cfg(target_os = "macos")]
pub fn enable_askpass() {
    if let Ok(path) = std::env::current_exe() {
        let _ = transport::ASKPASS.set(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_apple_git_versions() {
        assert_eq!(
            parse_git_version_output("git version 2.56.1\n").unwrap(),
            GitVersion {
                major: 2,
                minor: 56,
                patch: 1,
            }
        );
        assert_eq!(
            parse_git_version_output("git version 2.39.5 (Apple Git-154)\n").unwrap(),
            GitVersion {
                major: 2,
                minor: 39,
                patch: 5,
            }
        );
        assert_eq!(
            parse_git_version_output("git version 2.45.2.windows.1").unwrap(),
            GitVersion {
                major: 2,
                minor: 45,
                patch: 2,
            }
        );
    }

    #[test]
    fn detects_host_git_binary() {
        let env = SystemGitEnvironment::new();
        let ver = env.detect_git_version().expect("host git should exist");
        assert!(ver.major >= 2);
    }
}
