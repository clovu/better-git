use app_core::{
    Error,
    event::RepoEvent,
    model::{
        Change, ChangeGroup::*, DiffScopePreference as Scope, FileSpecialHint, RepoHandle,
        WhitespaceMode,
    },
    op::{CommitMode, CommitRequest},
    port::GitEnvironment,
    service::ChangesService,
};
use git::{CliWriter, Git2Reader, SystemGitEnvironment};
use std::{
    fs,
    process::Command,
    sync::{Arc, mpsc},
};

struct Fixture {
    _dir: tempfile::TempDir,
    repo: RepoHandle,
    service: ChangesService,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        git2::Repository::init(dir.path()).unwrap();
        let repo = SystemGitEnvironment.discover_repo(dir.path()).unwrap();
        let service = ChangesService::new(Arc::new(Git2Reader), Arc::new(CliWriter::default()));
        let f = Self {
            _dir: dir,
            repo,
            service,
        };
        f.git(&["config", "core.hooksPath", ".git/no-hooks"]);
        f.git(&["config", "core.autocrlf", "false"]);
        f.git(&["config", "user.name", "Better Git"]);
        f.git(&["config", "user.email", "test@example.org"]);
        f.git(&["config", "commit.gpgSign", "false"]);
        f
    }
    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(&self.repo.workdir)
            .args([
                "-c",
                "user.name=Better Git",
                "-c",
                "user.email=test@example.org",
                "-c",
                "commit.gpgSign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    fn write(&self, path: &str, text: &str) {
        fs::write(self.repo.workdir.join(path), text).unwrap();
    }
    fn status(&self) -> Vec<Change> {
        self.service.status(&self.repo).unwrap()
    }
    fn toggle(&self, file: &Change) {
        let (tx, rx) = mpsc::channel();
        self.service
            .toggle_stage(&self.repo, file.clone(), &tx)
            .unwrap();
        let RepoEvent::CommandExecuted(record) = rx.try_recv().unwrap() else {
            panic!()
        };
        assert_eq!(record.exit_code, Some(0));
        assert!(record.command_line.contains("--literal-pathspecs"));
    }
    fn patch(&self, file: &Change, scope: Scope) -> String {
        self.service
            .preview(&self.repo, file, scope, 3, WhitespaceMode::None, false)
            .unwrap()
            .files
            .remove(0)
            .patch
    }
}

#[test]
fn unborn_literal_paths_and_ignored_files() {
    let f = Fixture::new();
    f.write(".git/info/exclude", "ignored\n");
    f.write("ignored", "skip");
    f.write("a*.txt", "first\n");
    f.write("abc.txt", "second\n");
    let rows = f.status();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].group, Untracked);
    assert!(f.patch(&rows[0], Scope::Unstaged).contains("+first"));
    f.toggle(&rows[0]);
    assert_eq!(f.git(&["ls-files"]), "a*.txt\n");
    let staged = &f.status()[0];
    assert_eq!(staged.group, Staged);
    assert!(f.patch(staged, Scope::Staged).contains("+first"));
    f.toggle(staged);
    assert_eq!(rows, f.status());
}

#[test]
fn partially_staged_file_has_two_rows_and_three_distinct_diffs() {
    let f = Fixture::new();
    f.write("file", "base\n");
    f.git(&["add", "file"]);
    f.git(&["commit", "-m", "base"]);
    f.write("file", "index\n");
    f.toggle(&f.status()[0]);
    f.write("file", "working tree\n");
    let rows = f.status();
    assert_eq!(
        rows.iter().map(|r| r.group).collect::<Vec<_>>(),
        [Staged, Unstaged]
    );
    assert!(f.patch(&rows[0], Scope::Staged).contains("-base\n+index"));
    assert!(
        f.patch(&rows[1], Scope::Unstaged)
            .contains("-index\n+working tree")
    );
    assert!(
        f.patch(&rows[1], Scope::All)
            .contains("-base\n+working tree")
    );
    f.toggle(&rows[0]);
    assert_eq!(f.git(&["show", ":file"]), "base\n");
    assert_eq!(
        fs::read_to_string(f.repo.workdir.join("file")).unwrap(),
        "working tree\n"
    );
}

#[test]
fn rename_unstages_both_paths_without_touching_disk() {
    let f = Fixture::new();
    f.write("old", "content\n");
    f.git(&["add", "old"]);
    f.git(&["commit", "-m", "base"]);
    f.git(&["mv", "old", "new name"]);
    let rows = f.status();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].old_path.as_deref(), Some("old"));
    f.toggle(&rows[0]);
    assert_eq!(f.git(&["ls-files"]), "old\n");
    assert!(f.repo.workdir.join("new name").exists());
    let deleted = &f.status()[0];
    assert_eq!(deleted.group, Unstaged);
    f.toggle(deleted);
    assert!(f.git(&["ls-files"]).is_empty());
}

