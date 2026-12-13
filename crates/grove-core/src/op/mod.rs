//! Git operations represented as values (`docs/02-architecture.md` §4.1).

/// Declarative description of a mutating Git operation.
///
/// Variants are expanded across M2–M6; keeping operations as data allows
/// logging, dry-run argument testing, and future undo tracking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    Commit { message: String, amend: bool },
    Fetch { remote: Option<String>, prune: bool },
}
