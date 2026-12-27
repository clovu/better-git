use super::*;
use app_core::op::stash::{SaveStash, files_in_scope};

impl Fixture {
    fn save_request(&self, selected: &[&str], untracked: bool) -> SaveStash {
        let snapshot = self.service.snapshot(&self.repo).unwrap();
        let names = selected.iter().map(|p| p.to_string()).collect();
        SaveStash {
            base: snapshot.base,
            files: files_in_scope(
                &snapshot.rows,
                (!selected.is_empty()).then_some(&names),
                untracked,
            ),
            message: "selected files".into(),
        }
    }
    fn save_stash(&self, request: SaveStash) -> app_core::Result<()> {
        self.service
            .save_stash(&self.repo, request, &mpsc::channel().0)
    }
}

#[test]
fn stash_selected_omits_unrelated_index_from_both_parents() {
    let f = Fixture::new();
    f.base_file("[a]", "start\n");
    f.write("[a]", "indexed\n");
    f.write("a", "unrelated\n");
    f.git(&["add", "."]);
    f.write("[a]", "local\n");
    f.write("a", "draft\n");
    f.write("new 文", "untracked");
    f.write("other", "keep");
    f.save_stash(f.save_request(&["[a]", "new 文"], true))
        .unwrap();
    assert_eq!(f.git(&["diff", "--name-only", "HEAD", "stash"]), "[a]\n");
    assert_eq!(f.git(&["diff", "--name-only", "HEAD", "stash^2"]), "[a]\n");
    assert_eq!(f.git(&["show", "stash:[a]"]), "local\n");
    assert_eq!(f.git(&["show", "stash^2:[a]"]), "indexed\n");
    assert_eq!(f.git(&["show", "stash^3:new 文"]), "untracked");
    assert_eq!(f.git(&["show", ":a"]), "unrelated\n");
    assert_eq!(f.read("a"), "draft\n");
    assert_eq!(f.read("[a]"), "start\n");
    assert_eq!(f.read("other"), "keep");
}

#[test]
fn stash_all_handles_rename_and_rejects_stale_index() {
    let f = Fixture::new();
    f.base_file("old", "original\n");
    f.write("extra", "untracked");
    f.git(&["mv", "old", "new"]);
    let req = f.save_request(&[], false);
    f.write("new", "revised\n");
    f.git(&["add", "new"]);
    assert!(f.save_stash(req).is_err());
    assert!(f.git(&["stash", "list"]).is_empty());
    f.save_stash(f.save_request(&[], false)).unwrap();
    assert_eq!(f.read("old"), "original\n");
    assert_eq!(f.git(&["show", "stash:new"]), "revised\n");
    assert_eq!(f.read("extra"), "untracked");
    f.save_stash(f.save_request(&[], true)).unwrap();
    assert_eq!(f.git(&["show", "stash^3:extra"]), "untracked");
    assert!(f.status().is_empty());
}

#[test]
fn stash_staged_deletion_does_not_save_unrelated_work() {
    let f = Fixture::new();
    f.base_file("old", "original\n");
    f.base_file("keep", "before\n");
    f.git(&["rm", "old"]);
    f.write("keep", "edited\n");
    f.write("staged", "unrelated\n");
    f.git(&["add", "staged"]);
    f.save_stash(f.save_request(&["old"], false)).unwrap();
    assert_eq!(f.read("old"), "original\n");
    assert_eq!(f.read("keep"), "edited\n");
    assert_eq!(f.git(&["show", ":staged"]), "unrelated\n");
    assert_eq!(f.git(&["diff", "--name-only", "HEAD", "stash"]), "old\n");
}