#[test]
fn conflicted_file_is_not_an_implicit_resolution() {
    let f = Fixture::new();
    f.write("file", "base\n");
    f.git(&["add", "file"]);
    f.git(&["commit", "-m", "base"]);
    f.git(&["checkout", "-b", "other"]);
    f.write("file", "theirs\n");
    f.git(&["commit", "-am", "theirs"]);
    f.git(&["checkout", "-"]);
    f.write("file", "ours\n");
    f.git(&["commit", "-am", "ours"]);
    assert!(
        !Command::new("git")
            .current_dir(&f.repo.workdir)
            .args([
                "-c",
                "user.name=Better Git",
                "-c",
                "user.email=test@example.org",
                "merge",
                "other"
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let rows = f.status();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].group, Conflicted);
    let (tx, rx) = mpsc::channel();
    assert!(
        f.service
            .toggle_stage(&f.repo, rows[0].clone(), &tx)
            .is_err()
    );
    assert!(rx.try_recv().is_err());
    assert_eq!(f.status(), rows);
    assert!(
        f.service
            .commit(&f.repo, f.request(CommitMode::Reword, "blocked"), &tx)
            .is_err()
    );
    // Resolving the index does not end the merge. A regular commit here would
    // accidentally complete it rather than perform the requested operation.
    f.write("file", "resolved\n");
    f.git(&["add", "file"]);
    assert_eq!(f.status()[0].group, Staged);
    let snapshot = f.service.snapshot(&f.repo).unwrap();
    assert!(snapshot.operation_in_progress);
    assert!(
        f.service
            .undo_commit(&f.repo, snapshot.undo.unwrap(), &tx)
            .is_err()
    );
    f.write("extra", "keep");
    let req = f.discard_request("extra", None);
    assert!(f.service.discard(&f.repo, req, &tx).is_err());
    assert_eq!(f.read("extra"), "keep");
    assert!(
        f.service
            .commit(&f.repo, f.request(CommitMode::New, "blocked"), &tx)
            .is_err()
    );
    assert!(rx.try_recv().is_err());
    assert_eq!(f.git(&["log", "-1", "--format=%s"]), "ours\n");
}

#[test]
fn untracked_binary_is_not_parsed_as_text() {
    let f = Fixture::new();
    f.write("data", "a\0b");
    let diff = f
        .service
        .preview(
            &f.repo,
            &f.status()[0],
            Scope::Unstaged,
            3,
            WhitespaceMode::None,
            false,
        )
        .unwrap();
    assert!(matches!(
        diff.files[0].hint,
        Some(FileSpecialHint::Binary { .. })
    ));
}

#[test]
fn busy_index_is_never_removed_and_errors_are_logged() {
    let f = Fixture::new();
    f.write("file", "content");
    f.write(".git/index.lock", "foreign");
    let (tx, rx) = mpsc::channel();
    let result = f.service.toggle_stage(&f.repo, f.status().remove(0), &tx);
    assert!(matches!(result, Err(Error::RepoBusy)), "{result:?}");
    assert!(rx.try_iter().count() > 1);
    assert_eq!(
        fs::read_to_string(f.repo.workdir.join(".git/index.lock")).unwrap(),
        "foreign"
    );
}

impl Fixture {
    fn request(&self, mode: CommitMode, summary: &str) -> CommitRequest {
        CommitRequest {
            base: self.service.snapshot(&self.repo).unwrap().base,
            mode,
            summary: summary.into(),
            description: String::new(),
            sign_off: false,
        }
    }
    fn commit(&self, request: CommitRequest) -> app_core::event::CommandRecord {
        let (tx, rx) = mpsc::channel();
        self.service.commit(&self.repo, request, &tx).unwrap();
        let RepoEvent::CommandExecuted(record) = rx.try_recv().unwrap() else {
            panic!()
        };
        assert_eq!(record.exit_code, Some(0));
        record
    }
}

#[test]
fn commits_only_reviewed_index_with_body_and_sign_off() {
    let f = Fixture::new();
    f.write("tracked", "staged\n");
    f.toggle(&f.status()[0]);
    f.write("tracked", "unstaged\n");
    f.write("extra", "untracked");
    let mut request = f.request(CommitMode::New, "--literal summary");
    request.sign_off = true;
    request.description = "第一段\n\nsecond paragraph".into();
    let record = f.commit(request);
    assert!(!record.command_line.contains("summary"));
    assert!(record.command_line.contains("--file=-"));
    assert_eq!(f.git(&["show", "HEAD:tracked"]), "staged\n");
    assert_eq!(f.status().len(), 2);
    let msg = f
        .service
        .snapshot(&f.repo)
        .unwrap()
        .previous_message
        .unwrap();
    assert!(msg.starts_with("--literal summary\n\n第一段\n\nsecond paragraph\n\nSigned-off-by: Better Git <test@example.org>"), "{msg}");
}

#[test]
fn reword_keeps_the_index_and_amend_includes_it() {
    let f = Fixture::new();
    f.write("one", "old");
    f.toggle(&f.status()[0]);
    f.commit(f.request(CommitMode::New, "base"));
    f.write("one", "new");
    f.toggle(&f.status()[0]);
    f.write("one", "worktree");
    f.commit(f.request(CommitMode::Reword, "reworded"));
    assert_eq!(f.git(&["show", "HEAD:one"]), "old");
    assert_eq!(f.git(&["show", ":one"]), "new");
    assert_eq!(f.git(&["log", "-1", "--format=%s"]), "reworded\n");
    f.commit(f.request(CommitMode::Amend, "amended"));
    assert_eq!(f.git(&["show", "HEAD:one"]), "new");
    assert_eq!(f.git(&["rev-list", "--count", "HEAD"]), "1\n");
    assert_eq!(
        fs::read_to_string(f.repo.workdir.join("one")).unwrap(),
        "worktree"
    );
}

#[test]
fn refuses_blank_unborn_empty_stale_and_switched_branch_requests_before_git() {
    let f = Fixture::new();
    let (tx, rx) = mpsc::channel();
    let reject = |request| {
        assert!(f.service.commit(&f.repo, request, &tx).is_err());
        assert!(rx.try_recv().is_err());
    };
    reject(f.request(CommitMode::New, "empty index"));
    f.write("file", "a");
    f.toggle(&f.status()[0]);
    reject(f.request(CommitMode::New, "  "));
    reject(f.request(CommitMode::Amend, "unborn"));
    let stale = f.request(CommitMode::New, "stale");
    f.write("file", "b");
    f.git(&["add", "file"]);
    reject(stale);
    f.commit(f.request(CommitMode::New, "initial"));
    let previous = f.request(CommitMode::Reword, "on the wrong branch");
    f.git(&["checkout", "-b", "another"]);
    reject(previous);
}

#[cfg(unix)]
#[test]
fn hook_rejection_is_logged_once_and_leaves_index_intact() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    f.write("file", "a");
    f.toggle(&f.status()[0]);
    let dir = f.repo.workdir.join(".git/no-hooks");
    fs::create_dir_all(&dir).unwrap();
    f.write(
        ".git/no-hooks/commit-msg",
        "#!/bin/sh\necho 'rejected: token=secret index.lock File exists' >&2\nexit 1\n",
    );
    fs::set_permissions(dir.join("commit-msg"), fs::Permissions::from_mode(0o755)).unwrap();
    let (tx, rx) = mpsc::channel();
    let err = f
        .service
        .commit(&f.repo, f.request(CommitMode::New, "try"), &tx)
        .unwrap_err();
    assert!(err.to_string().contains("rejected"));
    assert!(!err.to_string().contains("secret"));
    let RepoEvent::CommandExecuted(record) = rx.try_recv().unwrap() else {
        panic!()
    };
    assert_ne!(record.exit_code, Some(0));
    assert!(!record.stderr.contains("secret"));
    assert!(rx.try_recv().is_err());
    assert_eq!(f.status()[0].group, Staged);
    assert!(f.service.snapshot(&f.repo).unwrap().base.head.is_none());
}

