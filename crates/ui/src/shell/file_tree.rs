//! File-list projection. Rendering and scroll offsets must agree about every
//! header, including empty drop targets and collapsed directories.
use super::session::ChangesState;
use super::tree::{Expansion, ancestors};
use app_core::model::{Change, ChangeGroup, ChangesSnapshot};
use std::collections::BTreeSet;

const GROUPS: [(ChangeGroup, &str); 4] = [
    (ChangeGroup::Conflicted, "changes.conflicted"),
    (ChangeGroup::Staged, "changes.staged"),
    (ChangeGroup::Unstaged, "changes.unstaged"),
    (ChangeGroup::Untracked, "changes.untracked"),
];

pub(super) enum FileRow<'a> {
    Group(ChangeGroup, &'static str, usize),
    Directory(ChangeGroup, &'a str, usize),
    File(usize, usize),
}

#[derive(Default)]
pub(super) struct FileTree {
    flat_closed: BTreeSet<ChangeGroup>,
    open: Option<Expansion<ChangeGroup>>,
}

impl FileTree {
    pub fn is_tree(&self) -> bool {
        self.open.is_some()
    }

    pub fn expanded(&self, group: ChangeGroup, path: &str) -> bool {
        match &self.open {
            Some(open) => open.is_open(group, path),
            None => !self.flat_closed.contains(&group),
        }
    }

    pub fn visible(&self, file: &Change) -> bool {
        self.expanded(file.group, "")
            && (!self.is_tree() || ancestors(&file.path).all(|dir| self.expanded(file.group, dir)))
    }

    pub fn reveal(&mut self, file: &Change) {
        if let Some(open) = &mut self.open {
            open.reveal(file.group, &file.path);
        } else {
            self.flat_closed.remove(&file.group);
        }
    }

    fn toggle_mode(&mut self, selected: Option<&Change>) {
        if self.open.take().is_none() {
            let mut open = Expansion::default();
            // Do not hide newly reported conflicts behind a closed group.
            open.reveal(ChangeGroup::Conflicted, "");
            self.open = Some(open);
        }
        if let Some(file) = selected {
            self.reveal(file);
        }
    }

    pub fn toggle(&mut self, group: ChangeGroup, path: &str) {
        if let Some(open) = &mut self.open {
            open.toggle(group, path);
        } else if !self.flat_closed.remove(&group) {
            self.flat_closed.insert(group);
        }
    }

    // Snapshot rows are sorted by (group, path). Adjacent paths share a
    // prefix, so a directory needs a row only for its first descendant.
    fn project<'a>(&self, files: &'a [Change]) -> Vec<FileRow<'a>> {
        let mut rows = Vec::new();
        let mut start = 0;
        for (group, key) in GROUPS {
            let count = files[start..].partition_point(|f| f.group == group);
            let range = start..start + count;
            start += count;
            if count == 0 && !matches!(group, ChangeGroup::Staged | ChangeGroup::Unstaged) {
                continue;
            }
            rows.push(FileRow::Group(group, key, count));
            if !self.expanded(group, "") {
                continue;
            }
            let mut previous = "";
            'file: for ix in range {
                let path = files[ix].path.as_str();
                let mut depth = 0;
                if self.is_tree() {
                    for dir in ancestors(path) {
                        if !previous.starts_with(&path[..=dir.len()]) {
                            rows.push(FileRow::Directory(group, dir, depth));
                        }
                        if !self.expanded(group, dir) {
                            previous = path;
                            continue 'file;
                        }
                        depth += 1;
                    }
                    previous = path;
                }
                rows.push(FileRow::File(ix, depth));
            }
        }
        rows
    }
}

