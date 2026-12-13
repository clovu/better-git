//! Domain models shared across services and UI.

pub mod changes;
pub mod command;
pub mod diff;
pub mod history;
pub mod oid;
pub mod prefs;
pub mod repo;

pub use changes::{
    Change, ChangeGroup, ChangesSnapshot, CommitBase, StagedEntry, UndoTarget, WorktreeStamp,
};
pub use command::{CommandCategory, CommandDescriptor, FocusArea, WorkspaceMode};
pub use diff::{
    ChangedFile, DEFAULT_MAX_DIFF_FILE_BYTES, Diff, DiffHunkSummary, DiffSpec, DiffTarget,
    FileChangeKind, FileDiff, FileSpecialHint, RulerMark, RulerMarkKind, WhitespaceMode,
    compute_ruler_marks,
};
pub use history::{
    CachedGraphSnapshot, CommitDetails, CommitParticipant, CommitSummary, GraphFilter,
    GraphScopeMode, Ref, RefKind, RemoteHost, WalkSpec,
};
pub use oid::CommitId;
pub use prefs::{
    AdvancedPreferences, AppearanceMode, AppearancePreferences, DiffLayoutPreference,
    DiffPreferences, DiffScopePreference, GeneralPreferences, GitPreferences, IgnoreWhitespace,
    Preferences, PullStrategy, UiDensity,
};
pub use repo::{CommandUsage, GitVersion, RecentRepo, RepoHandle, RepoUiState, SessionTabsState};