#[test]
fn respects_configured_signing_without_unsigned_fallback() {
    let f = Fixture::new();
    f.git(&["config", "commit.gpgSign", "true"]);
    f.git(&["config", "gpg.format", "openpgp"]);
    f.git(&["config", "gpg.openpgp.program", "./missing-test-signer"]);
    f.git(&["config", "gpg.program", "./missing-test-signer"]);
    f.write("file", "a");
    f.toggle(&f.status()[0]);
    let (tx, rx) = mpsc::channel();
    assert!(
        f.service
            .commit(&f.repo, f.request(CommitMode::New, "must sign"), &tx)
            .is_err()
    );
    assert_eq!(rx.try_iter().count(), 1);
    assert!(f.service.snapshot(&f.repo).unwrap().base.head.is_none());
}

use app_core::op::{
    PatchSelection::{self, Hunk, Lines},
    SourceLine::{New, Old},
    StageSelection,
};

impl Fixture {
    fn partial(
        &self,
        scope: Scope,
        selection: PatchSelection,
        context_lines: u32,
    ) -> StageSelection {
        let file = self
            .status()
            .into_iter()
            .find(|f| f.scope() == scope)
            .unwrap();
        let reviewed_patch = self
            .service
            .preview(
                &self.repo,
                &file,
                scope,
                context_lines,
                WhitespaceMode::None,
                false,
            )
            .unwrap()
            .files
            .remove(0)
            .patch;
        StageSelection {
            file,
            scope,
            context_lines,
            reviewed_patch,
            selection,
        }
    }
    fn apply(&self, req: StageSelection) {
        let (tx, rx) = mpsc::channel();
        let result = self.service.stage_selection(&self.repo, req.clone(), &tx);
        assert!(result.is_ok(), "{result:?} for {req:?}");
        let RepoEvent::CommandExecuted(record) = rx.try_recv().unwrap() else {
            panic!()
        };
        assert!(record.command_line.contains("apply --cached"));
        assert_eq!(record.exit_code, Some(0));
        assert!(rx.try_recv().is_err());
    }
    fn base_file(&self, name: &str, content: &str) {
        self.write(name, content);
        self.git(&["add", "--", name]);
        self.git(&["commit", "-m", "base"]);
    }
}

#[test]
fn stage_and_unstage_second_hunk_without_touching_first_or_worktree() {
    let f = Fixture::new();
    let base = "one\n2\n3\n4\n5\n6\n7\n8\n9\nten\n";
    let changed = "ONE\n2\n3\n4\n5\n6\n7\n8\n9\nTEN\n";
    f.base_file("file", base);
    f.write("file", changed);
    f.apply(f.partial(Scope::Unstaged, Hunk(1), 3));
    assert_eq!(f.git(&["show", ":file"]), base.replace("ten", "TEN"));
    f.apply(f.partial(Scope::Staged, Hunk(0), 3));
    assert_eq!(f.git(&["show", ":file"]), base);
    assert_eq!(
        fs::read_to_string(f.repo.workdir.join("file")).unwrap(),
        changed
    );
}

#[test]
fn partial_crlf_first_last_and_no_newline_with_literal_path() {
    let f = Fixture::new();
    let name = "a * 中\t\".txt";
    let base = "first\r\nsecond\r\nlast";
    let changed = "FIRST\r\nsecond\r\nLAST";
    f.base_file(name, base);
    f.write(name, changed);
    let index = || f.git(&["show", &format!(":{name}")]);
    f.apply(f.partial(Scope::Unstaged, Lines(Old(1), New(1)), 3));
    assert_eq!(index(), "FIRST\r\nsecond\r\nlast");
    f.apply(f.partial(Scope::Unstaged, Lines(New(3), Old(3)), 3));
    assert_eq!(index(), changed);
    f.apply(f.partial(Scope::Staged, Lines(Old(3), New(3)), 3));
    assert_eq!(index(), "FIRST\r\nsecond\r\nlast");
    assert_eq!(
        fs::read_to_string(f.repo.workdir.join(name)).unwrap(),
        changed
    );
}

#[test]
fn added_and_deleted_files_support_partial_index_creation_and_removal() {
    let f = Fixture::new();
    f.write("file", "one\ntwo\nthree");
    f.apply(f.partial(Scope::Unstaged, Lines(New(3), New(2)), 3));
    assert_eq!(f.git(&["show", ":file"]), "two\nthree");
    f.apply(f.partial(Scope::Staged, Lines(New(1), New(1)), 3));
    assert_eq!(f.git(&["show", ":file"]), "three");
    f.apply(f.partial(Scope::Staged, Hunk(0), 3));
    assert_eq!(f.status()[0].group, Untracked);
    f.git(&["add", "file"]);
    f.git(&["commit", "-m", "base"]);
    fs::remove_file(f.repo.workdir.join("file")).unwrap();
    f.apply(f.partial(Scope::Unstaged, Lines(Old(2), Old(2)), 3));
    assert_eq!(f.git(&["show", ":file"]), "one\nthree");
    f.apply(f.partial(Scope::Unstaged, Hunk(0), 3));
    assert_eq!(f.git(&["ls-files"]), "");
    f.apply(f.partial(Scope::Staged, Lines(Old(2), Old(2)), 3));
    assert_eq!(f.git(&["show", ":file"]), "two\n");
    assert!(!f.repo.workdir.join("file").exists());
}

