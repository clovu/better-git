//! Flatten branch paths for the virtual list. A folder borrows its path from
//! the first descendant, so rebuilding never copies branch names.
use super::session::{RefSection, SidebarRow};
use super::tree::{Expansion, ancestors};
use grove_core::model::{GraphScopeMode, Ref, RefKind};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct FolderState {
    open: Expansion<RefSection>,
    search_collapsed: HashSet<RefSection>,
    revealed: Option<String>,
}

impl FolderState {
    // A refresh of the same selection must never undo a manual collapse.
    pub fn sync_selection(&mut self, refs: &[Ref], mode: &GraphScopeMode, explicit: bool) -> bool {
        let target = refs.iter().find(|r| match mode {
            GraphScopeMode::Ref(name) => r.full_name == *name,
            _ => r.kind == RefKind::LocalBranch && r.is_head,
        });
        let Some(target) = target else { return false };
        if !explicit && self.revealed.as_ref() == Some(&target.full_name) {
            return false;
        }
        let section = match target.kind {
            RefKind::LocalBranch => RefSection::LocalBranches,
            RefKind::RemoteBranch => RefSection::Remotes,
            RefKind::Tag => RefSection::Tags,
            _ => return false,
        };
        self.open.reveal(section, &target.short_name);
        self.revealed = Some(target.full_name.clone());
        true
    }

    pub fn reset_search(&mut self) {
        self.search_collapsed.clear();
    }

    pub fn section_closed(&self, section: RefSection, searching: bool) -> bool {
        if searching {
            self.search_collapsed.contains(&section)
        } else {
            !self.open.is_open(section, "")
        }
    }

    pub fn toggle_section(&mut self, section: RefSection, searching: bool) {
        if !searching {
            self.open.toggle(section, "");
        } else if !self.search_collapsed.remove(&section) {
            self.search_collapsed.insert(section);
        }
    }

    pub fn toggle(&mut self, section: RefSection, path: &str) {
        self.open.toggle(section, path);
    }

    pub fn append(
        &self,
        section: RefSection,
        refs: &[Ref],
        mut indices: Vec<usize>,
        rows: &mut Vec<SidebarRow>,
    ) {
        indices.sort_unstable_by_key(|&i| refs[i].short_name.as_str());
        let mut previous = "";
        'branch: for index in indices {
            let name = refs[index].short_name.as_str();
            for path in ancestors(name) {
                let end = path.len();
                let prefix = &name[..=end];
                let collapsed = !self.open.is_open(section, path);
                if !previous.starts_with(prefix) {
                    rows.push(SidebarRow::Folder {
                        section,
                        index,
                        end,
                        collapsed,
                    });
                }
                if collapsed {
                    previous = prefix;
                    continue 'branch;
                }
            }
            previous = name;
            rows.push(SidebarRow::Ref {
                index,
                nested: true,
            });
        }
    }
}