impl ChangesState {
    pub(super) fn file_rows(&self) -> Vec<FileRow<'_>> {
        self.tree.project(self.rows())
    }

    pub(super) fn scroll_to_selection(&self) {
        if let Some(ix) = self.selected
            && let Some(offset) = self
                .file_rows()
                .iter()
                .position(|row| matches!(row, FileRow::File(i, _) if *i == ix))
        {
            self.scroll.scroll_to_item(offset);
        }
    }

    pub(super) fn toggle_tree_mode(&mut self) {
        let selected = self
            .selected
            .and_then(|i| self.snapshot.as_ref()?.rows.get(i));
        self.tree.toggle_mode(selected);
        self.scroll_to_selection();
    }

    /// Return whether the existing preview can stay in place. Track the row by
    /// group and path, following the path alone only when it moves groups.
    pub(super) fn apply_snapshot(&mut self, snapshot: ChangesSnapshot) -> bool {
        let rows = &snapshot.rows;
        // A stash conflict can be resolved here or by a different Git client.
        // Retire its recovery instructions when the final conflict disappears.
        let conflict = |row: &Change| row.group == ChangeGroup::Conflicted;
        if self.rows().iter().any(conflict) && !rows.iter().any(conflict) {
            self.write_error = None;
        }
        if std::mem::take(&mut self.reveal_conflict)
            && let Some(ix) = rows
                .iter()
                .position(|row| row.group == ChangeGroup::Conflicted)
        {
            self.tree.reveal(&rows[ix]);
            self.preview_group = None;
            self.force_large = false;
            self.scope = rows[ix].scope();
            self.snapshot = Some(snapshot);
            self.selected = Some(ix);
            self.anchor = Some(ix);
            self.marks.clear();
            self.scroll_to_selection();
            return false;
        }
        if let Some(group) = self.preview_group {
            if rows.iter().any(|file| file.group == group) {
                self.snapshot = Some(snapshot);
                return true;
            }
            self.preview_group = None;
            self.force_large = false;
        }
        let old = self
            .selected
            .and_then(|ix| self.snapshot.as_ref()?.rows.get(ix));
        let restored = old.and_then(|file| reselect(rows, file));
        if let Some(ix) = restored
            && old.is_some_and(|file| file.group != rows[ix].group)
        {
            self.tree.reveal(&rows[ix]);
        } else if self.tree.is_tree()
            && self.rows().is_empty()
            && let Some(first) = rows.first()
        {
            self.tree.reveal(first);
        }
        let next = restored
            .filter(|&ix| self.tree.visible(&rows[ix]))
            .or_else(|| rows.iter().position(|row| self.tree.visible(row)));
        let same = old.is_some() && old == next.and_then(|ix| rows.get(ix));
        if !same {
            self.scope = next.map(|ix| rows[ix].scope()).unwrap_or_default();
            self.force_large = false;
        }
        // Keep a batch selection only if every member still matches.
        self.marks = if same {
            self.marks
                .iter()
                .map(|&ix| {
                    let file = self.rows().get(ix)?;
                    rows.iter().position(|r| r == file)
                })
                .collect::<Option<BTreeSet<_>>>()
                .unwrap_or_default()
        } else {
            BTreeSet::new()
        };
        self.anchor = next;
        self.snapshot = Some(snapshot);
        self.selected = next;
        same
    }

    /// Hidden rows must never be targets of stage, discard or range selection.
    pub(super) fn reconcile_selection(&mut self) -> bool {
        if self.preview_group.is_some() {
            return false;
        }
        let visible = |ix: &usize| {
            self.snapshot
                .as_ref()
                .and_then(|s| s.rows.get(*ix))
                .is_some_and(|r| self.tree.visible(r))
        };
        self.marks.retain(visible);
        self.anchor = self.anchor.filter(visible);
        if self.selected.as_ref().is_some_and(visible) {
            return false;
        }
        let next = self
            .marks
            .first()
            .copied()
            .or_else(|| self.visible_indices().next());
        if next == self.selected {
            return false;
        }
        self.selected = next;
        self.anchor = next;
        self.scope = next.map(|ix| self.rows()[ix].scope()).unwrap_or_default();
        self.force_large = false;
        true
    }
}

fn reselect(rows: &[Change], old: &Change) -> Option<usize> {
    rows.iter()
        .position(|r| r.path == old.path && r.group == old.group)
        .or_else(|| rows.iter().position(|r| r.path == old.path))
}
