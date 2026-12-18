//! Per-repository tab session state and background task handles (`FR-REPO-03`, `FR-HIST-01..04, 10`).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::component::diff::{DiffFile, DiffMode, DiffState};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Entity, Pixels, ScrollHandle, Size, Subscription, Task, Window, px,
    size,
};
use grove_core::CancellationToken;
use grove_core::event::CommandRecord;
use grove_core::graph::GraphRow;
use grove_core::model::{
    Change, ChangesSnapshot, CommitDetails, CommitId, CommitSummary, Diff, DiffLayoutPreference,
    DiffScopePreference, GraphFilter, GraphScopeMode, IgnoreWhitespace, RecentRepo, Ref, RefKind,
    RepoHandle, RepoUiState, WhitespaceMode,
};

use crate::util::fuzzy::fuzzy_filter;

/// Collapsible sections in the History sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RefSection {
    LocalBranches,
    Remotes,
    Tags,
}

impl RefSection {
    pub(super) fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::LocalBranches => ("local", "sidebar.section.local_branches"),
            Self::Remotes => ("remote", "sidebar.section.remotes"),
            Self::Tags => ("tags", "sidebar.section.tags"),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum SidebarRow {
    All,
    Current,
    Header(RefSection, usize),
    Empty,
    Folder {
        section: RefSection,
        index: usize,
        end: usize,
        collapsed: bool,
    },
    Ref {
        index: usize,
        nested: bool,
    },
}

/// One rendered entry in the Commit Graph virtual list.
#[derive(Debug, Clone)]
pub struct CommitListEntry {
    pub commit: CommitSummary,
    pub graph: GraphRow,
}

type RowSizeCache = (usize, u32, Rc<Vec<Size<Pixels>>>);

/// Active state for an open repository tab.
pub struct RepoTabSession {
    pub(super) watch: super::watch::WatchState,
    pub changes: ChangesState,
    pub failures_only: bool,
    pub collapsed_commands: HashSet<usize>,
    pub git_output: VecDeque<CommandRecord>,
    pub record: RecentRepo,
    pub handle: RepoHandle,
    pub ui_state: RepoUiState,
    pub(super) transfer: Option<grove_core::op::sync::Transfer>,
    pub progress: Option<grove_core::op::integration::Progress>,
    pub head_oid: Option<CommitId>,
    pub refs: Vec<Ref>,
    pub remote_host: grove_core::model::RemoteHost,
    pub refs_by_oid: HashMap<CommitId, Vec<Ref>>,
    pub(super) folders: super::ref_tree::FolderState,
    pub filter: GraphFilter,
    pub ref_filter_query: String,
    pub ref_filter_input: Entity<InputState>,
    pub sidebar_cursor_ix: usize,
    pub(super) sidebar_rows: Vec<SidebarRow>,
    pub(super) sidebar_nav: Vec<usize>,
    pub(super) sidebar_scroll: gpui_kit::UniformListScrollHandle,
    pub entries: Vec<CommitListEntry>,
    pub oid_to_index: HashMap<CommitId, usize>,
    row_sizes_cache: RefCell<RowSizeCache>,
    pub graph_scroll: VirtualListScrollHandle,
    pub loading_history: bool,
    pub updating_snapshot: bool,
    pub history_error: Option<String>,
    pub(super) marked_commits: HashSet<CommitId>,
    pub selected_commit_ix: Option<usize>,
    pub selected_commit_id: Option<CommitId>,
    pub selected_parent_ix: usize,
    pub commit_details: Option<Rc<CommitDetails>>,
    pub(super) inspector_scroll: gpui_kit::ListState,
    pub(super) file_totals: (u32, u32),
    pub loading_details: bool,
    /// `None` displays all changed files in the commit; `Some(path)` scopes to one file.
    pub selected_file_path: Option<String>,
    pub current_diff: Option<Diff>,
    pub loading_diff: bool,
    pub force_large_diff: bool,
    pub whitespace_mode: WhitespaceMode,
    pub diff_state: Entity<DiffState>,
    pub history_cancel: CancellationToken,
    pub history_task: Option<Task<()>>,
    pub details_task: Option<Task<()>>,
    pub diff_task: Option<Task<()>>,
    _input_sub: Subscription,
}

pub struct ChangesState {
    pub snapshot: Option<ChangesSnapshot>,
    pub(super) composer: super::composer::Composer,
    pub(super) reveal_conflict: bool,
    pub preview_group: Option<grove_core::model::ChangeGroup>,
    pub selected: Option<usize>,
    pub marks: std::collections::BTreeSet<usize>,
    pub anchor: Option<usize>,
    pub(super) tree: super::file_tree::FileTree,
    pub scroll: ScrollHandle,
    pub status_task: Option<Task<()>>,
    pub status_error: Option<String>,
    pub writing: bool,
    pub write_error: Option<String>,
    pub scope: DiffScopePreference,
    pub whitespace: WhitespaceMode,
    pub diff: Option<Diff>,
    pub diff_state: Entity<DiffState>,
    pub diff_task: Option<Task<()>>,
    pub diff_error: Option<String>,
    pub force_large: bool,
    pub hunk: usize,
    pub context_lines: u32,
}

impl ChangesState {
    /// Scope switches do not change the selected file row. Use the metadata
    /// from the compared side, especially the source of a staged rename.
    pub(super) fn preview_file(&self) -> Option<&Change> {
        if self.preview_group.is_some() {
            return None;
        }
        let selected = self.rows().get(self.selected?)?;
        let scope = match self.scope {
            DiffScopePreference::All => DiffScopePreference::Staged,
            scope => scope,
        };
        Some(
            self.rows()
                .iter()
                .find(|f| f.path == selected.path && f.scope() == scope)
                .unwrap_or(selected),
        )
    }

