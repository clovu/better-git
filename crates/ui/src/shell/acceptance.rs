//! Exercise the real GPUI shell and Git adapters without touching user data.
mod publish;

use super::*;
use crate::AppInit;
use app_core::{
    port::GitEnvironment,
    service::{ChangesService, HistoryService, PreferencesService, RepoService},
};
use git::{CliWriter, Git2Reader, NotifyWatcher, SystemGitEnvironment};
use gpui_kit::{TestAppContext, base::Root, test::TestWindowExt};
use std::{fs, sync::Arc, time::Duration};
use store::{SqliteStore, TomlPreferencesStore};

use app_core::{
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
    fn watch(&self, repo: &RepoHandle, sink: Arc<dyn EventSink>) -> app_core::Result<WatchGuard> {
        assert!(self.0.set(sink).is_ok());
        NotifyWatcher.watch(repo, Arc::new(self.1.get().unwrap().clone()))
    }
}

fn init_app(
    cx: &TestAppContext,
    root: &std::path::Path,
    bridge: Arc<Bridge>,
    cli_repo_path: Option<PathBuf>,
) {
    let db = Arc::new(SqliteStore::open(root.join("test.db")).unwrap());
    let keymap_path = root.join("keymap.json");
    fs::write(&keymap_path,r#"{"bindings":[{"key":"ctrl-g t","action":"better_git::ToggleFileTree","context":"ChangesList"},{"key":"cmd-k","action":null}]}"#).unwrap();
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
                bridge,
                db.clone(),
                db.clone(),
            ),
            history_service: HistoryService::new(Arc::new(Git2Reader), db),
            changes_service: ChangesService::new(
                Arc::new(Git2Reader),
                Arc::new(CliWriter::default()),
            ),
            prefs: Default::default(),
            theme_set: app_theme::builtin_theme_set(),
            system_appearance: app_theme::Appearance::Light,
            git_version: Some(SystemGitEnvironment.detect_git_version().unwrap()),
            recent_repos: vec![],
            command_usage: vec![],
            initial_session_tabs: Default::default(),
            cli_repo_path,
        }));
    });
}

#[gpui_kit::test]
fn windows_are_reused_until_closed(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    init_app(cx, dir.path(), Arc::new(Bridge::default()), None);
    cx.update(|cx| {
        open_main_window(cx, Instant::now()).unwrap();
        open_main_window(cx, Instant::now()).unwrap();
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    let main = cx.windows()[0];
    assert_eq!(cx.read(App::active_window), Some(main));
    main.update(cx, |_, window, cx| {
        open_settings_dialog(window, cx);
        open_settings_dialog(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    let settings = cx.windows().into_iter().find(|w| *w != main).unwrap();
    assert_eq!(cx.read(App::active_window), Some(settings));

    cx.update(|cx| open_main_window(cx, Instant::now()).unwrap());
    cx.run_until_parked();
    assert_eq!(cx.read(App::active_window), Some(main));
    cx.dispatch_action(main, OpenSettings);
    cx.run_until_parked();
    assert_eq!(cx.read(App::active_window), Some(settings));
    assert_eq!(cx.windows().len(), 2);

    settings
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.windows(), vec![main]);
    cx.dispatch_action(main, OpenSettings);
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    assert!(!cx.windows().contains(&settings));
}

fn demo_repo(root: &std::path::Path) -> (PathBuf, impl Fn(&[&str]) -> String + use<>) {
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
    let cwd = repo.clone();
    let git = move |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&cwd)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out);
        String::from_utf8(out.stdout).unwrap()
    };
    for (key, value) in [
        ("user.name", "Better Git Test"),
        ("user.email", "test@example.org"),
        ("core.hooksPath", ".git/no-hooks"),
        ("commit.gpgSign", "false"),
    ] {
        git(&["config", key, value]);
    }
    (repo, git)
}

#[gpui_kit::test]
fn repository_picker_can_cancel_and_reopen(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (repo, _) = demo_repo(dir.path());
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    init_app(cx, dir.path(), bridge, None);
    cx.update(|cx| open_main_window(cx, Instant::now()).unwrap());
    cx.run_until_parked();
    let main = cx.windows()[0];

    cx.dispatch_action(main, OpenRepository);
    cx.run_until_parked();
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        None
    });
    cx.run_until_parked();
    cx.read(|cx| assert!(AppState::global(cx).recent_repos.is_empty()));

    cx.dispatch_action(main, OpenRepository);
    cx.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![repo.clone()]));
    cx.run_until_parked();
    cx.read(|cx| {
        let recent = &AppState::global(cx).recent_repos;
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].path, repo.canonicalize().unwrap());
    });
}

