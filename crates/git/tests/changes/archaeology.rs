use super::*;
use app_core::port::GitReader;

#[test]
fn file_history_tracks_literal_names_without_reading_worktree() {
    let f = Fixture::new();
    let old = "[old] name.txt";
    let path = "笔记\tname.txt";
    f.write(old, "alpha\nbeta\n");
    f.git(&["add", "."]);
    f.git(&["commit", "-qm", "Initial"]);
    f.git(&["mv", old, path]);
    f.git(&["commit", "-qm", "Rename"]);
    f.write(path, "local draft");
    let head = || Git2Reader.head_oid(&f.repo).unwrap().unwrap();
    let rows = Git2Reader.file_history(&f.repo, head(), path).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].previous_path.as_deref(), Some(old));
    assert_eq!(rows[1].path, old);
    for r in rows {
        assert_eq!(
            Git2Reader.file_text(&f.repo, r.commit.id, &r.path).unwrap(),
            "alpha\nbeta\n"
        );
    }
    assert!(
        Git2Reader
            .file_history(&f.repo, head(), "missing")
            .unwrap()
            .is_empty()
    );
    f.git(&["rm", "--cached", path]);
    f.git(&["commit", "-qm", "Removed"]);
    assert!(Git2Reader.file_history(&f.repo, head(), path).unwrap()[0].deleted);
    assert_eq!(
        fs::read_to_string(f.repo.workdir.join(path)).unwrap(),
        "local draft"
    );
}

#[test]
fn line_history_follows_moved_lines_at_the_selected_revision() {
    let f = Fixture::new();
    f.write("old", "alpha\nbeta\ngamma\nend\n");
    f.git(&["add", "."]);
    f.git(&["commit", "-qm", "Initial"]);
    let path = "new [x]:文";
    f.git(&["mv", "old", path]);
    f.git(&["commit", "-qm", "Rename"]);
    f.write(path, "extra\nalpha\nbeta\ngamma\nend\n");
    f.git(&["commit", "-qam", "Insert"]);
    let before = Git2Reader.head_oid(&f.repo).unwrap().unwrap();
    f.write(path, "extra\nalpha\nbeta revised\ngamma\nend\n");
    f.git(&["commit", "-qam", "Revise"]);
    let at = Git2Reader.head_oid(&f.repo).unwrap().unwrap();
    assert!(Git2Reader.line_history(&f.repo, at, path, 0).is_err());
    assert!(Git2Reader.line_history(&f.repo, at, path, 50).is_err());
    let rows = Git2Reader.line_history(&f.repo, at, path, 3).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].edits, ["-beta", "+beta revised"]);
    assert_eq!(rows[1].edits, ["+beta"]);
    assert_eq!(
        Git2Reader
            .line_history(&f.repo, before, path, 3)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn blame_follows_renames_and_can_ignore_indentation() {
    use app_core::op::history::BlameSpec;
    let f = Fixture::new();
    f.write("old", "alpha\nbeta\ngamma\nend");
    f.git(&["add", "."]);
    f.git(&["commit", "-qm", "Initial"]);
    let path = "new [x]:文";
    f.git(&["mv", "old", path]);
    f.git(&["commit", "-qm", "Rename"]);
    f.write(path, "alpha\n  beta\ngamma\nend");
    f.git(&["commit", "-qam", "Indent"]);
    let mut spec = BlameSpec {
        at: Git2Reader.head_oid(&f.repo).unwrap().unwrap(),
        path: path.into(),
        ignore_whitespace: false,
    };
    f.write(path, "draft");
    let blocks = Git2Reader.blame(&f.repo, &spec).unwrap();
    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[1].commit.summary, "Indent");
    assert_eq!((blocks[2].first, blocks[2].count), (3, 2));
    spec.ignore_whitespace = true;
    let blocks = Git2Reader.blame(&f.repo, &spec).unwrap();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].commit.summary, "Initial");
    assert_eq!(blocks[0].count, 4);
}
