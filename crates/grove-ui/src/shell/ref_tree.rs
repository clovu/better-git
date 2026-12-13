//! Flatten branch paths for the virtual list. A folder borrows its path from
//! the first descendant, so rebuilding never copies branch names.
use super::session::{RefSection, SidebarRow};
use grove_core::model::Ref;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct FolderState(HashMap<RefSection, HashSet<String>>);

impl FolderState {
    pub fn toggle(&mut self, section: RefSection, path: String) {
        let paths = self.0.entry(section).or_default();
        if !paths.remove(&path) {
            paths.insert(path);
        }
    }

    pub fn append(
        &self,
        section: RefSection,
        refs: &[Ref],
        mut indices: Vec<usize>,
        rows: &mut Vec<SidebarRow>,
    ) {
        indices.sort_unstable_by_key(|&i| refs[i].short_name.as_str());
        let folded = self.0.get(&section);
        let mut previous = "";
        'branch: for index in indices {
            let name = refs[index].short_name.as_str();
            for end in name.match_indices('/').map(|(i, _)| i) {
                let prefix = &name[..=end];
                let collapsed = folded.is_some_and(|paths| paths.contains(&name[..end]));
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
