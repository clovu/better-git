//! Repository and command-log events pushed from adapters to the UI.

use std::path::PathBuf;
use std::time::Duration;

/// Record of an executed `git` command for the Git Output panel (`FR-SAFE-06`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRecord {
    pub command_line: String,
    pub working_dir: PathBuf,
    pub started_at: std::time::SystemTime,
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
    WatchFailed(String),
    CommandExecuted(CommandRecord),
}

/// Thread-safe sink receiving `RepoEvent`s.
pub trait EventSink: Send + Sync {
    fn emit(&self, event: RepoEvent);

    /// UI consumers can schedule one refresh for the entire filesystem burst.
    fn emit_batch(&self, events: Vec<RepoEvent>) {
        for event in events {
            self.emit(event);
        }
    }
}

impl EventSink for std::sync::mpsc::Sender<RepoEvent> {
    fn emit(&self, event: RepoEvent) {
        let _ = self.send(event);
    }
}
