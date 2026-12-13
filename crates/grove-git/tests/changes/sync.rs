use super::*;
use grove_core::{
    model::{CommitId, PullStrategy},
    op::sync::{CreateRepo, Sync, Sync::*, Transfer},
};
impl Fixture {
    fn sync(&self, req: Sync) -> grove_core::Result<()> {
        let (tx, rx) = mpsc::channel();
        let out = self
            .service
            .sync(&self.repo, &req, &Transfer::default(), &tx);
        for event in rx.try_iter() {
            assert!(!format!("{event:?}").contains("secret-test"));
        }
        out
    }
    fn push(&self, lease: Option<CommitId>) -> grove_core::Result<()> {
        self.sync(Push {
            remote: "origin".into(),
            branch: "main".into(),
            local: self.branch_ref("main"),
            lease,
            track: true,
        })
    }
    fn add_remote(&self) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().to_str().unwrap();
        self.git(&["init", "-q", "--bare", "-b", "main", path]);
        self.sync(Add("origin".into(), path.into())).unwrap();
        self.push(None).unwrap();
        d
    }
}
#[test]
fn competing_writer_cannot_be_overwritten_by_prefetch() {
    let f = Fixture::with_branch();
    let bare = f.add_remote();
    let expected = f.branch_ref("origin/main").target;
    let peer = Fixture::with_branch();
    peer.git(&["remote", "add", "origin", bare.path().to_str().unwrap()]);
    peer.git(&["fetch", "origin"]);
    peer.git(&["reset", "--hard", "origin/main"]);
    peer.git(&["commit", "--allow-empty", "-m", "theirs"]);
    peer.git(&["push", "origin", "main"]);
    f.git(&["commit", "--allow-empty", "-m", "ours"]);
    assert!(f.push(Some(expected)).is_err());
    assert!(f.push(None).is_err());
    assert_eq!(
        f.git(&["log", "-1", "--format=%s", "origin/main"]).trim(),
        "theirs"
    );
    let advanced = f.branch_ref("origin/main").target;
    assert!(
        f.sync(Delete {
            remote: "origin".into(),
            branch: "main".into(),
            expected
        })
        .is_err()
    );
    f.push(Some(advanced)).unwrap();
    assert_eq!(
        f.branch_ref("origin/main").target,
        f.branch_ref("main").target
    );
    f.git(&["tag", "v1"]);
    f.sync(Tags("origin".into())).unwrap();
    assert!(
        f.git(&["ls-remote", "--tags", "origin"])
            .contains("refs/tags/v1")
    );
}
#[test]
fn pull_strategies_and_remote_lifecycle() {
    let f = Fixture::with_branch();
    let bare = f.add_remote();
    let url = bare.path().to_str().unwrap();
    assert!(
        f.sync(Add(
            "bad".into(),
            "https://secret-test@example.org/repo".into()
        ))
        .is_err()
    );
    f.sync(SetUrl("origin".into(), url.into())).unwrap();
    assert_eq!(f.service.remotes(&f.repo).unwrap(), ["origin"]);
    for strategy in [
        PullStrategy::FfOnly,
        PullStrategy::Merge,
        PullStrategy::Rebase,
    ] {
        f.git(&["switch", "-c", "peer"]);
        f.git(&["commit", "--allow-empty", "-m", "advance"]);
        f.git(&["push", "origin", "HEAD:main"]);
        f.git(&["switch", "main"]);
        f.git(&["branch", "-D", "peer"]);
        if strategy != PullStrategy::FfOnly {
            f.git(&["commit", "--allow-empty", "-m", "local"]);
        }
        f.sync(Pull {
            remote: "origin".into(),
            branch: "main".into(),
            current: f.branch_ref("main"),
            strategy,
        })
        .unwrap();
        f.git(&["merge-base", "--is-ancestor", "origin/main", "HEAD"]);
        f.push(None).unwrap();
    }
    f.sync(Fetch {
        remote: None,
        prune: true,
    })
    .unwrap();
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("clone demo");
    let create = |source| {
        f.service.create_repo(
            &CreateRepo {
                destination: dest.clone(),
                source,
                recursive: true,
            },
            &Transfer::default(),
            &mpsc::channel().0,
        )
    };
    create(Some(url.into())).unwrap();
    assert!(dest.join("file").is_file());
    assert!(create(None).is_err());
    f.sync(Remove("origin".into())).unwrap();
    assert!(f.service.remotes(&f.repo).unwrap().is_empty());
}
#[cfg(unix)]
#[test]
fn cancel_live_fetch_preserves_refs_and_cleans_up() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let f = Fixture::with_branch();
    let _bare = f.add_remote();
    let old = f.git(&["show-ref"]);
    f.git(&[
        "config",
        "remote.origin.uploadpack",
        "touch .git/started; sleep 20; git-upload-pack",
    ]);
    let transfer = Transfer::default();
    let start = Instant::now();
    thread::scope(|s| {
        let task = s.spawn(|| {
            f.service.sync(
                &f.repo,
                &Fetch {
                    remote: Some("origin".into()),
                    prune: false,
                },
                &transfer,
                &mpsc::channel().0,
            )
        });
        while !f.repo.workdir.join(".git/started").exists()
            && start.elapsed() < Duration::from_secs(3)
        {
            thread::sleep(Duration::from_millis(20));
        }
        transfer.cancel.cancel();
        assert!(matches!(task.join().unwrap(), Err(Error::Cancelled)));
    });
    assert!(start.elapsed() < Duration::from_secs(3));
    assert_eq!(old, f.git(&["show-ref"]));
    assert!(f.status().is_empty());
    f.git(&["config", "--unset", "remote.origin.uploadpack"]);
    f.sync(Fetch {
        remote: Some("origin".into()),
        prune: true,
    })
    .unwrap();
    f.git(&["fsck", "--no-dangling"]);
}

#[test]
fn atomic_remote_rename_rejects_collisions_and_allows_reviewed_delete() {
    let f = Fixture::with_branch();
    let _bare = f.add_remote();
    f.git(&["push", "origin", "HEAD:refs/heads/old"]);
    let expected = f.branch_ref("origin/old").target;
    let rename = |new: &str| {
        f.sync(Rename {
            remote: "origin".into(),
            branch: "old".into(),
            new: new.into(),
            expected,
        })
    };
    assert!(rename("main").is_err());
    assert!(f.git(&["ls-remote", "origin"]).contains("refs/heads/old"));
    rename("team/new").unwrap();
    assert!(rename("resurrected").is_err());
    let refs = f.git(&["ls-remote", "origin"]);
    assert!(!refs.contains("refs/heads/old"));
    assert!(!refs.contains("resurrected"));
    assert!(refs.contains("refs/heads/team/new"));
    f.sync(Delete {
        remote: "origin".into(),
        branch: "team/new".into(),
        expected,
    })
    .unwrap();
    assert!(!f.git(&["ls-remote", "origin"]).contains("team/new"));
}
