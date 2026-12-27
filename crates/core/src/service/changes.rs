//! Working tree and index use cases.
use std::sync::Arc;

use crate::Result;
use crate::event::EventSink;
use crate::model::{
    Change, ChangesSnapshot, DEFAULT_MAX_DIFF_FILE_BYTES, Diff, DiffScopePreference, DiffSpec,
    DiffTarget, RepoHandle, UndoTarget, WhitespaceMode,
};
use crate::model::{CommitBase, WorktreeStamp};
use crate::op::{BranchRequest, CommitRequest, DiscardRequest, Operation, StageSelection};
use crate::port::{GitReader, GitWriter};

#[derive(Clone)]
pub struct ChangesService {
    reader: Arc<dyn GitReader>,
    writer: Arc<dyn GitWriter>,
}

impl ChangesService {
    pub fn manage_stash(
        &self,
        repo: &RepoHandle,
        request: crate::op::stash::StashRequest,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer
            .execute(repo, &Operation::ManageStash(request), sink)
    }

    pub fn new(reader: Arc<dyn GitReader>, writer: Arc<dyn GitWriter>) -> Self {
        Self { reader, writer }
    }

    pub fn tracked_files(&self, repo: &RepoHandle) -> Result<Vec<String>> {
        self.reader.tracked_files(repo)
    }
    pub fn refs(&self, repo: &RepoHandle) -> Result<Vec<crate::model::Ref>> {
        self.reader.refs(repo)
    }
    pub fn remotes(&self, repo: &RepoHandle) -> Result<Vec<String>> {
        self.writer.remotes(repo)
    }
    pub fn sync(
        &self,
        repo: &RepoHandle,
        request: &crate::op::sync::Sync,
        transfer: &crate::op::sync::Transfer,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer.sync(repo, request, transfer, sink)
    }
    pub fn create_repo(
        &self,
        request: &crate::op::sync::CreateRepo,
        transfer: &crate::op::sync::Transfer,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer.create(request, transfer, sink)
    }
    pub fn conflict(
        &self,
        repo: &RepoHandle,
        path: &str,
    ) -> Result<crate::op::resolution::ConflictFile> {
        self.reader.conflict(repo, path)
    }
    pub fn integrate(
        &self,
        repo: &RepoHandle,
        request: crate::op::integration::Integration,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer
            .execute(repo, &Operation::Integration(request), sink)
    }
    pub fn progress(&self, repo: &RepoHandle) -> Result<Option<crate::op::integration::Progress>> {
        self.reader.progress(repo)
    }
    pub fn branch(
        &self,
        repo: &RepoHandle,
        request: BranchRequest,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer.execute(repo, &Operation::Branch(request), sink)
    }

    pub fn status(&self, repo: &RepoHandle) -> Result<Vec<Change>> {
        self.reader.status(repo)
    }

    pub fn snapshot(&self, repo: &RepoHandle) -> Result<ChangesSnapshot> {
        self.reader.changes(repo)
    }

    pub fn discard(
        &self,
        repo: &RepoHandle,
        request: DiscardRequest,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer
            .execute(repo, &Operation::Discard(Box::new(request)), sink)
    }

    pub fn undo_commit(
        &self,
        repo: &RepoHandle,
        target: UndoTarget,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer
            .execute(repo, &Operation::UndoCommit(target), sink)
    }

    pub fn commit(
        &self,
        repo: &RepoHandle,
        request: CommitRequest,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer.execute(repo, &Operation::Commit(request), sink)
    }

    pub fn preview_group(
        &self,
        repo: &RepoHandle,
        group: crate::model::ChangeGroup,
        context_lines: u32,
        whitespace: WhitespaceMode,
        force_large_files: bool,
    ) -> Result<Diff> {
        self.reader.diff(
            repo,
            &DiffSpec {
                target: DiffTarget::Group(group),
                context_lines,
                whitespace,
                max_file_bytes: DEFAULT_MAX_DIFF_FILE_BYTES,
                force_large_files,
            },
        )
    }

    pub fn preview(
        &self,
        repo: &RepoHandle,
        file: &Change,
        scope: DiffScopePreference,
        context_lines: u32,
        whitespace: WhitespaceMode,
        force_large_files: bool,
    ) -> Result<Diff> {
        self.reader.diff(
            repo,
            &DiffSpec {
                target: DiffTarget::Changes {
                    scope,
                    path: file.path.clone(),
                    old_path: file.old_path.clone(),
                },
                context_lines,
                whitespace,
                max_file_bytes: DEFAULT_MAX_DIFF_FILE_BYTES,
                force_large_files,
            },
        )
    }

    pub fn stage_selection(
        &self,
        repo: &RepoHandle,
        request: StageSelection,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer
            .execute(repo, &Operation::StageSelection(request), sink)
    }

    pub fn toggle_stage(
        &self,
        repo: &RepoHandle,
        file: Change,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.toggle_files(repo, vec![file], sink)
    }
    pub fn toggle_files(
        &self,
        repo: &RepoHandle,
        files: Vec<Change>,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer
            .execute(repo, &Operation::ToggleStage(files), sink)
    }
    pub fn save_stash(
        &self,
        repo: &RepoHandle,
        request: crate::op::stash::SaveStash,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer
            .execute(repo, &Operation::SaveStash(request), sink)
    }
    pub fn stash_unstaged(
        &self,
        repo: &RepoHandle,
        message: String,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer
            .execute(repo, &Operation::StashUnstaged(message), sink)
    }

    pub fn review_files(
        &self,
        repo: &RepoHandle,
        files: Vec<Change>,
    ) -> Result<Vec<(Change, WorktreeStamp)>> {
        files
            .into_iter()
            .map(|f| self.reader.stamp(repo, &f).map(|s| (f, s)))
            .collect()
    }
    pub fn discard_files(
        &self,
        repo: &RepoHandle,
        base: CommitBase,
        files: Vec<(Change, WorktreeStamp)>,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer
            .execute(repo, &Operation::DiscardFiles(base, files), sink)
    }
    pub fn messages(&self, repo: &RepoHandle, template: bool) -> Result<Vec<String>> {
        self.reader.messages(repo, template)
    }
    pub fn ignore_text(&self, repo: &RepoHandle) -> Result<Option<String>> {
        self.reader.ignore_text(repo)
    }
    pub fn save_ignore(
        &self,
        repo: &RepoHandle,
        original: Option<String>,
        text: String,
        sink: &dyn EventSink,
    ) -> Result<()> {
        self.writer
            .execute(repo, &Operation::SaveIgnore { original, text }, sink)
    }
}
