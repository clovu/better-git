//! Basic repository handle and detected system Git version (`NFR-REL-03`).

use std::fmt;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RepoHandle {
    pub workdir: PathBuf,
    pub common_dir: PathBuf,
}

/// Parsed semantic version of the host `git` executable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GitVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl GitVersion {
    pub const MINIMUM_RECOMMENDED: Self = Self {
        major: 2,
        minor: 38,
        patch: 0,
    };

    pub fn meets_recommended(self) -> bool {
        self >= Self::MINIMUM_RECOMMENDED
    }
}

impl fmt::Display for GitVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}
