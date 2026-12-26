use super::*;

#[gpui_kit::test]
fn publish_after_divergence(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (repo, git) = demo_repo(root.path());
    let remote = root.path().join("team.git");
    git(&[
        "init",
        "-q",
        "--bare",
        "-b",
        "main",
        remote.to_str().unwrap(),
    ]);
    git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    fs::create_dir(repo.join("src")).unwrap();
    let file = repo.join("src/item.txt");
    fs::write(&file, "start\nbase\nend\n").unwrap();
    git(&["add", "src"]);
    git(&["commit", "-qm", "base"]);
    git(&["push", "-qu", "origin", "main"]);
    fs::write(&file, "start\nlocal\nend\n").unwrap();
    git(&["add", "src"]);

    let bridge = Arc::new(Bridge::default());
    let (sender, _events) = std::sync::mpsc::channel();
    bridge.1.set(sender).unwrap();
    init_app(cx, root.path(), bridge, Some(repo.clone()));
    let window = cx.open_window(size(px(1360.), px(920.)), |window, cx| {
        let shell = cx.new(|cx| BetterGitShell::new(window, cx, Instant::now()));
        Root::new(shell, window, cx)
    });
    cx.run_until_parked();
    let click = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let proceed = |cx: &mut TestAppContext, action: &'static str| {
        click(cx, action);
        assert!(cx.pending_prompt().unwrap().0.contains("origin/main"));
        cx.simulate_prompt_answer("Proceed");
        cx.run_until_parked();
    };

    click(cx, "sidebar-ws-changes");
    click(cx, "tree");
    cx.dispatch_action(window.into(), FocusComposer);
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        window.input("local work", cx)
    })
    .unwrap();
    cx.run_until_parked();
    click(cx, "submit-and-push");
    let local = git(&["rev-parse", "HEAD"]);
    assert_eq!(git(&["log", "-1", "--format=%s"]).trim(), "local work");

    let (peer, peer_git) = demo_repo(&root.path().join("peer"));
    peer_git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    peer_git(&["fetch", "origin"]);
    peer_git(&["switch", "--detach", "origin/main"]);
    fs::write(peer.join("src/item.txt"), "start\nteam\nend\n").unwrap();
    peer_git(&["commit", "-qam", "team work"]);
    peer_git(&["push", "origin", "HEAD:main"]);
    let team = peer_git(&["rev-parse", "HEAD"]);

    proceed(cx, "push");
    assert!(cx.pending_prompt().unwrap().0.contains("failed"));
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    assert_eq!(git(&["rev-parse", "HEAD"]), local);
    assert_eq!(git(&["rev-parse", "@{u}"]), team);
    click(cx, "open-sync");
    click(cx, "sync-pull");
    click(cx, "pull-merge");
    proceed(cx, "pull");
    assert_eq!(git(&["rev-parse", "MERGE_HEAD"]), team);
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("op-continue").disabled(), Some(true));
        window.click(("resolve-file", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    click(cx, "take-both");
    click(cx, "apply-resolution");
    assert_eq!(git(&["show", ":src/item.txt"]), "start\nlocal\nteam\nend\n");
    click(cx, "op-continue");
    assert_eq!(git(&["rev-parse", "HEAD^1"]), local);
    assert_eq!(git(&["rev-parse", "HEAD^2"]), team);
    assert!(!repo.join(".git/MERGE_HEAD").exists());
    assert!(git(&["status", "--porcelain"]).is_empty());

    click(cx, "open-sync");
    click(cx, "sync-push");
    proceed(cx, "push");
    let merged = git(&["rev-parse", "HEAD"]);
    assert_eq!(git(&["rev-parse", "@{u}"]), merged);
    assert_eq!(
        peer_git(&["ls-remote", "origin", "refs/heads/main"]),
        format!("{}\trefs/heads/main\n", merged.trim())
    );
}
