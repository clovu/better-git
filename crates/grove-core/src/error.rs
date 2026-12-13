//! Domain error types (`docs/02-architecture.md` §4.1).

use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("git command `{command}` failed (exit {exit_code:?}): {stderr}")]
    Git {
        command: String,
        exit_code: Option<i32>,
        stderr: String,
    },

    #[error("another process is currently modifying the repository (`index.lock`)")]
    RepoBusy,

    #[error("operation cancelled")]
    Cancelled,

    #[error("working tree has uncommitted changes")]
    DirtyWorktree,

    #[error("invalid configuration or preference: {message}")]
    Config { message: String },

    #[error("storage error: {message}")]
    Storage { message: String },

    #[error("unsupported capability: {message}")]
    Unsupported { message: String },
}
