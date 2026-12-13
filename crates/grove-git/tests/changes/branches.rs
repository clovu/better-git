use super::Fixture;
use grove_core::{
    model::Ref,
    op::{BranchAction, BranchAction::*, BranchRequest},
    port::GitReader,
};
use grove_git::Git2Reader;
use std::sync::mpsc;

impl Fixture {
    pub(super) fn with_branch() -> Self {
        let f = Self::new();
        f.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
        f.write("file", "base");
        f.git(&["add", "file"]);
        f.git(&["commit", "-qm", "base"]);
        f
    }
    pub(super) fn branch_ref(&self, name: &str) -> Ref {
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

use grove_core::op::integration::{Control, Integration, Sequence, Strategy};
impl Fixture {
    fn diverged(conflict: bool) -> Self {
        let f = Self::with_branch();
        f.git(&["switch", "-c", "topic"]);
        f.write("file", "incoming\n");
        f.git(&["commit", "-qam", "incoming"]);
        f.git(&["switch", "main"]);
        if conflict {
            f.write("file", "current\n");
            f.git(&["commit", "-qam", "current"]);
        }
        f
    }
    fn integrate(&self, request: Integration) -> grove_core::Result<()> {
        self.service
            .integrate(&self.repo, request, &mpsc::channel().0)
    }
    fn start(&self, strategy: Strategy) -> grove_core::Result<()> {
        self.integrate(Integration::Start {
            current: Box::new(self.branch_ref("main")),
            incoming: Box::new(self.branch_ref("topic")),
            strategy,
        })
    }
}
#[test]
fn merge_modes_have_distinct_history_and_index_effects() {
    for strategy in [
        Strategy::FastForward,
        Strategy::MergeCommit,
        Strategy::Squash,
    ] {
        let f = Fixture::diverged(false);
        let before = f.git(&["rev-parse", "HEAD"]);
        f.start(strategy).unwrap();
        match strategy {
            Strategy::FastForward => assert_eq!(
                f.git(&["rev-parse", "HEAD"]),
                f.git(&["rev-parse", "topic"])
            ),
            Strategy::MergeCommit => assert_eq!(
                f.git(&["rev-list", "--parents", "-1", "HEAD"])
                    .split_whitespace()
                    .count(),
                3
            ),
            _ => {
                assert_eq!(before, f.git(&["rev-parse", "HEAD"]));
                assert_eq!(f.git(&["diff", "--cached", "--name-only"]), "file\n");
            }
        }
    }
}
#[test]
fn conflicted_steps_recheck_progress_and_can_resume_or_abort() {
    for (strategy, kind) in [
        (Strategy::MergeCommit, Sequence::Merge),
        (Strategy::Rebase, Sequence::Rebase),
    ] {
        for action in [Control::Abort, Control::Continue, Control::Skip] {
            let f = Fixture::diverged(true);
            let before = f.git(&["rev-parse", "HEAD"]);
            assert!(f.start(Strategy::FastForward).is_err());
            assert!(f.start(strategy).is_err());
            let progress = || f.service.progress(&f.repo).unwrap();
            let p = progress().unwrap();
            assert_eq!(p.sequence, kind);
            assert_eq!(p.conflicts, ["file"]);
            assert!(
                f.integrate(Integration::Control(p.clone(), Control::Continue))
                    .is_err()
            );
            if action == Control::Continue {
                f.write("file", "resolved\n");
                f.git(&["add", "file"]);
                assert!(f.integrate(Integration::Control(p, action)).is_err());
            }
            let result = f.integrate(Integration::Control(progress().unwrap(), action));
            if action == Control::Skip && kind == Sequence::Merge {
                assert!(result.is_err());
                continue;
            }
            result.unwrap();
            assert!(progress().is_none());
            assert_eq!(f.git(&["branch", "--show-current"]), "main\n");
            if action == Control::Abort {
                assert_eq!(before, f.git(&["rev-parse", "HEAD"]));
            }
        }
    }
}
#[test]
fn resolution_rejects_markers_and_external_edits() {
    let f = Fixture::diverged(true);
    assert!(f.start(Strategy::MergeCommit).is_err());
    let review = f.service.conflict(&f.repo, "file").unwrap();
    let apply = |text| f.integrate(Integration::Resolve(Box::new(review.clone()), text));
    assert!(apply(review.text.clone()).is_err());
    f.write("file", "external\n");
    assert!(apply("edited\n".into()).is_err());
    assert_eq!(
        std::fs::read_to_string(f.repo.workdir.join("file")).unwrap(),
        "external\n"
    );
    assert_eq!(f.git(&["diff", "--name-only", "--diff-filter=U"]), "file\n");
}

use grove_core::{
    model::CommitId,
    op::history::{ResetMode, RevisionAction as Action, RevisionRequest},
};
impl Fixture {
    fn revisions(&self, action: Action, ids: Vec<CommitId>) -> grove_core::Result<()> {
        let base = self.service.snapshot(&self.repo)?.base;
        self.integrate(Integration::Revisions(RevisionRequest {
            head: base.head.unwrap(),
            branch: base.branch,
            ids,
            action,
        }))
    }
}
#[test]
fn compare_and_reset_matrix() {
    for mode in [
        ResetMode::Soft,
        ResetMode::Mixed,
        ResetMode::Keep,
        ResetMode::Hard,
    ] {
        let f = Fixture::diverged(true);
        let head = f.branch_ref("main").target;
        let target = f.branch_ref("topic").target;
        let diff = Git2Reader.compare(&f.repo, head, target).unwrap();
        assert!(diff.ahead[0].contains("current"));
        assert!(diff.behind[0].contains("incoming"));
        assert_eq!(diff.files.len(), 1);
        if mode == ResetMode::Hard {
            f.write("file", "dirty");
            assert!(f.revisions(Action::Reset(mode), vec![target]).is_err());
            f.write("file", "current\n");
        }
        f.revisions(Action::Reset(mode), vec![target]).unwrap();
        assert_eq!(f.branch_ref("main").target, target);
        assert_eq!(
            f.git(&["show", ":file"]),
            if mode == ResetMode::Soft {
                "current\n"
            } else {
                "incoming\n"
            }
        );
        assert_eq!(
            std::fs::read_to_string(f.repo.workdir.join("file")).unwrap(),
            if matches!(mode, ResetMode::Keep | ResetMode::Hard) {
                "incoming\n"
            } else {
                "current\n"
            }
        );
    }
}
#[test]
fn ordered_replay_detach_and_recover() {
    let f = Fixture::diverged(false);
    let a = f.branch_ref("topic").target;
    f.git(&["switch", "topic"]);
    f.write("file", "second\n");
    f.git(&["commit", "-qam", "second"]);
    let b = f.branch_ref("topic").target;
    f.git(&["switch", "main"]);
    f.revisions(Action::Pick, vec![a, b]).unwrap();
    assert_eq!(f.git(&["show", "HEAD:file"]), "second\n");
    f.revisions(Action::Revert, vec![b, a]).unwrap();
    assert_eq!(f.git(&["show", "HEAD:file"]), "base");
    f.revisions(Action::Detach, vec![a]).unwrap();
    assert!(f.git(&["branch", "--show-current"]).is_empty());
    f.revisions(Action::Branch("recovered".into()), vec![a])
        .unwrap();
    assert!(f.branch_ref("recovered").is_head);
}