#[test]
fn partial_unstage_keeps_rename_and_unstaged_edits() {
    let f = Fixture::new();
    f.base_file("old", "base\ncommon line\nanother common line\nlast\n");
    f.git(&["mv", "old", "new"]);
    f.write("new", "next\ncommon line\nanother common line\nLAST\n");
    f.git(&["add", "new"]);
    f.write("new", "unrelated worktree edits\n");
    assert_eq!(f.status()[0].old_path.as_deref(), Some("old"));
    f.apply(f.partial(Scope::Staged, Lines(Old(1), New(1)), 3));
    assert_eq!(
        f.git(&["show", ":new"]),
        "base\ncommon line\nanother common line\nLAST\n"
    );
    assert_eq!(f.git(&["ls-files"]), "new\n");
    assert_eq!(
        fs::read_to_string(f.repo.workdir.join("new")).unwrap(),
        "unrelated worktree edits\n"
    );
}

#[test]
fn zero_context_insertions_and_deletions_keep_original_offsets() {
    let f = Fixture::new();
    f.base_file("file", "a\nb\nc\nd\n");
    f.write("file", "a\nx\nb\nd\n");
    f.apply(f.partial(Scope::Unstaged, Hunk(0), 0));
    assert_eq!(f.git(&["show", ":file"]), "a\nx\nb\nc\nd\n");
    f.apply(f.partial(Scope::Unstaged, Hunk(0), 0));
    assert_eq!(f.git(&["show", ":file"]), "a\nx\nb\nd\n");
    f.apply(f.partial(Scope::Staged, Hunk(1), 0));
    assert_eq!(f.git(&["show", ":file"]), "a\nx\nb\nc\nd\n");
}

#[test]
fn partial_rejects_context_only_stale_and_combined_previews() {
    let f = Fixture::new();
    f.base_file("file", "original\ncontext\n");
    f.write("file", "change\ncontext\n");
    let (tx, rx) = mpsc::channel();
    let reject = |req| assert!(f.service.stage_selection(&f.repo, req, &tx).is_err());
    reject(f.partial(Scope::Unstaged, Lines(New(2), New(2)), 3));
    reject(f.partial(Scope::Unstaged, Hunk(1), 3));
    let req = f.partial(Scope::Unstaged, Hunk(0), 3);
    reject(StageSelection {
        scope: Scope::All,
        ..req.clone()
    });
    f.write("file", "later change\ncontext\n");
    reject(req);
    assert!(rx.try_recv().is_err());
    assert_eq!(f.git(&["show", ":file"]), "original\ncontext\n");
}

#[test]
fn split_and_unified_selections_have_distinct_replacement_semantics() {
    let f = Fixture::new();
    f.base_file("file", "a\nold\nz\n");
    f.write("file", "a\nnew\nz\n");
    f.apply(f.partial(Scope::Unstaged, Lines(New(1), New(3)), 3));
    assert_eq!(f.git(&["show", ":file"]), "a\nold\nnew\nz\n");
    f.apply(f.partial(Scope::Staged, Hunk(0), 3));
    f.apply(f.partial(
        Scope::Unstaged,
        PatchSelection::UnifiedLines(New(1), New(3)),
        3,
    ));
    assert_eq!(f.git(&["show", ":file"]), "a\nnew\nz\n");
    f.apply(f.partial(
        Scope::Staged,
        PatchSelection::UnifiedLines(New(2), Old(2)),
        3,
    ));
    assert_eq!(f.git(&["show", ":file"]), "a\nold\nz\n");
}

#[test]
fn staged_rename_cannot_be_partially_unstaged_as_a_new_file() {
    let f = Fixture::new();
    f.base_file("old", "base\ncommon line\nanother common line\nlast\n");
    f.git(&["mv", "old", "new"]);
    f.write("new", "different unstaged content\n");
    let file = f
        .status()
        .into_iter()
        .find(|f| f.group == Unstaged)
        .unwrap();
    let reviewed_patch = f.patch(&file, Scope::Staged);
    let (tx, rx) = mpsc::channel();
    let req = StageSelection {
        file,
        scope: Scope::Staged,
        context_lines: 3,
        reviewed_patch,
        selection: Hunk(0),
    };
    assert!(f.service.stage_selection(&f.repo, req, &tx).is_err());
    assert!(rx.try_recv().is_err());
    assert_eq!(f.git(&["ls-files"]), "new\n");
}

#[test]
fn eof_newline_only_change_round_trips_in_both_directions() {
    for (before, after) in [("a\nend", "a\nend\n"), ("a\nend\n", "a\nend")] {
        let f = Fixture::new();
        f.base_file("file", before);
        f.write("file", after);
        let selection = PatchSelection::UnifiedLines(Old(2), New(2));
        f.apply(f.partial(Scope::Unstaged, selection, 3));
        assert_eq!(f.git(&["show", ":file"]), after);
        f.apply(f.partial(Scope::Staged, selection, 3));
        assert_eq!(f.git(&["show", ":file"]), before);
        assert_eq!(
            fs::read_to_string(f.repo.workdir.join("file")).unwrap(),
            after
        );
    }
}

