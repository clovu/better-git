//! Per-worktree filesystem notifications. Native callbacks only classify paths;
//! Git ignore checks and delivery happen off the filesystem and UI threads.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use grove_core::event::{EventSink, RepoEvent};
use grove_core::model::RepoHandle;
use grove_core::port::{RepoWatcher, WatchGuard};
use grove_core::{Error, Result};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

const QUIET: Duration = Duration::from_millis(50);
const MAX_WAIT: Duration = Duration::from_millis(250);
const MAX_PATHS: usize = 256;

pub struct NotifyWatcher;

struct Roots {
    workdir: PathBuf,
    private: PathBuf,
    common: PathBuf,
}

impl RepoWatcher for NotifyWatcher {
    fn watch(&self, repo: &RepoHandle, sink: Arc<dyn EventSink>) -> Result<WatchGuard> {
        let git = git2::Repository::open(&repo.workdir).map_err(watch_error)?;
        let roots = Roots {
            workdir: repo.workdir.canonicalize().map_err(watch_error)?,
            private: git.path().canonicalize().map_err(watch_error)?,
            common: git.commondir().canonicalize().map_err(watch_error)?,
        };
        // A linked worktree has a .git file; its private index/HEAD normally
        // live below the shared directory, outside the watched working tree.
        let mut paths = vec![
            roots.workdir.clone(),
            roots.private.clone(),
            roots.common.clone(),
        ];
        paths.sort();
        paths.dedup();
        let workdir = roots.workdir.clone();
        let pending = Arc::new(Mutex::new(Pending::default()));
        let queue = pending.clone();
        let (wake, rx) = mpsc::sync_channel(1);
        let mut watcher = RecommendedWatcher::new(
            move |event: notify::Result<Event>| {
                let mut batch = queue.lock().unwrap();
                if batch.record(&roots, event) {
                    // One wake-up is sufficient even for a large checkout.
                    let _ = wake.try_send(());
                }
            },
            Config::default().with_follow_symlinks(false),
        )
        .map_err(watch_error)?;
        for path in &paths {
            if !paths
                .iter()
                .any(|other| path != other && path.starts_with(other))
            {
                watcher
                    .watch(path, RecursiveMode::Recursive)
                    .map_err(watch_error)?;
            }
        }
        // The watcher owns the only sender. Dropping it disconnects the worker
        // even during the debounce interval, discarding any pending batch.
        std::thread::Builder::new()
            .name("grove-watch".into())
            .spawn(move || {
                let mut last_edit: Option<Instant> = None;
                while rx.recv().is_ok() {
                    let deadline = Instant::now() + MAX_WAIT;
                    loop {
                        // A recent git add/commit must not delay the leading edge
                        // of an unrelated editor save. Keep metadata in the queue
                        // until Git finishes its burst of renames.
                        if last_edit.is_none_or(|t| t.elapsed() >= QUIET) {
                            let edit = {
                                let mut batch = pending.lock().unwrap();
                                Pending {
                                    worktree: std::mem::take(&mut batch.worktree),
                                    paths: std::mem::take(&mut batch.paths),
                                    ..Default::default()
                                }
                            };
                            if edit.worktree || !edit.paths.is_empty() {
                                edit.deliver(&workdir, sink.as_ref());
                                last_edit = Some(Instant::now());
                            }
                        }
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        if remaining.is_zero() {
                            break;
                        }
                        match rx.recv_timeout(QUIET.min(remaining)) {
                            Ok(()) => continue,
                            Err(mpsc::RecvTimeoutError::Timeout) => break,
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    let batch = std::mem::take(&mut *pending.lock().unwrap());
                    if batch.worktree || !batch.paths.is_empty() {
                        last_edit = Some(Instant::now());
                    }
                    batch.deliver(&workdir, sink.as_ref());
                }
            })
            .map_err(watch_error)?;
        Ok(WatchGuard::new(watcher))
    }
}

fn watch_error(error: impl std::fmt::Display) -> Error {
    Error::Unsupported {
        message: format!("cannot watch repository: {error}"),
    }
}

#[derive(Default)]
struct Pending {
    head: bool,
    refs: bool,
    index: bool,
    worktree: bool,
    paths: HashSet<PathBuf>,
    error: Option<String>,
}

impl Pending {
    fn rescan(&mut self) {
        self.head = true;
        self.refs = true;
        self.index = true;
        self.worktree = true;
    }

    fn record(&mut self, roots: &Roots, event: notify::Result<Event>) -> bool {
        let event = match event {
            Ok(event) => event,
            Err(err) => {
                self.error = Some(err.to_string());
                self.rescan();
                return true;
            }
        };
        if event.need_rescan() {
            self.rescan();
            return true;
        }
        if matches!(event.kind, EventKind::Access(_)) {
            return false;
        }
        // Both ends of an atomic save or index.lock -> index rename matter.
        let mut relevant = false;
        for path in event.paths {
            relevant |= self.record_path(roots, &path);
        }
        relevant
    }

    fn record_path(&mut self, roots: &Roots, path: &Path) -> bool {
        let private = path.strip_prefix(&roots.private).ok();
        let common = path.strip_prefix(&roots.common).ok();
        if private.is_some() || common.is_some() {
            if path.extension().is_some_and(|ext| ext == "lock") {
                return false;
            }
            match private.and_then(Path::to_str) {
                Some("HEAD") => self.head = true,
                Some("MERGE_HEAD" | "REVERT_HEAD" | "CHERRY_PICK_HEAD" | "REBASE_HEAD") => {
                    self.head = true;
                    self.index = true;
                }
                Some("index" | "BISECT_LOG" | "config.worktree" | "info/sparse-checkout") => {
                    self.index = true
                }
                _ if private.is_some_and(|p| {
                    ["rebase-merge", "rebase-apply", "sequencer"]
                        .iter()
                        .any(|d| p.starts_with(d))
                }) =>
                {
                    self.head = true;
                    self.index = true;
                }
                _ if common.is_some_and(|p| {
                    p.starts_with("refs")
                        || p.starts_with("reftable")
                        || matches!(p.to_str(), Some("packed-refs" | "shallow" | "config"))
                }) =>
                {
                    self.refs = true
                }
                _ if common.is_some_and(|p| {
                    matches!(p.to_str(), Some("info/exclude" | "info/attributes"))
                }) =>
                {
                    self.worktree = true
                }
                _ => return false, // objects, logs and other worktrees' private state
            }
        } else if let Ok(relative) = path.strip_prefix(&roots.workdir) {
            if relative == Path::new(".git") {
                self.rescan();
            } else if relative.as_os_str().is_empty()
                || relative
                    .file_name()
                    .is_some_and(|n| n == ".gitignore" || n == ".gitattributes")
                || self.paths.len() >= MAX_PATHS
            {
                self.worktree = true;
            } else if !self.worktree {
                self.paths.insert(relative.to_owned());
            }
        } else {
            return false;
        }
        true
    }

    fn deliver(self, workdir: &Path, sink: &dyn EventSink) {
        let mut events = Vec::new();
        if let Some(error) = self.error {
            events.push(RepoEvent::WatchFailed(error));
        }
        if self.head {
            events.push(RepoEvent::HeadChanged);
        }
        if self.refs {
            events.push(RepoEvent::RefsChanged);
        }
        if self.index {
            events.push(RepoEvent::IndexChanged);
        }
        if self.worktree || (!self.paths.is_empty() && has_visible_paths(workdir, &self.paths)) {
            events.push(RepoEvent::WorktreeChanged);
        }
        if !events.is_empty() {
            sink.emit_batch(events);
        }
    }
}

fn has_visible_paths(workdir: &Path, paths: &HashSet<PathBuf>) -> bool {
    let Ok(repo) = git2::Repository::open(workdir) else {
        return true;
    };
    let index = std::cell::LazyCell::new(|| repo.index());
    paths.iter().any(|path| {
        // Ignore rules also match force-added files. A directory rename may
        // cover tracked descendants, so err on the side of refreshing.
        !repo.status_should_ignore(path).unwrap_or(false)
            || index
                .as_ref()
                .map_or(true, |index| index.find_prefix(path.as_path()).is_ok())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use RepoEvent::*;
    use notify::event::{AccessKind, Flag, ModifyKind, RenameMode};

    fn roots() -> Roots {
        Roots {
            workdir: "/repo".into(),
            common: "/repo/.git".into(),
            private: "/repo/.git".into(),
        }
    }

    fn events(batch: Pending) -> Vec<RepoEvent> {
        let (tx, rx) = mpsc::channel();
        batch.deliver(&roots().workdir, &tx);
        rx.try_iter().collect()
    }

    #[test]
    fn ignores_git_noise_and_read_access_but_not_the_rename_destination() {
        let roots = roots();
        let mut batch = Pending::default();
        for noise in [
            "objects/ab/cd",
            "logs/HEAD",
            "index.lock",
            "refs/heads/topic.lock",
            "worktrees/other/index",
            "COMMIT_EDITMSG",
        ] {
            assert!(!batch.record_path(&roots, &roots.common.join(noise)));
        }
        assert!(
            !batch.record(
                &roots,
                Ok(Event::new(EventKind::Access(AccessKind::Read))
                    .add_path(roots.workdir.join("file")))
            )
        );
        let rename = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
            .add_path(roots.common.join("index.lock"))
            .add_path(roots.common.join("index"));
        assert!(batch.record(&roots, Ok(rename)));
        assert_eq!(events(batch), [IndexChanged]);
    }

    #[test]
    fn bursts_deduplicate_and_bound_path_memory() {
        let roots = roots();
        let mut batch = Pending::default();
        for name in [
            "HEAD",
            "HEAD",
            "packed-refs",
            "refs/heads/main",
            "rebase-merge/step",
            "MERGE_HEAD",
        ] {
            assert!(batch.record_path(&roots, &roots.common.join(name)));
        }
        for i in 0..1000 {
            batch.record_path(&roots, &roots.workdir.join(format!("file{i}")));
        }
        assert!(batch.paths.len() <= MAX_PATHS);
        assert_eq!(
            events(batch),
            [HeadChanged, RefsChanged, IndexChanged, WorktreeChanged]
        );
    }

    #[test]
    fn dropped_native_events_request_a_full_refresh_even_without_paths() {
        let mut batch = Pending::default();
        let rescan = Event::new(EventKind::Other).set_flag(Flag::Rescan);
        assert!(batch.record(&roots(), Ok(rescan)));
        assert_eq!(
            events(batch),
            [HeadChanged, RefsChanged, IndexChanged, WorktreeChanged]
        );
    }

    #[test]
    fn ignored_build_output_is_quiet_but_force_added_files_still_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let root = dir.path();
        std::fs::write(root.join(".gitignore"), "*.out\n").unwrap();
        let file = PathBuf::from("build.out");
        std::fs::write(root.join(&file), "tracked").unwrap();
        let paths = HashSet::from([file.clone()]);
        assert!(!has_visible_paths(root, &paths));
        let mut index = repo.index().unwrap();
        index.add_path(&file).unwrap();
        index.write().unwrap();
        assert!(has_visible_paths(root, &paths));
    }
}