#[gpui_kit::test]
fn repeated_selections_preserve_the_active_view(cx: &mut TestAppContext) {
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (repo, git) = demo_repo(root);
    for i in 0..80 {
        fs::write(repo.join(format!("file-{i:02}")), "content").unwrap();
    }
    git(&["add", "."]);
    git(&["commit", "-qm", "Many files"]);
    git(&["branch", "another"]);
    fs::write(repo.join("untracked"), "new").unwrap();
    init_app(cx, root, bridge.clone(), Some(repo.clone()));
    let mut shell = None;
    let handle = cx.open_window(size(px(1360.), px(920.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        shell = Some(view.clone());
        Root::new(view, w, cx)
    });
    let shell = shell.unwrap();
    cx.run_until_parked();
    let session = cx.read(|cx| shell.read(cx).active_session().unwrap());
    let notifications = Rc::new(RefCell::new(Vec::new()));
    let _observers = cx.update(|cx| {
        shell
            .read(cx)
            .panels
            .clone()
            .iter()
            .map(|panel| {
                let calls = notifications.clone();
                cx.observe(panel, move |panel, cx| {
                    calls.borrow_mut().push(panel.read(cx).area);
                })
            })
            .collect::<Vec<_>>()
    });
    cx.update_window(handle.into(), |_, w, cx| {
        w.render_frame(cx);
        assert_eq!(session.read(cx).inspector_scroll.item_count(), 81);
        assert_eq!(session.read(cx).file_totals, (80, 0));
        assert_eq!(session.read(cx).sidebar_nav.len(), 4);
        w.click(("repo-tab", 0usize), cx);
        w.click("sidebar-ws-history", cx);
        w.click(("commit-row", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    // GPUI clears text selection on mouse down, even outside the diff.
    // No other panel should be invalidated by clicking an active target.
    assert!(
        notifications
            .take()
            .iter()
            .all(|area| *area == FocusArea::BottomDiff)
    );
    cx.update_window(handle.into(), |_, w, cx| {
        shell.update(cx, |s, cx| {
            s.select_commit_index(0, false, w, cx);
            s.set_workspace_mode(WorkspaceMode::History, w, cx);
            s.open_repository_path(session.read(cx).handle.workdir.clone(), w, cx);
            s.select_changed_file(None, w, cx);
            s.cycle_tab(1, w, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
    assert!(notifications.borrow().is_empty());
    // Only the currently displayed diff can invalidate the cached panel.
    cx.update(|cx| {
        session
            .read(cx)
            .changes
            .diff_state
            .clone()
            .update(cx, |_, cx| cx.notify())
    });
    assert!(notifications.borrow().is_empty());
    cx.update(|cx| {
        session
            .read(cx)
            .diff_state
            .clone()
            .update(cx, |_, cx| cx.notify())
    });
    assert_eq!(notifications.take(), [FocusArea::BottomDiff]);
    cx.update_window(handle.into(), |_, w, cx| {
        shell.update(cx, |s, cx| {
            s.toggle_ref_section(RefSection::LocalBranches, cx);
            assert_eq!(session.read(cx).sidebar_nav.len(), 2);
            s.focus_area(FocusArea::RightPane, w, cx);
            s.move_focused_selection(ListStep::Last, w, cx);
        });
        w.render_frame(cx);
        assert_eq!(
            session.read(cx).selected_file_path.as_deref(),
            Some("file-79")
        );
        w.click(("inspector-file-row", 79usize), cx);
        assert!(session.read(cx).selected_file_path.is_none());
        shell.update(cx, |s, cx| s.toggle_panel(FocusArea::BottomDiff, w, cx));
        w.render_frame(cx);
        let diff = shell.read(cx).panels[3].read(cx).focus_handle.clone();
        assert!(!diff.is_rendered(w));
        shell.update(cx, |s, cx| s.select_changed_file(None, w, cx));
        w.render_frame(cx);
        assert!(diff.is_rendered(w));
        w.click("sidebar-ws-changes", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(notifications.take().contains(&FocusArea::MainList));
    cx.update_window(handle.into(), |_, w, cx| {
        w.render_frame(cx);
        assert_eq!(session.read(cx).changes.selected, Some(0));
        w.click(("repo-tab", 0usize), cx);
        w.click("sidebar-ws-changes", cx);
        assert!(session.read(cx).changes.status_task.is_none());
        assert!(session.read(cx).changes.diff_task.is_none());
    })
    .unwrap();
    cx.run_until_parked();
    assert!(
        notifications
            .take()
            .iter()
            .all(|area| *area == FocusArea::BottomDiff)
    );
    cx.update_window(handle.into(), |_, w, cx| {
        shell.update(cx, |s, cx| {
            s.activate_tab(0, w, cx);
            s.set_workspace_mode(WorkspaceMode::Changes, w, cx);
            s.select_change(0, w, cx);
        });
        assert!(session.read(cx).changes.status_task.is_none());
        assert!(session.read(cx).changes.diff_task.is_none());
    })
    .unwrap();
    cx.run_until_parked();
    assert!(notifications.borrow().is_empty());
    cx.update_window(handle.into(), |_, w, cx| {
        w.press("cmd-shift-o", cx);
        w.render_frame(cx);
        assert!(shell.read(cx).showing_welcome);
        w.click(("repo-tab", 0usize), cx);
        assert_eq!(shell.read(cx).active_session(), Some(session.clone()));
        shell.update(cx, |s, cx| s.close_tab(0, w, cx));
    })
    .unwrap();
}

#[gpui_kit::test]
fn changes_window(cx: &mut TestAppContext) {
    let bridge = Arc::new(Bridge::default());
    let (tx, rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (repo, git) = demo_repo(root);
    fs::create_dir(repo.join("shell")).unwrap();
    for (name, source) in [
        ("shell/watch.rs", include_str!("watch.rs")),
        ("shell/tools.rs", include_str!("tools.rs")),
        ("shell/session.rs", include_str!("session.rs")),
    ] {
        fs::write(repo.join(name), source).unwrap();
    }
    init_app(cx, root, bridge.clone(), Some(repo.clone()));
    let mut shell = None;
    let handle = cx.open_window(size(px(1360.), px(920.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        shell = Some(view.clone());
        Root::new(view, w, cx)
    });
    let shell = shell.unwrap();
    cx.run_until_parked();
    let session = cx
        .update_window(handle.into(), |_, w, cx| {
            shell.update(cx, |s, cx| {
                let session = s.active_session().unwrap();
                assert!(!session.read(cx).loading_history);
                assert!(session.read(cx).history_error.is_none());
                assert!(session.read(cx).entries.is_empty());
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
        assert!(session.read(cx).changes.tree.is_tree());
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
    // Reject the first attempt, then resubmit without typing the message again.
    #[cfg(unix)]
    let hook = {
        use std::os::unix::fs::PermissionsExt;
        let hook = repo.join(".git/no-hooks/pre-commit");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(&hook, "#!/bin/sh\necho 'Review failed' >&2\nexit 1\n").unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        hook
    };
    cx.update_window(handle.into(), |_, w, cx| {
        w.press("c", cx);
        w.input("Better Git UI smoke", cx);
        w.press("cmd-enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    #[cfg(unix)]
    {
        cx.update(|cx| {
            let s = session.read(cx);
            assert!(s.changes.snapshot.as_ref().unwrap().base.head.is_none());
            assert_eq!(s.changes.snapshot.as_ref().unwrap().base.staged.len(), 3);
            assert_eq!(s.git_output.back().unwrap().exit_code, Some(1));
            assert!(
                s.git_output
                    .back()
                    .unwrap()
                    .stderr
                    .contains("Review failed")
            );
        });
        fs::remove_file(hook).unwrap();
        cx.update_window(handle.into(), |_, w, cx| {
            w.render_frame(cx);
            // The actual Diff widget, not just its panel, disappears after commit.
            let diff = session
                .read(cx)
                .changes
                .diff_state
                .read(cx)
                .focus_handle(cx);
            assert!(diff.is_rendered(w));
            diff.focus(w, cx);
            w.render_frame(cx);
            assert!(diff.is_focused(w));
            w.press("cmd-enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    assert_eq!(git(&["log", "-1", "--format=%s"]), "Better Git UI smoke\n");
    assert_eq!(
        git(&["show", "HEAD:shell/watch.rs"]),
        include_str!("watch.rs")
    );
    cx.update(|cx| {
        let s = session.read(cx);
        assert_eq!(s.git_output.len(), if cfg!(unix) { 3 } else { 2 });
        assert!(s.changes.rows().is_empty());
        assert_eq!(s.entries.len(), 1);
    });
    // A disappearing diff must not break dispatch to the shell after a write.
    cx.update_window(handle.into(), |_, w, cx| {
        w.render_frame(cx);
        w.press("cmd-shift-o", cx);
        assert!(shell.read(cx).showing_welcome);
        w.render_frame(cx);
        w.press("cmd-shift-o", cx);
        assert!(!shell.read(cx).showing_welcome);
    })
    .unwrap();
    // The output and diff share a slot. Numbered focus must swap the visible view,
    // not simply put focus on a hidden panel.
    cx.update_window(handle.into(), |_, w, cx| {
        shell.update(cx, |s, cx| s.focus_area(FocusArea::MainList, w, cx));
        w.render_frame(cx);
        for (key, ix) in [("1", 0), ("2", 1), ("3", 2), ("4", 3), ("5", 4), ("f7", 3)] {
            w.press(key, cx);
            w.render_frame(cx);
            let s = shell.read(cx);
            let focus = &s.panels[ix].read(cx).focus_handle;
            assert!(
                focus.is_rendered(w) && focus.contains_focused(w, cx),
                "{key}"
            );
            assert_eq!(s.layout.output, ix == 4);
        }
        for (toggle, key, ix) in [
            ("alt-cmd-1", "1", 0),
            ("alt-cmd-3", "3", 2),
            ("alt-cmd-4", "4", 3),
        ] {
            w.press(toggle, cx);
            w.render_frame(cx);
            let focus = shell.read(cx).panels[ix].read(cx).focus_handle.clone();
            assert!(!focus.is_rendered(w), "{toggle}");
            w.press(key, cx);
            w.render_frame(cx);
            assert!(
                focus.is_rendered(w) && focus.contains_focused(w, cx),
                "{key}"
            );
        }
    })
    .unwrap();
    // Both answers to the native prompt must respect the reviewed file and index.
    let tracked = repo.join("shell/tools.rs");
    fs::write(&tracked, "temporary edit\n").unwrap();
    cx.update_window(handle.into(), |_, w, cx| {
        shell.update(cx, |s, cx| s.focus_area(FocusArea::MainList, w, cx));
        w.render_frame(cx);
        w.press("cmd-r", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let index = git(&["write-tree"]);
    for answer in ["Cancel", "Discard file changes"] {
        cx.update_window(handle.into(), |_, w, cx| {
            w.render_frame(cx);
            w.press("backspace", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(cx.pending_prompt().unwrap().0.contains("shell/tools.rs"));
        cx.simulate_prompt_answer(answer);
        cx.run_until_parked();
        assert_eq!(git(&["write-tree"]), index);
        assert_eq!(
            fs::read_to_string(&tracked).unwrap(),
            if answer == "Cancel" {
                "temporary edit\n"
            } else {
                include_str!("tools.rs")
            }
        );
    }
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
            ("drop-group", app_core::model::ChangeGroup::Staged as usize),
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

#[gpui_kit::test]
fn group_actions_window(cx: &mut TestAppContext) {
    use app_core::model::ChangeGroup::{Staged, Unstaged, Untracked};
    use gpui_kit::component::WindowExt as _;
    let dir = tempfile::tempdir().unwrap();
    let (repo, git) = demo_repo(dir.path());
    fs::create_dir(repo.join("dir")).unwrap();
    let write = |path: &str, body: &str| fs::write(repo.join(path), body).unwrap();
    write("a", "base\n");
    write("dir/b", "base\n");
    git(&["add", "."]);
    git(&["commit", "-qm", "base"]);
    write("a", "index\n");
    git(&["add", "a"]);
    let staged = git(&["write-tree"]);
    write("a", "worktree\n");
    write("dir/b", "worktree\n");
    write("dir/c", "new\n");
    write("d", "new\n");
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    init_app(cx, dir.path(), bridge, Some(repo.clone()));
    let mut shell = None;
    let window = cx.open_window(size(px(1360.), px(920.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        shell = Some(view.clone());
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    let session = cx.read(|cx| shell.unwrap().read(cx).active_session().unwrap());
    let interact = |cx: &mut TestAppContext, action: &dyn Fn(&mut Window, &mut App)| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            action(w, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let click = |cx: &mut TestAppContext, id: &'static str, group: app_core::model::ChangeGroup| {
        interact(cx, &|w, cx| w.click((id, group as usize), cx));
    };
    interact(cx, &|w, cx| w.click("sidebar-ws-changes", cx));
    click(cx, "drop-group", Unstaged);
    for (group, expected) in [
        (Staged, vec!["a"]),
        (Unstaged, vec!["a", "dir/b"]),
        (Untracked, vec!["d", "dir/c"]),
    ] {
        click(cx, "group-diff", group);
        cx.read(|cx| {
            let state = &session.read(cx).changes;
            assert_eq!(state.preview_group, Some(group));
            assert!(state.selection().is_empty());
            assert!(!state.tree.expanded(Unstaged, ""));
            let diff = state.diff.as_ref().unwrap();
            assert_eq!(
                diff.files
                    .iter()
                    .map(|f| f.file.path.as_str())
                    .collect::<Vec<_>>(),
                expected
            );
            assert_eq!(state.diff_state.read(cx).files().len(), expected.len());
        });
        if expected.len() == 2 {
            interact(cx, &|w, cx| w.press("f7", cx));
            cx.read(|cx| assert_eq!(session.read(cx).changes.hunk, 1));
            interact(cx, &|w, cx| w.press("shift-f7", cx));
            cx.read(|cx| assert_eq!(session.read(cx).changes.hunk, 0));
        }
    }
    // A refresh must preserve the group and keep non-text files discoverable.
    write("binary", "\0blob");
    write(
        "large",
        &"x".repeat(app_core::model::DEFAULT_MAX_DIFF_FILE_BYTES + 1),
    );
    interact(cx, &|w, cx| w.press("cmd-r", cx));
    cx.read(|cx| {
        use app_core::model::FileSpecialHint;
        let state = &session.read(cx).changes;
        assert_eq!(state.preview_group, Some(Untracked));
        let files = &state.diff.as_ref().unwrap().files;
        assert_eq!(files.len(), 4);
        assert!(matches!(
            files[0].hint,
            Some(FileSpecialHint::Binary { .. })
        ));
        assert!(matches!(
            files[3].hint,
            Some(FileSpecialHint::TooLarge { .. })
        ));
        assert_eq!(state.diff_state.read(cx).files().len(), 2);
    });
    interact(cx, &|w, cx| w.click(("change-row", 0usize), cx));
    cx.read(|cx| assert_eq!(session.read(cx).changes.preview_group, None));
    click(cx, "group-stash", Unstaged);
    interact(cx, &|w, cx| {
        assert!(w.has_active_dialog(cx));
        w.press("enter", cx);
    });
    interact(cx, &|w, cx| {
        assert!(w.has_active_dialog(cx));
        w.input("cancel", cx);
        w.press("escape", cx);
    });
    interact(cx, &|w, cx| assert!(!w.has_active_dialog(cx)));
    assert!(git(&["stash", "list"]).is_empty());
    click(cx, "group-stash", Unstaged);
    interact(cx, &|w, cx| {
        w.input("save work", cx);
        w.press("enter", cx);
    });
    assert!(git(&["stash", "list"]).contains("save work"));
    assert_eq!(git(&["write-tree"]), staged);
    assert_eq!(fs::read_to_string(repo.join("a")).unwrap(), "index\n");
    assert_eq!(git(&["show", "stash@{0}:a"]), "worktree\n");
    assert_eq!(git(&["show", "stash@{0}^3:dir/c"]), "new\n");
    assert!(!repo.join("dir/c").exists());
    click(cx, "group-stage", Staged);
    assert!(git(&["diff", "--cached", "--name-only"]).is_empty());
    write("d", "new\n");
    write("dir/c", "new\n");
    interact(cx, &|w, cx| w.press("cmd-r", cx));
    cx.read(|cx| assert_eq!(session.read(cx).changes.rows().len(), 3));
    click(cx, "group-stage", Untracked);
    assert_eq!(git(&["diff", "--cached", "--name-only"]), "d\ndir/c\n");
    click(cx, "group-stage", Unstaged);
    assert_eq!(git(&["diff", "--cached", "--name-only"]), "a\nd\ndir/c\n");
    click(cx, "group-stage", Staged);
    for group in [Unstaged, Untracked] {
        let before = git(&["status", "--porcelain"]);
        click(cx, "group-discard", group);
        assert!(cx.pending_prompt().is_some());
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert_eq!(git(&["status", "--porcelain"]), before);
        if group == Untracked {
            click(cx, "group-discard", group);
            write("dir/c", "changed after review");
            cx.simulate_prompt_answer("Discard…");
            cx.run_until_parked();
            assert_eq!(
                fs::read_to_string(repo.join("dir/c")).unwrap(),
                "changed after review"
            );
            assert!(repo.join("d").exists());
        }
        click(cx, "group-discard", group);
        cx.simulate_prompt_answer("Discard…");
        cx.run_until_parked();
    }
    assert!(git(&["status", "--porcelain"]).is_empty());
}

#[gpui_kit::test]
fn file_tree_window(cx: &mut TestAppContext) {
    use app_core::model::ChangeGroup::{Staged, Unstaged, Untracked};
    let dir = tempfile::tempdir().unwrap();
    let (repo, git) = demo_repo(dir.path());
    for folder in ["src/core", "src/ui"] {
        fs::create_dir_all(repo.join(folder)).unwrap();
        fs::write(repo.join(folder).join("file"), "base\n").unwrap();
    }
    git(&["add", "."]);
    git(&["commit", "-qm", "base"]);
    fs::write(repo.join("src/ui/file"), "index\n").unwrap();
    git(&["add", "."]);
    for path in ["src/ui/file", "src/core/file", "src/ui/new"] {
        fs::write(repo.join(path), "worktree\n").unwrap();
    }
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    init_app(cx, dir.path(), bridge, Some(repo.clone()));
    let mut shell = None;
    let window = cx.open_window(size(px(1360.), px(920.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        shell = Some(view.clone());
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    let session = cx.read(|cx| shell.unwrap().read(cx).active_session().unwrap());
    let step = |cx: &mut TestAppContext, action: &'static str, expected: &[usize]| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            match action {
                "mode" => {
                    w.press("ctrl-g", cx);
                    w.press("t", cx);
                }
                "select" => w.click(("change-row", 2usize), cx),
                "range" => w.click_with_modifiers(
                    ("change-row", 3usize),
                    gpui_kit::Modifiers {
                        shift: true,
                        ..Default::default()
                    },
                    cx,
                ),
                "staged" => w.click(("drop-group", Staged as usize), cx),
                "unstaged" => w.click(("drop-group", Unstaged as usize), cx),
                "untracked" => w.click(("drop-group", Untracked as usize), cx),
                "refresh" => w.press("cmd-r", cx),
                "next" => w.press("down", cx),
                id => w.click(id, cx),
            }
        })
        .unwrap();
        cx.run_until_parked();
        cx.read(|cx| {
            let state = &session.read(cx).changes;
            assert_eq!(
                state.visible_indices().collect::<Vec<_>>(),
                expected,
                "{action}"
            );
            let rendered = state
                .file_rows()
                .into_iter()
                .filter_map(|row| match row {
                    file_tree::FileRow::File(ix, _) => Some(ix),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(rendered, expected, "{action}");
            assert!(state.selection().iter().all(|f| state.tree.visible(f)));
        });
    };
    step(cx, "sidebar-ws-changes", &[0, 1, 2, 3]);
    step(cx, "staged", &[1, 2, 3]);
    step(cx, "untracked", &[1, 2]);
    step(cx, "untracked", &[1, 2, 3]);
    step(cx, "select", &[1, 2, 3]);
    step(cx, "mode", &[2]);
    step(cx, "untracked", &[2]);
    step(cx, "folder-Untracked/src/", &[2]);
    step(cx, "folder-Untracked/src/ui/", &[2, 3]);
    step(cx, "range", &[2, 3]);
    cx.read(|cx| assert_eq!(session.read(cx).changes.selection().len(), 2));
    step(cx, "untracked", &[2]);
    step(cx, "unstaged", &[]);
    cx.read(|cx| assert!(session.read(cx).changes.selection().is_empty()));
    step(cx, "refresh", &[]);
    step(cx, "unstaged", &[2]);
    step(cx, "untracked", &[2, 3]);
    step(cx, "next", &[2, 3]);
    cx.read(|cx| assert_eq!(session.read(cx).changes.selected, Some(3)));
    step(cx, "mode", &[1, 2, 3]);
    step(cx, "mode", &[3]);
    fs::write(repo.join("another"), "new\n").unwrap();
    step(cx, "refresh", &[3, 4]);
    cx.read(|cx| assert_eq!(session.read(cx).changes.selected, Some(4)));
}

#[gpui_kit::test]
fn branch_tree_window(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (repo, git) = demo_repo(dir.path());
    git(&["commit", "--allow-empty", "-qm", "base"]);
    let head = git(&["symbolic-ref", "HEAD"]);
    git(&["branch", "origin/ui/tree"]);
    git(&["branch", "origin/ui/colors"]);
    git(&["remote", "add", "origin", "."]);
    // Keep this synthetic remote tree fixed even when fetch-on-open is enabled.
    git(&["config", "remote.origin.skipFetchAll", "true"]);
    git(&["update-ref", "refs/remotes/origin/tree", "HEAD"]);
    git(&["branch", "-u", "origin/tree", "origin/ui/tree"]);
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    init_app(cx, dir.path(), bridge, Some(repo));
    let mut shell = None;
    let window = cx.open_window(size(px(1360.), px(920.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        shell = Some(view.clone());
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    let session = cx.read(|cx| shell.unwrap().read(cx).active_session().unwrap());
    let filter = cx.read(|cx| session.read(cx).ref_filter_input.clone());
    let step = |cx: &mut TestAppContext, count, action: &'static str| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            assert_eq!(
                session.read(cx).sidebar_nav.len(),
                count,
                "{action}: {:?}",
                session.read(cx).ref_filter_query
            );
            match action {
                "refresh" => w.press("cmd-r", cx),
                "search" => {
                    filter.read(cx).focus_handle(cx).focus(w, cx);
                    w.render_frame(cx);
                    w.input("colors", cx);
                }
                "clear" => {
                    filter.read(cx).focus_handle(cx).focus(w, cx);
                    w.render_frame(cx);
                    for _ in 0..6 {
                        w.press("backspace", cx);
                    }
                }
                id => w.click(id, cx),
            }
        })
        .unwrap();
        cx.run_until_parked();
    };
    step(cx, 3, "ref-sec-remote");
    step(cx, 3, "ref-folder-remote-origin");
    step(cx, 4, "ref-refs/remotes/origin/tree");
    step(cx, 4, "search");
    step(cx, 3, "ref-refs/heads/origin/ui/colors");
    step(cx, 3, "clear");
    step(cx, 6, "ref-folder-local-origin/ui");
    step(cx, 4, "ref-sec-remote");
    git(&["branch", "new/topic"]);
    step(cx, 3, "refresh");
    step(cx, 3, "ref-sec-remote");
    cx.read(|cx| {
        let s = session.read(cx);
        assert_eq!(s.sidebar_nav.len(), 4);
        assert!(s.refs.iter().any(|r| r.short_name == "new/topic"));
        assert_eq!(
            s.filter.mode,
            GraphScopeMode::Ref("refs/heads/origin/ui/colors".into())
        );
        assert!(
            s.refs
                .iter()
                .any(|r| r.upstream.as_deref() == Some("origin/tree"))
        );
    });
    step(cx, 4, "search");
    step(cx, 3, "ref-refs/heads/origin/ui/colors");
    step(cx, 3, "clear");
    cx.read(|cx| assert_eq!(session.read(cx).sidebar_nav.len(), 6));
    assert_eq!(git(&["symbolic-ref", "HEAD"]), head);
}

#[gpui_kit::test]
fn branch_actions_window(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (repo, git) = demo_repo(dir.path());
    git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(&["commit", "--allow-empty", "-qm", "base"]);
    git(&["remote", "add", "origin", "."]);
    git(&["update-ref", "refs/remotes/origin/remote-topic", "HEAD"]);
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    init_app(cx, dir.path(), bridge, Some(repo));
    let mut shell = None;
    let window = cx.open_window(size(px(1360.), px(920.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        shell = Some(view.clone());
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    let session = cx.read(|cx| shell.unwrap().read(cx).active_session().unwrap());
    let click = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            w.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let action = |cx: &mut TestAppContext, source, name: &str, id| {
        click(cx, source);
        if !name.is_empty() {
            cx.update_window(window.into(), |_, w, cx| {
                w.render_frame(cx);
                w.input(name, cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
        click(cx, id);
    };
    let main = "branch-actions-refs/heads/main";
    let topic = "branch-actions-refs/heads/topic";
    let renamed = "branch-actions-refs/heads/renamed";
    action(cx, main, "topic", "branch-create");
    assert_eq!(git(&["branch", "--show-current"]).trim(), "main");
    assert_eq!(git(&["branch", "--list", "topic"]).trim(), "topic");
    click(cx, "ref-refs/heads/topic");
    action(cx, topic, "renamed", "branch-rename");
    cx.read(|cx| {
        assert_eq!(
            session.read(cx).filter.mode,
            GraphScopeMode::Ref("refs/heads/renamed".into())
        )
    });
    let keep = session.read_with(cx, |s, _| s.handle.workdir.join("keep"));
    fs::write(&keep, "unsaved").unwrap();
    action(cx, renamed, "", "branch-switch");
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(git(&["branch", "--show-current"]).trim(), "main");
    action(cx, renamed, "", "branch-switch");
    cx.simulate_prompt_answer("Keep Changes");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&keep).unwrap(), "unsaved");
    fs::remove_file(keep).unwrap();
    assert_eq!(git(&["branch", "--show-current"]).trim(), "renamed");
    action(cx, main, "", "branch-switch");
    for answer in ["Cancel", "Delete branch"] {
        action(cx, renamed, "", "branch-delete");
        assert!(cx.pending_prompt().unwrap().0.contains("renamed"));
        cx.simulate_prompt_answer(answer);
        cx.run_until_parked();
        assert_eq!(
            git(&["branch", "--list", "renamed"]).is_empty(),
            answer != "Cancel"
        );
    }
    action(cx, main, "main", "branch-create");
    assert!(cx.pending_prompt().unwrap().0.contains("main"));
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    cx.read(|cx| {
        assert_ne!(
            session.read(cx).git_output.back().unwrap().exit_code,
            Some(0)
        )
    });
    click(cx, "ref-sec-remote");
    click(cx, "ref-folder-remote-origin");
    action(
        cx,
        "branch-actions-refs/remotes/origin/remote-topic",
        "",
        "branch-track",
    );
    assert_eq!(git(&["branch", "--show-current"]).trim(), "remote-topic");
    assert_eq!(
        git(&["rev-parse", "--abbrev-ref", "@{u}"]).trim(),
        "origin/remote-topic"
    );
}

#[gpui_kit::test]
fn integration_window(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (repo, git) = demo_repo(dir.path());
    git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    let file = repo.join("sample");
    fs::write(&file, "base\n1\n2\n3\n4\n5\n6\n7\n8\nold\n").unwrap();
    git(&["add", "sample"]);
    git(&["commit", "-qm", "base"]);
    git(&["switch", "-c", "topic"]);
    fs::write(&file, "incoming\n1\n2\n3\n4\n5\n6\n7\n8\nright end\n").unwrap();
    git(&["commit", "-qam", "topic"]);
    git(&["switch", "main"]);
    fs::write(&file, "current\n1\n2\n3\n4\n5\n6\n7\n8\nleft end\n").unwrap();
    git(&["commit", "-qam", "main"]);
    let before = git(&["rev-parse", "HEAD"]);
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    init_app(cx, dir.path(), bridge, Some(repo));
    let mut shell = None;
    let window = cx.open_window(size(px(1360.), px(920.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        shell = Some(view.clone());
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    let shell = shell.unwrap();
    let session = cx.read(|cx| shell.read(cx).active_session().unwrap());
    let click = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            w.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    for (id, label) in [("merge-commit", "Merge"), ("branch-rebase", "Rebase")] {
        click(cx, "branch-actions-refs/heads/topic");
        click(cx, id);
        cx.simulate_prompt_answer(label);
        cx.run_until_parked();
        for answer in ["Cancel", "Abort"] {
            cx.read(|cx| {
                assert_eq!(
                    session.read(cx).progress.as_ref().unwrap().conflicts,
                    ["sample"]
                )
            });
            click(cx, "op-abort");
            cx.simulate_prompt_answer(answer);
            cx.run_until_parked();
        }
        cx.read(|cx| assert!(session.read(cx).progress.is_none()));
        assert_eq!(git(&["rev-parse", "HEAD"]), before);
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "current\n1\n2\n3\n4\n5\n6\n7\n8\nleft end\n"
        );
        click(cx, "sidebar-ws-history");
    }

    click(cx, "branch-actions-refs/heads/topic");
    click(cx, "merge-commit");
    cx.simulate_prompt_answer("Merge");
    cx.run_until_parked();
    click(cx, "tree");
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(
            (
                "drop-group",
                app_core::model::ChangeGroup::Conflicted as usize,
            ),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| assert!(session.read(cx).changes.selection().is_empty()));
    cx.dispatch_action(window.into(), FocusComposer);
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        window.input("keep draft", cx)
    })
    .unwrap();
    cx.run_until_parked();
    click(cx, "review-conflicts");
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            shell.read(cx).panels[1]
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        );
        window.press("2", cx);
        assert_eq!(session.read(cx).changes.selection()[0].path, "sample");
        window.click(("resolve-file", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    for id in [
        "merge-base",
        "merge-base",
        "next-conflict",
        "take-reverse",
        "take-left",
        "undo-choice",
        "take-right",
        "undo-choice",
        "take-both",
        "apply-resolution",
    ] {
        click(cx, id);
    }
    assert_eq!(
        git(&["show", ":sample"]),
        "current\nincoming\n1\n2\n3\n4\n5\n6\n7\n8\nright end\nleft end\n"
    );
    click(cx, "op-continue");
    cx.read(|cx| {
        let [summary, _] = session.read(cx).changes.composer.summaries();
        assert_eq!(summary.read(cx).value().as_ref(), "keep draft");
    });
    assert_eq!(
        git(&["show", "HEAD:sample"]),
        "current\nincoming\n1\n2\n3\n4\n5\n6\n7\n8\nright end\nleft end\n"
    );
    assert_eq!(
        git(&["rev-list", "--parents", "-1", "HEAD"])
            .split_whitespace()
            .count(),
        3
    );
}

#[gpui_kit::test]
fn revision_actions_window(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (repo, git) = demo_repo(dir.path());
    git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    for n in 0..3 {
        fs::write(repo.join("file"), n.to_string()).unwrap();
        git(&["add", "file"]);
        git(&["commit", "-qm", &format!("step {n}")]);
    }
    let before = git(&["rev-parse", "HEAD"]);
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    init_app(cx, dir.path(), bridge, Some(repo));
    let window = cx.open_window(size(px(1360.), px(920.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    let click = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            w.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let select = |cx: &mut TestAppContext, ix: usize, platform: bool| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            w.click_with_modifiers(
                ("commit-row", ix),
                gpui_kit::Modifiers {
                    platform,
                    ..Default::default()
                },
                cx,
            );
        })
        .unwrap();
        cx.run_until_parked();
    };
    select(cx, 2, false);
    click(cx, "commit-actions");
    click(cx, "reset-hard");
    assert!(cx.pending_prompt().unwrap().0.contains("Reset"));
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    // Compare two commits neither of which is HEAD, without moving the branch.
    select(cx, 2, false);
    select(cx, 1, true);
    click(cx, "commit-actions");
    click(cx, "compare-pair");
    click(cx, "swap-comparison");
    click(cx, "comparison-layout");
    cx.update_window(window.into(), |_, w, cx| {
        w.render_frame(cx);
        w.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(git(&["rev-parse", "HEAD"]), before);
    assert_eq!(git(&["status", "--porcelain"]), "");
    select(cx, 0, false);
    select(cx, 1, true);
    click(cx, "commit-actions");
    click(cx, "pick");
    assert!(cx.pending_prompt().unwrap().0.contains("Cherry-pick"));
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(git(&["rev-parse", "HEAD"]), before);
    assert_eq!(git(&["show", "HEAD:file"]), "2");
    click(cx, "commit-actions");
    click(cx, "revert");
    cx.simulate_prompt_answer("Revert");
    cx.run_until_parked();
    assert_eq!(git(&["show", "HEAD:file"]), "0");

    select(cx, 1, false);
    click(cx, "commit-actions");
    click(cx, "detach");
    cx.simulate_prompt_answer("Detach HEAD");
    cx.run_until_parked();
    assert!(git(&["branch", "--show-current"]).is_empty());
    let detached = git(&["rev-parse", "HEAD"]);
    assert_ne!(detached, git(&["rev-parse", "main"]));
    select(cx, 0, false);
    click(cx, "branch-from-head");
    cx.update_window(window.into(), |_, w, cx| w.input("rescue", cx))
        .unwrap();
    cx.run_until_parked();
    click(cx, "branch-at");
    cx.simulate_prompt_answer("Create and switch");
    cx.run_until_parked();
    assert_eq!(git(&["branch", "--show-current"]).trim(), "rescue");
    assert_eq!(git(&["rev-parse", "HEAD"]), detached);
    cx.update_window(window.into(), |_, w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("branch-from-head").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn sync_window(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (repo, git) = demo_repo(dir.path());
    git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(&["commit", "--allow-empty", "-qm", "sync test"]);
    let bare = dir.path().join("remote.git");
    git(&["init", "-q", "--bare", bare.to_str().unwrap()]);
    git(&["remote", "add", "origin", bare.to_str().unwrap()]);
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    init_app(cx, dir.path(), bridge, Some(repo.clone()));
    let window = cx.open_window(size(px(960.), px(600.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    let click = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            w.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    click(cx, "open-sync");
    cx.update_window(window.into(), |_, w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("fetch").is_some());
        assert!(w.try_find("push").is_none());
        assert!(w.try_find("remote-remove").is_none());
    })
    .unwrap();
    click(cx, "sync-remotes");
    click(cx, "sync-add");
    click(cx, "sync-back");
    click(cx, "sync-push");
    click(cx, "push");
    assert!(cx.pending_prompt().unwrap().0.contains("origin/main"));
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert!(git(&["ls-remote", "origin"]).is_empty());
    click(cx, "open-sync");
    click(cx, "sync-push");
    click(cx, "push-track");
    click(cx, "push");
    assert!(cx.pending_prompt().unwrap().0.contains("set upstream"));
    cx.simulate_prompt_answer("Proceed");
    cx.run_until_parked();
    assert_eq!(git(&["rev-parse", "HEAD"]), git(&["rev-parse", "@{u}"]));
    assert!(git(&["ls-remote", "origin"]).contains("refs/heads/main"));
    click(cx, "open-sync");
    click(cx, "fetch-all");
    click(cx, "fetch-prune");
    click(cx, "fetch");
    assert!(cx.pending_prompt().is_none());
    click(cx, "open-sync");
    click(cx, "sync-pull");
    click(cx, "pull-ff");
    click(cx, "pull");
    assert!(
        cx.pending_prompt()
            .unwrap()
            .0
            .contains("origin/main into main · Fast-forward only")
    );
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    let remote_tip = git(&["rev-parse", "@{u}"]);
    // Secondary commands still require explicit review and use the visible tip.
    for (steps, expected) in [
        (1, "Push all local tags to origin?"),
        (2, "Replace "),
        (3, "Delete remote branch origin/main at "),
    ] {
        click(cx, "open-sync");
        click(cx, "sync-push");
        click(cx, "sync-more");
        cx.update_window(window.into(), |_, w, cx| {
            for _ in 0..steps {
                w.press("down", cx);
            }
            w.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let prompt = cx.pending_prompt().unwrap().0;
        assert!(prompt.starts_with(expected), "{prompt}");
        if steps > 1 {
            assert!(prompt.contains(&remote_tip[..7]), "{prompt}");
        }
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
    }
    assert!(git(&["ls-remote", "origin"]).contains(remote_tip.trim()));
    fs::write(repo.join("to-publish"), "local work").unwrap();
    git(&["add", "to-publish"]);
    git(&[
        "remote",
        "set-url",
        "--push",
        "origin",
        dir.path().join("missing.git").to_str().unwrap(),
    ]);
    click(cx, "sidebar-ws-changes");
    cx.dispatch_action(window.into(), FocusComposer);
    cx.run_until_parked();
    cx.update_window(window.into(), |_, w, cx| w.input("keep local", cx))
        .unwrap();
    cx.run_until_parked();
    click(cx, "submit-and-push");
    assert_eq!(git(&["log", "-1", "--format=%s"]).trim(), "keep local");
    click(cx, "push");
    cx.simulate_prompt_answer("Proceed");
    cx.run_until_parked();
    assert!(cx.pending_prompt().unwrap().0.contains("failed"));
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    assert_eq!(git(&["rev-parse", "@{u}"]), remote_tip);
    assert_eq!(git(&["show", "HEAD:to-publish"]), "local work");
    assert!(git(&["status", "--porcelain"]).is_empty());
}

#[gpui_kit::test]
fn sync_setup_and_branch_selection(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (repo, git) = demo_repo(dir.path());
    git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(&["commit", "--allow-empty", "-qm", "setup"]);
    git(&["branch", "topic/one"]);
    let bare = dir.path().join("local.git");
    git(&["init", "-q", "--bare", bare.to_str().unwrap()]);
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    init_app(cx, dir.path(), bridge, Some(repo));
    let window = cx.open_window(size(px(960.), px(600.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    let interact = |cx: &mut TestAppContext, f: &dyn Fn(&mut Window, &mut App)| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            f(w, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let click = |cx: &mut TestAppContext, id: &'static str| interact(cx, &|w, cx| w.click(id, cx));
    click(cx, "open-sync");
    interact(cx, &|w, cx| {
        assert!(w.try_find("sync-push").is_none());
        assert_eq!(w.find("remote-add").disabled(), Some(true));
        w.click("sync-url", cx);
        w.input(bare.to_str().unwrap(), cx);
    });
    click(cx, "remote-add");
    assert_eq!(
        git(&["remote", "get-url", "origin"]).trim(),
        bare.to_str().unwrap()
    );
    click(cx, "open-sync");
    click(cx, "sync-push");
    click(cx, "push-from");
    interact(cx, &|w, cx| {
        w.press("down", cx);
        w.press("enter", cx);
    });
    click(cx, "push");
    let prompt = cx.pending_prompt().unwrap().0;
    assert!(
        prompt.contains("Push topic/one (") && prompt.contains("origin/topic/one"),
        "{prompt}"
    );
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(git(&["branch", "--show-current"]).trim(), "main");
    assert!(git(&["ls-remote", "origin"]).is_empty());
}

#[gpui_kit::test]
fn sync_remote_destinations(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (repo, git) = demo_repo(dir.path());
    git(&["symbolic-ref", "HEAD", "refs/heads/editor"]);
    git(&["commit", "--allow-empty", "-qm", "initial"]);
    let fork = dir.path().join("fork.git");
    let origin = dir.path().join("origin.git");
    for path in [&fork, &origin] {
        git(&["init", "-q", "--bare", path.to_str().unwrap()]);
    }
    git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    git(&["remote", "add", "fork", fork.to_str().unwrap()]);
    git(&["push", "-qu", "origin", "editor:review/jane"]);

    git(&["branch", "topic"]);
    git(&["push", "-qu", "fork", "topic:preview"]);
    let bridge = Arc::new(Bridge::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    bridge.1.set(tx).unwrap();
    init_app(cx, dir.path(), bridge, Some(repo));
    let window = cx.open_window(size(px(960.), px(600.)), |w, cx| {
        let view = cx.new(|cx| BetterGitShell::new(w, cx, Instant::now()));
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    let click = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            w.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let select = |cx: &mut TestAppContext, picker: &'static str, key: &'static str| {
        cx.update_window(window.into(), |_, w, cx| {
            w.render_frame(cx);
            w.click(picker, cx);
            w.render_frame(cx);
            w.press(key, cx);
            w.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
    };

    for (page, submit, expected) in [
        ("sync-push", "push", "fork/editor"),
        ("sync-push", "push", "fork/preview"),
        ("sync-pull", "pull", "fork/editor into editor"),
        ("sync-pull", "pull", "origin/review/jane into editor"),
    ] {
        click(cx, "open-sync");
        click(cx, "sync-push");
        click(cx, "push-track");
        if expected != "fork/editor" {
            select(cx, "push-from", "down");
        }
        select(cx, "sync-remote", "up");
        if expected.starts_with("origin/") {
            select(cx, "sync-remote", "down");
        }
        click(cx, page);
        click(cx, submit);
        let prompt = cx.pending_prompt().unwrap().0;
        assert!(prompt.contains(expected), "{prompt}");
        assert!(!prompt.contains("set upstream"), "{prompt}");
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
    }
    assert_eq!(git(&["branch", "--show-current"]).trim(), "editor");
}
