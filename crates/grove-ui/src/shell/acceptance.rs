//! Exercise the real GPUI shell and Git adapters without touching user data.
use super::*;
use crate::AppInit;
use gpui_kit::{TestAppContext, base::Root, test::TestWindowExt};
use grove_core::{
    port::GitEnvironment,
    service::{ChangesService, HistoryService, PreferencesService, RepoService},
};
use grove_git::{CliWriter, Git2Reader, NotifyWatcher, SystemGitEnvironment};
use grove_store::{SqliteStore, TomlPreferencesStore};
use std::{fs, sync::Arc, time::Duration};

use grove_core::{
    event::{EventSink, RepoEvent},
    model::RepoHandle,
    port::{RepoWatcher, WatchGuard},
};
// GPUI's deterministic executor requires wakes from the test thread.
#[derive(Default)]
struct Bridge(
    std::sync::OnceLock<Arc<dyn EventSink>>,
    std::sync::OnceLock<std::sync::mpsc::Sender<RepoEvent>>,
);
impl RepoWatcher for Bridge {
    fn watch(&self, repo: &RepoHandle, sink: Arc<dyn EventSink>) -> grove_core::Result<WatchGuard> {
        assert!(self.0.set(sink).is_ok());
        NotifyWatcher.watch(repo, Arc::new(self.1.get().unwrap().clone()))
    }
}
#[gpui_kit::test]
fn changes_window(cx: &mut TestAppContext) {
    let bridge = Arc::new(Bridge::default());
    let (tx, rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let repo = root.join("demo");
    assert!(
        Command::new("git")
            .arg("init")
            .arg("-q")
            .arg(&repo)
            .status()
            .unwrap()
            .success()
    );
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&repo)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out);
        String::from_utf8(out.stdout).unwrap()
    };
    for (key, value) in [
        ("user.name", "Grove Test"),
        ("user.email", "test@example.org"),
        ("core.hooksPath", ".git/no-hooks"),
        ("commit.gpgSign", "false"),
    ] {
        git(&["config", key, value]);
    }
    fs::create_dir(repo.join("shell")).unwrap();
    for (name, source) in [
        ("shell/watch.rs", include_str!("watch.rs")),
        ("shell/tools.rs", include_str!("tools.rs")),
        ("shell/session.rs", include_str!("session.rs")),
    ] {
        fs::write(repo.join(name), source).unwrap();
    }
    let db = Arc::new(SqliteStore::open(root.join("test.db")).unwrap());
    let keymap_path = root.join("keymap.json");
    fs::write(&keymap_path,r#"{"bindings":[{"key":"ctrl-g t","action":"grove::ToggleFileTree","context":"ChangesList"},{"key":"cmd-k","action":null}]}"#).unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::keymap::bind_default_keys(cx);
        crate::keymap::bind_user_keys(&keymap_path, cx).unwrap();
        cx.set_global(AppState::new(AppInit {
            keymap_path,
            preferences_service: PreferencesService::new(Arc::new(TomlPreferencesStore::new(
                root.join("test.toml"),
            ))),
            repo_service: RepoService::new(
                Arc::new(SystemGitEnvironment),
                bridge.clone(),
                db.clone(),
                db.clone(),
            ),
            history_service: HistoryService::new(Arc::new(Git2Reader), db),
            changes_service: ChangesService::new(
                Arc::new(Git2Reader),
                Arc::new(CliWriter::default()),
            ),
            prefs: Default::default(),
            theme_set: grove_theme::builtin_theme_set(),
            system_appearance: grove_theme::Appearance::Light,
            git_version: Some(SystemGitEnvironment.detect_git_version().unwrap()),
            recent_repos: vec![],
            command_usage: vec![],
            initial_session_tabs: Default::default(),
            cli_repo_path: Some(repo.clone()),
        }));
    });
    let mut shell = None;
    let handle = cx.open_window(size(px(1360.), px(920.)), |w, cx| {
        let view = cx.new(|cx| GroveShell::new(w, cx, Instant::now()));
        shell = Some(view.clone());
        Root::new(view, w, cx)
    });
    let shell = shell.unwrap();
    cx.run_until_parked();
    let session = cx
        .update_window(handle.into(), |_, w, cx| {
            shell.update(cx, |s, cx| {
                s.set_workspace_mode(WorkspaceMode::Changes, w, cx);
                s.active_session().unwrap()
            })
        })
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, w, cx| {
        w.render_frame(cx);
        assert_eq!(session.read(cx).changes.rows().len(), 3);
        w.press("ctrl-g", cx);
        w.press("t", cx);
        assert!(session.read(cx).changes.tree);
        w.click("folder-Untracked/shell/", cx);
        assert!(session.read(cx).changes.selection().is_empty());
        w.click("folder-Untracked/shell/", cx);
        w.click_with_modifiers(
            ("change-row", 2usize),
            gpui_kit::Modifiers {
                shift: true,
                ..Default::default()
            },
            cx,
        );
        assert_eq!(session.read(cx).changes.selection().len(), 3);
        w.press("space", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        git(&["ls-files"]),
        "shell/session.rs\nshell/tools.rs\nshell/watch.rs\n"
    );
    cx.update_window(handle.into(), |_, w, cx| {
        w.press("c", cx);
        w.input("Grove UI smoke", cx);
        w.press("cmd-enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(git(&["log", "-1", "--format=%s"]), "Grove UI smoke\n");
    assert_eq!(
        git(&["show", "HEAD:shell/watch.rs"]),
        include_str!("watch.rs")
    );
    assert_eq!(cx.update(|cx| session.read(cx).git_output.len()), 2);
    let start = Instant::now();
    fs::write(repo.join("external"), "hello").unwrap();
    loop {
        let event = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        if event == RepoEvent::WorktreeChanged {
            eprintln!("notification: {:?}", start.elapsed());
            bridge.0.get().unwrap().emit(event);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(3));
    }
    cx.run_until_parked();
    assert_eq!(
        cx.update(|cx| session.read(cx).changes.rows()[0].path.clone()),
        "external"
    );
    cx.update_window(handle.into(), |_, w, cx| {
        w.render_frame(cx);
        eprintln!("save through headless frame: {:?}", start.elapsed());
        w.drag_to(
            ("change-row", 0usize),
            (
                "drop-group",
                grove_core::model::ChangeGroup::Staged as usize,
            ),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(git(&["show", ":external"]), "hello");
    cx.update_window(handle.into(), |_, w, cx| {
        shell.update(cx, |s, cx| s.close_tab(0, w, cx));
    })
    .unwrap();
}
