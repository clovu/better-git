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
