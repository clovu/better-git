//! Repository and command-log events pushed from adapters to the UI.

use std::path::PathBuf;
use std::time::Duration;

/// Record of an executed `git` command for the Git Output panel (`FR-SAFE-06`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRecord {
    pub command_line: String,
    pub working_dir: PathBuf,
    pub duration: Duration,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Asynchronous notifications emitted by a watched repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoEvent {
    HeadChanged,
    RefsChanged,
    IndexChanged,
    WorktreeChanged,
    CommandExecuted(CommandRecord),
}

/// Thread-safe sink receiving `RepoEvent`s.
pub trait EventSink: Send + Sync {
    fn emit(&self, event: RepoEvent);
}