#[cfg(unix)]
#[test]
fn partial_edits_leave_mode_changes_unstaged() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    f.git(&["config", "core.filemode", "true"]);
    f.base_file("file", "old\n");
    f.write("file", "old\nadded\n");
    let path = f.repo.workdir.join("file");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    f.apply(f.partial(Scope::Unstaged, Hunk(0), 3));
    assert_eq!(f.git(&["show", ":file"]), "old\nadded\n");
    assert!(f.git(&["ls-files", "--stage"]).starts_with("100644"));
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o755
    );
}

use app_core::op::DiscardRequest;

impl Fixture {
    fn discard_request(&self, path: &str, selection: Option<PatchSelection>) -> DiscardRequest {
        let snapshot = self.service.snapshot(&self.repo).unwrap();
        let file = snapshot
            .rows
            .into_iter()
            .find(|f| f.path == path && f.scope() == Scope::Unstaged)
            .unwrap();
        let mut preview = self
            .service
            .preview(
                &self.repo,
                &file,
                Scope::Unstaged,
                3,
                WhitespaceMode::None,
                false,
            )
            .unwrap();
        DiscardRequest {
            file,
            base: snapshot.base,
            worktree: preview.worktree.unwrap(),
            context_lines: 3,
            reviewed_patch: preview.files.remove(0).patch,
            selection,
        }
    }
    fn discard(&self, path: &str, selection: Option<PatchSelection>) -> String {
        let req = self.discard_request(path, selection);
        let (tx, rx) = mpsc::channel();
        self.service.discard(&self.repo, req, &tx).unwrap();
        let RepoEvent::CommandExecuted(record) = rx.try_recv().unwrap() else {
            panic!()
        };
        assert_eq!(record.exit_code, Some(0));
        assert!(rx.try_recv().is_err());
        record.command_line
    }
    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.repo.workdir.join(path)).unwrap()
    }
}

#[test]
fn discard_file_restores_index_and_only_the_literal_path() {
    let f = Fixture::new();
    f.base_file("a*.txt", "original\n");
    f.write("a*.txt", "staged\n");
    f.git(&["add", "a*.txt"]);
    f.write("a*.txt", "later\n");
    f.write("abc.txt", "keep\n");
    assert!(f.discard("a*.txt", None).contains("restore --worktree"));
    assert_eq!(f.read("a*.txt"), "staged\n");
    fs::remove_file(f.repo.workdir.join("a*.txt")).unwrap();
    f.discard("a*.txt", None);
    assert_eq!(f.read("a*.txt"), "staged\n");
    assert_eq!(f.git(&["show", ":a*.txt"]), "staged\n");
    assert_eq!(f.read("abc.txt"), "keep\n");
}

#[test]
fn discard_untracked_file_handles_binary_and_literal_names() {
    let f = Fixture::new();
    f.write("-*.data", "data\0byte");
    f.write("-other.data", "keep");
    assert!(f.discard("-*.data", None).contains("clean -f --"));
    assert!(!f.repo.workdir.join("-*.data").exists());
    assert_eq!(f.read("-other.data"), "keep");
}

#[test]
fn discard_lines_and_hunk_only_reverse_reviewed_worktree_edits() {
    let f = Fixture::new();
    f.base_file("file", "base\n");
    let staged = "one\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9\r\nend";
    f.write("file", staged);
    f.git(&["add", "file"]);
    f.write("file", &staged.replace("one", "ONE").replace("end", "END"));
    let cmd = f.discard("file", Some(Hunk(1)));
    assert!(cmd.contains("apply") && !cmd.contains("--cached"));
    assert_eq!(f.read("file"), staged.replace("one", "ONE"));
    f.discard("file", Some(PatchSelection::UnifiedLines(Old(1), New(1))));
    assert_eq!(f.read("file"), staged);
    assert_eq!(f.git(&["show", ":file"]), staged);
    assert_eq!(f.git(&["show", "HEAD:file"]), "base\n");
}

#[test]
fn discard_single_lines_in_untracked_and_deleted_files() {
    let f = Fixture::new();
    f.base_file("file", "a\nb\nc\n");
    fs::remove_file(f.repo.workdir.join("file")).unwrap();
    f.discard("file", Some(Lines(Old(2), Old(2))));
    assert_eq!(f.read("file"), "b\n");
    f.write("new", "a\nb\nc\n");
    f.discard("new", Some(Lines(New(2), New(2))));
    assert_eq!(f.read("new"), "a\nc\n");
    f.discard("new", Some(Hunk(0)));
    assert!(!f.repo.workdir.join("new").exists());
    assert_eq!(f.git(&["show", ":file"]), "a\nb\nc\n");
}

#[test]
fn discard_rejects_stale_file_index_directory_and_branch_before_writing() {
    let f = Fixture::new();
    f.base_file("file", "base\n");
    f.write("file", "edit\n");
    let (tx, rx) = mpsc::channel();
    let reject = |req| assert!(f.service.discard(&f.repo, req, &tx).is_err());
    let req = f.discard_request("file", None);
    f.write("file", "late\n");
    reject(req);
    let req = f.discard_request("file", Some(Hunk(0)));
    f.git(&["checkout", "-b", "other"]);
    reject(req);
    let req = f.discard_request("file", None);
    f.write("file", "index\n");
    f.git(&["add", "file"]);
    f.write("file", "late\n");
    reject(req);
    assert_eq!(f.read("file"), "late\n");
    f.write("loose", "one");
    let req = f.discard_request("loose", None);
    fs::remove_file(f.repo.workdir.join("loose")).unwrap();
    fs::create_dir(f.repo.workdir.join("loose")).unwrap();
    f.write("loose/child", "keep");
    reject(req);
    assert_eq!(f.read("loose/child"), "keep");
    assert!(rx.try_recv().is_err());
}

