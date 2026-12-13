use super::Fixture;
use grove_core::{
    model::Ref,
    op::{BranchAction, BranchAction::*, BranchRequest},
    port::GitReader,
};
use grove_git::Git2Reader;
use std::sync::mpsc;

impl Fixture {
    fn with_branch() -> Self {
        let f = Self::new();
        f.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
        f.write("file", "base");
        f.git(&["add", "file"]);
        f.git(&["commit", "-qm", "base"]);
        f
    }
    fn branch_ref(&self, name: &str) -> Ref {
        Git2Reader
            .refs(&self.repo)
            .unwrap()
            .into_iter()
            .find(|r| r.short_name == name)
            .unwrap()
    }
    fn branch_action(&self, source: Ref, action: BranchAction) -> grove_core::Result<()> {
        let (tx, _rx) = mpsc::channel();
        self.service
            .branch(&self.repo, BranchRequest { source, action }, &tx)
    }
}

#[test]
fn rejects_invalid_names_stale_targets_and_unmerged_deletion() {
    let f = Fixture::with_branch();
    let main = f.branch_ref("main");
    for name in ["", "-D", "@{-1}", "HEAD", "abc..def", "bad\0name"] {
        assert!(f.branch_action(main.clone(), Create(name.into())).is_err());
    }
    assert!(f.branch_action(main.clone(), Delete).is_err());
    f.branch_action(main, Create("topic".into())).unwrap();
    let old = f.branch_ref("topic");
    f.git(&["switch", "topic"]);
    f.git(&["commit", "--allow-empty", "-qm", "later"]);
    f.git(&["switch", "main"]);
    assert!(f.branch_action(old, Rename("moved".into())).is_err());
    assert!(f.branch_action(f.branch_ref("topic"), Delete).is_err());
    assert_eq!(
        f.git(&["log", "-1", "--format=%s", "topic"]).trim(),
        "later"
    );
}

#[test]
fn switch_preserves_dirty_and_ignored_files() {
    let f = Fixture::with_branch();
    f.git(&["switch", "-c", "topic"]);
    f.write("file", "new");
    f.write("ignored", "tracked");
    f.git(&["add", "file", "ignored"]);
    f.git(&["commit", "-qm", "changed"]);
    f.git(&["switch", "main"]);
    let topic = f.branch_ref("topic");
    f.write("file", "dirty");
    assert!(f.branch_action(topic.clone(), Switch).is_err());
    assert_eq!(
        std::fs::read_to_string(f.repo.workdir.join("file")).unwrap(),
        "dirty"
    );
    f.write("file", "base");
    f.write(".gitignore", "ignored\n");
    f.write("ignored", "local");
    assert!(f.branch_action(topic, Switch).is_err());
    assert_eq!(
        std::fs::read_to_string(f.repo.workdir.join("ignored")).unwrap(),
        "local"
    );
    assert!(f.branch_ref("main").is_head);
}

#[test]
fn remote_tracking_does_not_reuse_a_local_name() {
    let f = Fixture::with_branch();
    f.git(&["remote", "add", "origin", "."]);
    f.git(&["update-ref", "refs/remotes/origin/team/topic", "HEAD"]);
    let remote = f.branch_ref("origin/team/topic");
    f.branch_action(remote.clone(), SetUpstream(Box::new(f.branch_ref("main"))))
        .unwrap();
    assert_eq!(
        f.branch_ref("main").upstream.as_deref(),
        Some("origin/team/topic")
    );
    assert!(
        f.branch_action(remote.clone(), Track("main".into()))
            .is_err()
    );
    f.branch_action(remote, Track("team/topic".into())).unwrap();
    let local = f.branch_ref("team/topic");
    assert!(local.is_head);
    assert_eq!(local.upstream.as_deref(), Some("origin/team/topic"));
}