    pub(super) fn visible_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows()
            .iter()
            .enumerate()
            .filter(|(_, r)| self.tree.visible(r))
            .map(|(ix, _)| ix)
    }
    pub fn selection(&self) -> Vec<Change> {
        if self.marks.is_empty() {
            return self
                .selected
                .and_then(|ix| self.rows().get(ix))
                .cloned()
                .into_iter()
                .collect();
        }
        self.marks
            .iter()
            .filter_map(|&ix| self.rows().get(ix).cloned())
            .collect()
    }
    pub fn rows(&self) -> &[Change] {
        self.snapshot.as_ref().map_or(&[], |s| &s.rows)
    }
}

impl RepoTabSession {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        record: RecentRepo,
        handle: RepoHandle,
        ui_state: RepoUiState,
        default_view_mode: DiffLayoutPreference,
        default_whitespace: IgnoreWhitespace,
        context_lines: u32,
        filter_placeholder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let ref_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(filter_placeholder));

        let input_sub = cx.subscribe(&ref_filter_input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let next = input.read(cx).value().trim().to_string();
                if this.ref_filter_query != next {
                    this.folders.reset_search();
                    this.ref_filter_query = next;
                    this.sidebar_cursor_ix = 0;
                    this.rebuild_sidebar();
                    if this.ref_filter_query.is_empty() {
                        this.scroll_to_scope();
                    } else {
                        this.sidebar_scroll
                            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
                    }
                    cx.notify();
                }
            }
        });

        let kit_diff_mode = match default_view_mode {
            DiffLayoutPreference::SideBySide => DiffMode::Split,
            DiffLayoutPreference::Unified => DiffMode::Unified,
        };
        let ctx_lines = usize::try_from(context_lines).unwrap_or(3);
        let create_diff_state = |cx: &mut Context<DiffState>| {
            let mut state = DiffState::new(std::iter::empty::<DiffFile>(), cx);
            state.set_mode(kit_diff_mode, cx);
            state.set_context_lines(Some(ctx_lines), cx);
            state
        };
        let diff_state = cx.new(create_diff_state);
        let changes_diff_state = cx.new(create_diff_state);

        let initial_mode = match ui_state.selected_ref.as_deref() {
            Some("current") => GraphScopeMode::CurrentBranch,
            Some(r) if r.starts_with("refs/") => GraphScopeMode::Ref(r.to_string()),
            _ => GraphScopeMode::AllBranches,
        };
        let initial_commit = ui_state
            .selected_commit
            .as_deref()
            .and_then(|hex| hex.parse::<CommitId>().ok());

        let mut session = Self {
            watch: Default::default(),
            changes: ChangesState {
                snapshot: None,
                composer: super::composer::Composer::new(window, cx),
                reveal_conflict: false,
                preview_group: None,
                selected: None,
                marks: Default::default(),
                anchor: None,
                tree: Default::default(),
                scroll: ScrollHandle::new(),
                status_task: None,
                status_error: None,
                writing: false,
                write_error: None,
                scope: DiffScopePreference::All,
                whitespace: default_whitespace.into(),
                diff: None,
                diff_state: changes_diff_state,
                diff_task: None,
                diff_error: None,
                force_large: false,
                hunk: 0,
                context_lines,
            },
            failures_only: false,
            collapsed_commands: Default::default(),
            git_output: VecDeque::new(),
            record,
            handle,
            ui_state,
            transfer: None,
            progress: None,
            head_oid: None,
            refs: Vec::new(),
            remote_host: Default::default(),
            refs_by_oid: HashMap::new(),
            folders: Default::default(),
            filter: GraphFilter {
                mode: initial_mode,
                hide_remotes: false,
                first_parent: false,
            },
            ref_filter_query: String::new(),
            ref_filter_input,
            sidebar_cursor_ix: 0,
            sidebar_rows: Vec::new(),
            sidebar_nav: Vec::new(),
            sidebar_scroll: gpui_kit::UniformListScrollHandle::new(),
            entries: Vec::new(),
            oid_to_index: HashMap::new(),
            row_sizes_cache: RefCell::new((0, 0, Rc::new(Vec::new()))),
            graph_scroll: VirtualListScrollHandle::new(),
            loading_history: true,
            updating_snapshot: false,
            history_error: None,
            marked_commits: Default::default(),
            selected_commit_ix: None,
            selected_commit_id: initial_commit,
            selected_parent_ix: 0,
            commit_details: None,
            inspector_scroll: gpui_kit::ListState::new(0, gpui_kit::ListAlignment::Top, px(24.)),
            file_totals: (0, 0),
            loading_details: false,
            selected_file_path: None,
            current_diff: None,
            loading_diff: false,
            force_large_diff: false,
            whitespace_mode: WhitespaceMode::from(default_whitespace),
            diff_state,
            history_cancel: CancellationToken::new(),
            history_task: None,
            details_task: None,
            diff_task: None,
            _input_sub: input_sub,
        };
        session.rebuild_sidebar();
        session
    }

    /// Return cached item sizes for `v_virtual_list`, rebuilding only when row count or density changes.
    pub fn item_sizes(&self, row_height: f32) -> Rc<Vec<Size<Pixels>>> {
        let count = self.entries.len();
        let bits = row_height.to_bits();
        let mut cache = self.row_sizes_cache.borrow_mut();
        if cache.0 != count || cache.1 != bits {
            let item_size = size(px(0.0), px(row_height));
            let sizes = Rc::new(vec![item_size; count]);
            *cache = (count, bits, sizes);
        }
        cache.2.clone()
    }

    pub fn rebuild_ref_map(&mut self) {
        self.sync_sidebar_selection(false);
        self.refs_by_oid.clear();
        for r in &self.refs {
            self.refs_by_oid
                .entry(r.target)
                .or_default()
                .push(r.clone());
        }
    }

    pub(super) fn sync_sidebar_selection(&mut self, explicit: bool) {
        let revealed = self
            .folders
            .sync_selection(&self.refs, &self.filter.mode, explicit);
        self.rebuild_sidebar();
        if (revealed || explicit) && self.ref_filter_query.is_empty() {
            self.scroll_to_scope();
        }
    }

    fn scroll_to_scope(&mut self) {
        let target = self
            .sidebar_nav
            .iter()
            .position(|&ix| match (&self.filter.mode, self.sidebar_rows[ix]) {
                (GraphScopeMode::Ref(name), SidebarRow::Ref { index, .. }) => {
                    self.refs[index].full_name == *name
                }
                (GraphScopeMode::CurrentBranch, SidebarRow::Current)
                | (GraphScopeMode::AllBranches, SidebarRow::All) => true,
                _ => false,
            })
            .unwrap_or(0);
        self.sidebar_cursor_ix = target;
        self.sidebar_scroll
            .scroll_to_item(self.sidebar_nav[target], gpui_kit::ScrollStrategy::Nearest);
    }

    /// Cache row indices, not copies of refs. Headers and empty states scroll
    /// alongside branches, but never participate in keyboard selection.
    pub(super) fn rebuild_sidebar(&mut self) {
        let mut groups = [Vec::new(), Vec::new(), Vec::new()];
        let matched_indices: Option<HashSet<usize>> = if self.ref_filter_query.is_empty() {
            None
        } else {
            let hits = fuzzy_filter(&self.ref_filter_query, &self.refs, |r| {
                format!("{} {}", r.short_name, r.full_name)
            });
            Some(hits.into_iter().map(|m| m.index).collect())
        };

        for (ix, r) in self.refs.iter().enumerate() {
            if let Some(allowed) = &matched_indices
                && !allowed.contains(&ix)
            {
                continue;
            }
            match r.kind {
                RefKind::LocalBranch => groups[0].push(ix),
                RefKind::RemoteBranch => groups[1].push(ix),
                RefKind::Tag => groups[2].push(ix),
                RefKind::Head | RefKind::Other => {}
            }
        }
        self.sidebar_rows.clear();
        self.sidebar_rows
            .extend([SidebarRow::All, SidebarRow::Current]);
        self.sidebar_nav.clear();
        self.sidebar_nav.extend([0, 1]);
        for (section, indices) in [
            RefSection::LocalBranches,
            RefSection::Remotes,
            RefSection::Tags,
        ]
        .into_iter()
        .zip(groups)
        {
            self.sidebar_rows
                .push(SidebarRow::Header(section, indices.len()));
            if self
                .folders
                .section_closed(section, matched_indices.is_some())
            {
                continue;
            }
            if indices.is_empty() && !self.ref_filter_query.is_empty() {
                self.sidebar_rows.push(SidebarRow::Empty);
            }
            let start = self.sidebar_rows.len();
            if section == RefSection::Tags || matched_indices.is_some() {
                self.sidebar_rows
                    .extend(indices.into_iter().map(|index| SidebarRow::Ref {
                        index,
                        nested: false,
                    }));
            } else {
                self.folders
                    .append(section, &self.refs, indices, &mut self.sidebar_rows);
            }
            self.sidebar_nav.extend(
                (start..self.sidebar_rows.len())
                    .filter(|&i| matches!(self.sidebar_rows[i], SidebarRow::Ref { .. })),
            );
        }
        self.sidebar_cursor_ix = self.sidebar_cursor_ix.min(self.sidebar_nav.len() - 1);
    }

    pub(super) fn sidebar_scope(&self) -> GraphScopeMode {
        match self.sidebar_rows[self.sidebar_nav[self.sidebar_cursor_ix]] {
            SidebarRow::All => GraphScopeMode::AllBranches,
            SidebarRow::Current => GraphScopeMode::CurrentBranch,
            SidebarRow::Ref { index, .. } => {
                GraphScopeMode::Ref(self.refs[index].full_name.clone())
            }
            _ => unreachable!("sidebar navigation only includes selectable rows"),
        }
    }

    pub fn sync_ui_state_fields(&mut self) {
        self.ui_state.selected_ref = Some(match &self.filter.mode {
            GraphScopeMode::AllBranches => "all".to_string(),
            GraphScopeMode::CurrentBranch => "current".to_string(),
            GraphScopeMode::Ref(full) => full.clone(),
        });
        self.ui_state.selected_commit = self.selected_commit_id.map(|id| id.to_hex());
    }

    /// A rebase also detaches HEAD, but its destination is owned by the sequencer.
    pub(super) fn detached_tip(&self) -> Option<CommitId> {
        if self.progress.is_some() {
            return None;
        }
        self.refs
            .iter()
            .find(|r| r.kind == RefKind::Head && r.is_head)
            .map(|r| r.target)
    }

    pub fn current_branch_label(&self) -> String {
        if let Some(head_branch) = self
            .refs
            .iter()
            .find(|r| r.is_head && r.kind == RefKind::LocalBranch)
        {
            let mut label = head_branch.short_name.clone();
            match (head_branch.ahead, head_branch.behind) {
                (Some(a), Some(b)) if a > 0 || b > 0 => {
                    if a > 0 {
                        label.push_str(&format!(" ↑{a}"));
                    }
                    if b > 0 {
                        label.push_str(&format!(" ↓{b}"));
                    }
                }
                _ => {}
            }
            return label;
        }
        if let Some(oid) = self.detached_tip() {
            return format!("Detached HEAD ({})", oid.short_hex());
        }
        if let Some(oid) = self.head_oid {
            return format!("HEAD ({})", oid.short_hex());
        }
        "unborn HEAD".to_string()
    }

    pub(super) fn set_commit_details(&mut self, details: CommitDetails) {
        self.file_totals = details
            .files
            .iter()
            .fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
        // One variable-height summary item, then one item per changed file.
        self.inspector_scroll.reset(1 + details.files.len());
        self.commit_details = Some(Rc::new(details));
    }

    pub fn sync_diff_files(&mut self, cx: &mut Context<Self>) {
        let mut parsed_files = Vec::new();
        if let Some(diff) = &self.current_diff {
            for file_diff in &diff.files {
                if let Some(target_path) = &self.selected_file_path
                    && &file_diff.file.path != target_path
                {
                    continue;
                }
                if file_diff.hint.is_none()
                    && !file_diff.patch.trim().is_empty()
                    && let Ok(mut parsed) = DiffFile::parse(&file_diff.patch)
                {
                    parsed_files.append(&mut parsed);
                }
            }
        }
        self.diff_state.update(cx, |state, cx| {
            state.set_files(parsed_files, cx);
        });
    }
}
