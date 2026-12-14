//! Per-tab expansion keyed by group and repository-relative path. An empty
//! path denotes the group itself. Closing a parent preserves its children.
use std::collections::{BTreeMap, HashSet};

pub(super) struct Expansion<G>(BTreeMap<G, HashSet<String>>);

impl<G> Default for Expansion<G> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

pub(super) fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(end, _)| &path[..end])
}

impl<G: Ord + Copy> Expansion<G> {
    pub fn is_open(&self, group: G, path: &str) -> bool {
        self.0.get(&group).is_some_and(|paths| paths.contains(path))
    }

    pub fn toggle(&mut self, group: G, path: &str) {
        let paths = self.0.entry(group).or_default();
        if !paths.remove(path) {
            paths.insert(path.to_owned());
        }
    }

    pub fn reveal(&mut self, group: G, path: &str) {
        let paths = self.0.entry(group).or_default();
        paths.insert(String::new());
        paths.extend(ancestors(path).map(str::to_owned));
    }
}
