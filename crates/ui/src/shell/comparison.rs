//! An independent preview: neither endpoint has to be HEAD or a parent.
use super::*;
use gpui_kit::component::{WindowExt as _, diff::Diff};

struct ComparisonView {
    session: Entity<RepoTabSession>,
    left: CommitId,
    right: CommitId,
    state: Entity<DiffState>,
    summary: String,
    note: String,
    preview_rows: usize,
    task: Option<gpui_kit::Task<()>>,
}

impl ComparisonView {
    fn load(&mut self, cx: &mut Context<Self>) {
        let service = AppState::global(cx).history_service.clone();
        let repo = self.session.read(cx).handle.clone();
        let mut spec = DiffSpec::for_commit_file(self.right, Some(self.left), None);
        spec.context_lines = AppState::global(cx).prefs.diff.context_lines.into();
        self.summary = "Comparing…".into();
        self.note.clear();
        self.preview_rows = 0;
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let data = service.diff(&repo, &spec)?;
                    let summary = format!(
                        "{} {}   +{}   −{}",
                        data.files.len(),
                        if data.files.len() == 1 {
                            "file"
                        } else {
                            "files"
                        },
                        data.total_additions,
                        data.total_deletions
                    );
                    let mut files = Vec::new();
                    let mut omitted = Vec::new();
                    let mut rows = 0;
                    for file in data.files {
                        match gpui_kit::component::diff::DiffFile::parse(&file.patch) {
                            Ok(parsed) if !parsed.is_empty() => {
                                rows += file.patch.lines().count();
                                files.extend(parsed);
                            }
                            _ => omitted.push(file.file.path),
                        }
                    }
                    let note = if !omitted.is_empty() {
                        format!("No text preview: {}", omitted.join(", "))
                    } else if files.is_empty() {
                        "These commits have identical file contents.".into()
                    } else {
                        String::new()
                    };
                    Ok::<_, app_core::Error>((summary, note, files, rows))
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok((summary, note, files, rows)) => {
                        view.summary = summary;
                        view.note = note;
                        view.preview_rows = rows;
                        view.state
                            .update(cx, |state, cx| state.set_files(files, cx));
                    }
                    Err(e) => view.summary = e.to_string(),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
impl Render for ComparisonView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.state.read(cx).mode();
        let height = px((self.preview_rows as f32 * 17.).clamp(120., 480.))
            .min((w.viewport_size().height - px(240.)).max(px(100.)));
        v_flex()
            .gap(px(10.))
            .child(
                h_flex()
                    .gap(px(10.))
                    .child(format!(
                        "{} → {}",
                        self.left.short_hex(),
                        self.right.short_hex()
                    ))
                    .child(
                        button("swap-comparison")
                            .label("Swap")
                            .on_click(cx.listener(|view, _, _, cx| {
                                std::mem::swap(&mut view.left, &mut view.right);
                                view.load(cx);
                            })),
                    )
                    .child(div().flex_1().child(self.summary.clone()))
                    .when(self.preview_rows > 0, |v| {
                        v.child(
                            button("comparison-layout")
                                .label(if mode == DiffMode::Split {
                                    "Unified"
                                } else {
                                    "Split"
                                })
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.state.update(cx, |state, cx| {
                                        state.set_mode(
                                            if mode == DiffMode::Split {
                                                DiffMode::Unified
                                            } else {
                                                DiffMode::Split
                                            },
                                            cx,
                                        )
                                    });
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .when(!self.note.is_empty(), |v| {
                v.child(
                    div()
                        .max_h(px(85.))
                        .id("omitted-paths")
                        .overflow_y_scroll()
                        .child(self.note.clone()),
                )
            })
            .when(self.preview_rows > 0, |v| {
                v.child(
                    div()
                        .w_full()
                        .h(height)
                        .child(Diff::new(&self.state).size_full()),
                )
            })
    }
}

pub(super) fn open(
    session: Entity<RepoTabSession>,
    left: CommitId,
    right: CommitId,
    w: &mut Window,
    cx: &mut App,
) {
    let mode = session.read(cx).diff_state.read(cx).mode();
    let state = cx.new(|cx| {
        let mut state = DiffState::new(Vec::new(), cx);
        state.set_mode(mode, cx);
        state
    });
    let view = cx.new(|cx| {
        let mut view = ComparisonView {
            session,
            left,
            right,
            state,
            summary: String::new(),
            note: String::new(),
            preview_rows: 0,
            task: None,
        };
        view.load(cx);
        view
    });
    w.open_dialog(cx, move |d, w, _| {
        d.title("Compare commits")
            .w((w.viewport_size().width - px(48.)).min(px(960.)))
            .child(view.clone())
    });
}