#[test]
fn undo_preserves_index_worktree_untracked_and_records_reflog() {
    let f = Fixture::new();
    f.base_file("file", "base\n");
    assert!(f.service.snapshot(&f.repo).unwrap().undo.is_none());
    f.write("file", "committed\n");
    f.git(&["commit", "-am", "second"]);
    f.write("file", "staged\n");
    f.git(&["add", "file"]);
    f.write("file", "worktree\n");
    f.write("loose", "keep");
    let target = f.service.snapshot(&f.repo).unwrap().undo.unwrap();
    let (tx, rx) = mpsc::channel();
    f.service.undo_commit(&f.repo, target.clone(), &tx).unwrap();
    let RepoEvent::CommandExecuted(record) = rx.try_recv().unwrap() else {
        panic!()
    };
    assert_eq!(record.exit_code, Some(0));
    assert!(record.command_line.contains("update-ref"));
    assert_eq!(f.git(&["rev-parse", "HEAD"]).trim(), target.parent.to_hex());
    assert_eq!(
        f.git(&["rev-parse", "HEAD@{1}"]).trim(),
        target.head.to_hex()
    );
    assert_eq!(f.git(&["show", ":file"]), "staged\n");
    assert_eq!(f.read("file"), "worktree\n");
    assert_eq!(f.read("loose"), "keep");
    assert!(f.service.undo_commit(&f.repo, target, &tx).is_err());
    assert!(rx.try_recv().is_err());
}

#[test]
fn undo_rejects_detached_merge_stale_branch_and_replaced_parent() {
    let f = Fixture::new();
    f.base_file("file", "one");
    f.write("file", "two");
    f.git(&["commit", "-am", "second"]);
    let target = f.service.snapshot(&f.repo).unwrap().undo.unwrap();
    let (tx, rx) = mpsc::channel();
    let reject = |req| assert!(f.service.undo_commit(&f.repo, req, &tx).is_err());
    let mut wrong = target.clone();
    wrong.parent = target.head;
    reject(wrong);
    f.git(&["checkout", "--detach"]);
    assert!(f.service.snapshot(&f.repo).unwrap().undo.is_none());
    reject(target.clone());
    f.git(&["checkout", "-b", "other"]);
    reject(target.clone());
    f.write("file", "other");
    f.git(&["commit", "-am", "other"]);
    f.git(&["checkout", target.branch.trim_start_matches("refs/heads/")]);
    f.git(&["merge", "--no-ff", "other", "-m", "merge"]);
    assert!(f.service.snapshot(&f.repo).unwrap().undo.is_none());
    reject(target);
    assert!(rx.try_recv().is_err());
}

#[cfg(unix)]
#[test]
fn discard_refuses_a_replaced_symlink_or_parent_directory() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let root = &f.repo.workdir;
    let outside = tempfile::tempdir().unwrap();
    let dest = outside.path().join("file");
    fs::write(&dest, "keep").unwrap();
    fs::create_dir(root.join("nested")).unwrap();
    f.write("nested/file", "keep");
    let req = f.discard_request("nested/file", None);
    let (tx, rx) = mpsc::channel();
    fs::remove_file(root.join("nested/file")).unwrap();
    symlink(&dest, root.join("nested/file")).unwrap();
    assert!(f.service.discard(&f.repo, req.clone(), &tx).is_err());
    fs::remove_file(root.join("nested/file")).unwrap();
    fs::remove_dir(root.join("nested")).unwrap();
    symlink(outside.path(), root.join("nested")).unwrap();
    assert!(f.service.discard(&f.repo, req, &tx).is_err());
    assert_eq!(fs::read_to_string(dest).unwrap(), "keep");
    assert!(rx.try_recv().is_err());
}

#[test]
fn discard_rejects_tampered_patch_staged_row_and_stale_binary() {
    let f = Fixture::new();
    f.base_file("file", "base\n");
    f.write("file", "index\n");
    f.git(&["add", "file"]);
    f.write("file", "working\n");
    let (tx, rx) = mpsc::channel();
    let mut req = f.discard_request("file", Some(Hunk(0)));
    req.reviewed_patch.push_str("different patch");
    assert!(f.service.discard(&f.repo, req.clone(), &tx).is_err());
    req.selection = None;
    req.file = f.status().into_iter().find(|f| f.group == Staged).unwrap();
    assert!(f.service.discard(&f.repo, req, &tx).is_err());
    assert_eq!(f.read("file"), "working\n");
    assert_eq!(f.git(&["show", ":file"]), "index\n");
    f.write("data", "abc\0");
    let binary = f.discard_request("data", None);
    f.write("data", "def\0");
    assert!(f.service.discard(&f.repo, binary, &tx).is_err());
    assert_eq!(f.read("data"), "def\0");
    assert!(rx.try_recv().is_err());
}

#[test]
fn undo_of_clean_commit_returns_its_changes_to_staged_only() {
    let f = Fixture::new();
    f.base_file("file", "first\n");
    f.write("file", "second\n");
    f.git(&["commit", "-am", "second"]);
    let target = f.service.snapshot(&f.repo).unwrap().undo.unwrap();
    let (tx, _) = mpsc::channel();
    f.service.undo_commit(&f.repo, target, &tx).unwrap();
    let rows = f.status();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].group, Staged);
    assert_eq!(f.git(&["show", "HEAD:file"]), "first\n");
    assert_eq!(f.read("file"), "second\n");
}

mod watching {
    use super::*;
    use app_core::event::RepoEvent::*;
    use app_core::port::{RepoWatcher, WatchGuard};
    use git::NotifyWatcher;
    use std::time::{Duration, Instant};

    fn subscribe(repo: &RepoHandle) -> (WatchGuard, mpsc::Receiver<RepoEvent>) {
        let (tx, rx) = mpsc::channel();
        (NotifyWatcher.watch(repo, Arc::new(tx)).unwrap(), rx)
    }

    fn expect(rx: &mpsc::Receiver<RepoEvent>, wanted: RepoEvent) {
        let start = Instant::now();
        let timeout = Duration::from_secs(4);
        loop {
            match rx.recv_timeout(timeout.saturating_sub(start.elapsed())) {
                Ok(WatchFailed(message)) => panic!("watch failed: {message}"),
                Ok(event) if event == wanted => break,
                Ok(_) => continue,
                Err(err) => panic!("waiting for {wanted:?}: {err}"),
            }
        }
    }

