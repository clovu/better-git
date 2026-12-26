//! Structured `tracing` initialization (`docs/02-architecture.md` §6.1).

use std::fs::{self, OpenOptions};
use std::sync::Mutex;

use store::AppPaths;
use tracing_subscriber::EnvFilter;

/// Initialize `tracing` logging.
///
/// Writes to `~/Library/Logs/Better Git/better-git.log` when writable, falling back to
/// stderr if the log file cannot be opened. Controlled by `BETTER_GIT_LOG` or the
/// configured default level.
pub fn init_logging(paths: &AppPaths, default_level: &str) {
    let filter = EnvFilter::try_from_env("BETTER_GIT_LOG")
        .or_else(|_| EnvFilter::try_from_env("GROVE_LOG"))
        .or_else(|_| EnvFilter::try_new(default_level))
        .unwrap_or_else(|_| EnvFilter::new("info"));

    let file_result = fs::create_dir_all(&paths.log_dir).and_then(|()| {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(paths.log_file())
    });

    match file_result {
        Ok(file) => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_ansi(false)
                .with_writer(Mutex::new(file))
                .try_init();
        }
        Err(_) => {
            let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
        }
    }
}