    #[test]
    fn external_save_stage_commit_checkout_and_stop() {
        let f = Fixture::new();
        let (guard, rx) = subscribe(&f.repo);
        let path = f.repo.workdir.join("file");
        let temp = path.with_extension("tmp");
        let start = Instant::now();
        fs::write(&temp, "hello").unwrap();
        fs::rename(temp, &path).unwrap();
        expect(&rx, WorktreeChanged);
        let delivered = start.elapsed();
        let snapshot = f.service.snapshot(&f.repo).unwrap();
        let file = snapshot.rows.iter().find(|r| r.path == "file").unwrap();
        let preview = f
            .service
            .preview(
                &f.repo,
                file,
                Scope::Unstaged,
                3,
                WhitespaceMode::None,
                false,
            )
            .unwrap();
        assert!(preview.files[0].patch.contains("+hello"));
        eprintln!(
            "atomic save to RepoEvent: {delivered:?}, through snapshot and diff: {:?}",
            start.elapsed()
        );
        f.git(&["add", "file"]);
        expect(&rx, IndexChanged);
        assert_eq!(f.status()[0].group, Staged);
        f.git(&["commit", "-m", "external"]);
        expect(&rx, RefsChanged);
        assert!(f.status().is_empty());
        f.git(&["switch", "-c", "other"]);
        expect(&rx, HeadChanged);
        drop(guard);
        fs::write(&path, "after close").unwrap();
        while let Ok(event) = rx.recv_timeout(Duration::from_secs(2)) {
            assert_ne!(event, WorktreeChanged);
        }
        assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }

    #[test]
    fn saves_after_the_first_notification_refresh_the_final_contents() {
        let f = Fixture::new();
        f.base_file("file", "original\n");
        let (_guard, rx) = subscribe(&f.repo);
        f.write("file", "first\n");
        expect(&rx, WorktreeChanged);
        for i in 0..20 {
            f.write("file", &format!("update {i}\n"));
        }
        expect(&rx, WorktreeChanged);
        let file = f.status().into_iter().find(|r| r.path == "file").unwrap();
        let preview = f
            .service
            .preview(
                &f.repo,
                &file,
                Scope::Unstaged,
                3,
                WhitespaceMode::None,
                false,
            )
            .unwrap();
        assert!(preview.files[0].patch.contains("+update 19"));
    }

    #[test]
    fn linked_worktree_watches_private_index_and_shared_refs() {
        let f = Fixture::new();
        f.git(&["commit", "--allow-empty", "-m", "base"]);
        let dir = tempfile::tempdir().unwrap();
        let linked = dir.path().join("linked");
        f.git(&["worktree", "add", "-b", "linked", linked.to_str().unwrap()]);
        let handle = SystemGitEnvironment.discover_repo(&linked).unwrap();
        let (_guard, rx) = subscribe(&handle);
        fs::write(linked.join("file"), "abc").unwrap();
        expect(&rx, WorktreeChanged);
        f.git(&["-C", linked.to_str().unwrap(), "add", "file"]);
        expect(&rx, IndexChanged);
        f.git(&["branch", "shared"]);
        expect(&rx, RefsChanged);
        fs::write(f.repo.workdir.join("outside"), "not linked").unwrap();
        f.git(&["add", "outside"]);
        assert_eq!(
            rx.recv_timeout(Duration::from_millis(300)),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
    }
}

#[test]
fn batch_stage_and_reset_are_literal_and_reject_mixed_or_stale_rows() {
    let f = Fixture::new();
    for name in ["a*", "abc", "-file"] {
        f.write(name, "one");
    }
    let files: Vec<_> = f.status().into_iter().filter(|f| f.path != "abc").collect();
    let (tx, rx) = mpsc::channel();
    f.service.toggle_files(&f.repo, files.clone(), &tx).unwrap();
    assert_eq!(rx.try_iter().count(), 1);
    assert_eq!(f.git(&["ls-files"]), "-file\na*\n");
    assert!(f.service.toggle_files(&f.repo, files, &tx).is_err());
    assert!(f.service.toggle_files(&f.repo, f.status(), &tx).is_err());
    assert!(rx.try_recv().is_err());
    f.service
        .toggle_files(
            &f.repo,
            f.status()
                .into_iter()
                .filter(|f| f.group == Staged)
                .collect(),
            &tx,
        )
        .unwrap();
    assert!(f.git(&["ls-files"]).is_empty());
    assert_eq!(rx.try_iter().count(), 1);
}

#[test]
fn mixed_discard_preflights_every_file_and_preserves_index() {
    let f = Fixture::new();
    f.base_file("tracked", "base");
    f.write("tracked", "index");
    f.git(&["add", "tracked"]);
    f.write("tracked", "working");
    f.write("new", "new");
    let (tx, rx) = mpsc::channel();
    let snap = f.service.snapshot(&f.repo).unwrap();
    let files: Vec<_> = snap
        .rows
        .into_iter()
        .filter(Change::is_discardable)
        .collect();
    let review = f.service.review_files(&f.repo, files.clone()).unwrap();
    f.write("new", "updated");
    assert!(
        f.service
            .discard_files(&f.repo, snap.base.clone(), review, &tx)
            .is_err()
    );
    assert!(rx.try_recv().is_err());
    assert_eq!(f.read("tracked"), "working");
    let review = f.service.review_files(&f.repo, files).unwrap();
    f.service
        .discard_files(&f.repo, snap.base, review, &tx)
        .unwrap();
    assert_eq!(rx.try_iter().count(), 2);
    assert_eq!(f.read("tracked"), "index");
    assert_eq!(f.git(&["show", ":tracked"]), "index");
    assert!(!f.repo.workdir.join("new").exists());
}

#[test]
fn ignore_editor_rejects_overwrites_and_tracks_new_rules() {
    let f = Fixture::new();
    let (tx, _) = mpsc::channel();
    f.write("build", "output");
    assert_eq!(f.service.ignore_text(&f.repo).unwrap(), None);
    f.service
        .save_ignore(&f.repo, None, "/build\n".into(), &tx)
        .unwrap();
    assert!(!f.status().iter().any(|f| f.path == "build"));
    let before = f.service.ignore_text(&f.repo).unwrap();
    f.write(".gitignore", "external");
    assert!(
        f.service
            .save_ignore(&f.repo, before, "replaced".into(), &tx)
            .is_err()
    );
    assert_eq!(f.read(".gitignore"), "external");
    #[cfg(unix)]
    {
        fs::remove_file(f.repo.workdir.join(".gitignore")).unwrap();
        std::os::unix::fs::symlink("build", f.repo.workdir.join(".gitignore")).unwrap();
        assert!(f.service.ignore_text(&f.repo).is_err());
        assert!(
            f.service
                .save_ignore(&f.repo, None, "danger".into(), &tx)
                .is_err()
        );
        assert_eq!(f.read("build"), "output");
    }
}

#[test]
fn template_and_recent_messages_keep_descriptions() {
    let f = Fixture::new();
    f.base_file("file", "base");
    f.git(&["commit", "--allow-empty", "-m", "next", "-m", "body"]);
    f.write("template.txt", "Title\r\n\r\nDetail\r\n# comment\r\n");
    f.git(&["config", "commit.template", "template.txt"]);
    assert_eq!(
        f.service.messages(&f.repo, true).unwrap(),
        ["Title\n\nDetail"]
    );
    assert_eq!(
        f.service.messages(&f.repo, false).unwrap(),
        ["next\n\nbody", "base"]
    );
}

#[test]
fn commits_its_own_sources_in_an_isolated_repository() {
    fn copy_sources(root: &std::path::Path, dest: &std::path::Path) {
        fs::create_dir_all(dest).unwrap();
        for entry in fs::read_dir(root).unwrap() {
            let entry = entry.unwrap();
            let target = dest.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_sources(&entry.path(), &target);
            } else if entry.file_type().unwrap().is_file()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "rs" || ext == "toml")
            {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let f = Fixture::new();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    copy_sources(root, &f.repo.workdir.join("crates"));
    let (tx, rx) = mpsc::channel();
    let rows = f.status();
    let count = rows.len();
    assert!(count > 20);
    f.service.toggle_files(&f.repo, rows, &tx).unwrap();
    let base = f.service.snapshot(&f.repo).unwrap().base;
    f.service
        .commit(
            &f.repo,
            CommitRequest {
                base,
                mode: CommitMode::New,
                summary: "Better Git M2 smoke test".into(),
                description: "Isolated source snapshot".into(),
                sign_off: false,
            },
            &tx,
        )
        .unwrap();
    assert!(f.status().is_empty());
    assert_eq!(
        f.git(&["ls-tree", "-r", "--name-only", "HEAD"])
            .lines()
            .count(),
        count
    );
    assert_eq!(
        f.git(&["show", "HEAD:crates/git/src/writer.rs"]),
        include_str!("../src/writer.rs")
    );
    let events = rx.try_iter().collect::<Vec<_>>();
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|e| matches!(e,RepoEvent::CommandExecuted(r) if r.exit_code==Some(0)))
    );
}

#[test]
fn batch_rechecks_after_index_lock_contention() {
    let f = Fixture::new();
    f.write("one", "a");
    f.write("two", "b");
    let files = f.status();
    let lock = f.repo.common_dir.join("index.lock");
    fs::write(&lock, "").unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::scope(|scope| {
        let job = scope.spawn(|| f.service.toggle_files(&f.repo, files, &tx));
        let RepoEvent::CommandExecuted(record) =
            rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap()
        else {
            panic!()
        };
        assert!(record.stderr.contains("index.lock"));
        fs::remove_file(f.repo.workdir.join("two")).unwrap();
        fs::remove_file(lock).unwrap();
        assert!(matches!(
            job.join().unwrap(),
            Err(Error::Unsupported { .. })
        ));
    });
    assert!(f.git(&["ls-files"]).is_empty());
}

#[path = "changes/branches.rs"]
mod branches;
#[path = "changes/sync.rs"]
mod sync;

#[test]
fn search_commits_across_refs_and_literal_paths() {
    use app_core::port::GitReader;
    let f = Fixture::new();
    let find = |s: &str| Git2Reader.search_commits(&f.repo, s);
    assert!(find("").unwrap().is_empty());
    f.write("a [x].txt", "hello");
    f.git(&["add", "."]);
    f.git(&["commit", "-qm", "First", "-m", "A body keyword"]);
    let sha = f.git(&["rev-parse", "HEAD"]);
    f.git(&["switch", "-c", "topic"]);
    f.git(&["commit", "--allow-empty", "-qm", "Next"]);
    assert_eq!(
        find(r#"author:"Better Git" path:"a [x].txt" since:2001-01-01 until:2036-12-31 KEYWORD"#)
            .unwrap()[0]
            .subject,
        "First"
    );
    assert_eq!(find(&sha[..9]).unwrap()[0].subject, "First");
    f.git(&["branch", &sha[..9]]);
    assert_eq!(
        find(&format!("sha:{} KEYWORD", &sha[..9])).unwrap()[0].subject,
        "First"
    );
    assert!(find(&format!("sha:{} Next", &sha[..9])).unwrap().is_empty());
    assert!(find("sha:0000000000000000").unwrap().is_empty());
    assert_eq!(find("Next").unwrap().len(), 1);
    assert!(find("since:2023-02-29").is_err());
    assert!(find("path:a").unwrap().is_empty());
    assert!(find("author:nobody").unwrap().is_empty());
}
#[path = "changes/archaeology.rs"]
mod archaeology;

#[path = "changes/stash.rs"]
mod stash;
