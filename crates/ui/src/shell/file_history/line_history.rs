//! Drill down without losing the selected version or its file history.
use super::*;
use app_core::op::history::LineRevision;

pub(super) struct Trace {
    line: usize,
    rows: Vec<LineRevision>,
    note: String,
    _task: gpui_kit::Task<()>,
}

impl Timeline {
    pub(super) fn trace_line(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(row) = self.revisions.get(self.selected) else {
            return;
        };
        let at = row.commit.id;
        let path = row.path.clone();
        let history = AppState::global(cx).history_service.clone();
        let repo = self.session.read(cx).handle.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { history.line_history(&repo, at, &path, line) })
                .await;
            let _ = this.update(cx, |view, cx| {
                let Some(trace) = &mut view.trace else { return };
                match result {
                    Ok(rows) if rows.is_empty() => {
                        trace.note = "No edits found for this line.".into()
                    }
                    Ok(rows) => {
                        trace.rows = rows;
                        trace.note.clear();
                    }
                    Err(e) => trace.note = message(e),
                }
                cx.notify();
            });
        });
        self.blame.leave_gutter(cx);
        self.trace = Some(Trace {
            line,
            rows: Vec::new(),
            note: "Tracing edits…".into(),
            _task: task,
        });
        cx.notify();
    }
}

impl Trace {
    pub(super) fn render(
        &self,
        row: &FileRevision,
        theme: &Theme,
        w: &Window,
        cx: &mut Context<Timeline>,
    ) -> impl IntoElement {
        let path = row.path.clone();
        let header = h_flex()
            .gap(px(12.))
            .child(
                button("back-to-file")
                    .label("Back to File")
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.trace = None;
                        cx.notify();
                    })),
            )
            .child(heading(theme).child(format!("Line {}", self.line)))
            .child(
                metadata(theme)
                    .id("traced-path")
                    .flex_1()
                    .truncate()
                    .child(path.clone())
                    .tooltip(move |w, cx| Tooltip::new(path.clone()).build(w, cx)),
            )
            .child(metadata(theme).child(format!("From {}", row.commit.id.short_hex())));
        let height = (w.viewport_size().height - px(235.)).clamp(px(140.), px(500.));
        v_flex().gap(px(10.)).child(header).child(
            v_flex()
                .id("line-edits")
                .max_h(height)
                .overflow_y_scroll()
                .gap(px(12.))
                .when(!self.note.is_empty(), |d| d.child(self.note.clone()))
                .children(self.rows.iter().enumerate().map(|(ix, edit)| {
                    let hit = &edit.commit;
                    let id = hit.id;
                    v_flex()
                        .flex_shrink_0()
                        .gap(px(4.))
                        .child(
                            h_flex()
                                .gap(px(12.))
                                .child(heading(theme).flex_1().child(hit.subject.clone()))
                                .child(
                                    metadata(theme)
                                        .truncate()
                                        .child(format!("{}   {}", hit.author, hit.date)),
                                )
                                .child(
                                    button(("line-commit", ix))
                                        .label(id.short_hex())
                                        .tooltip("Show in History")
                                        .on_click(cx.listener(move |view, _, w, cx| {
                                            view.reveal(id, w, cx)
                                        })),
                                ),
                        )
                        .child(
                            v_flex()
                                .id(("line-patch", ix))
                                .overflow_x_scroll()
                                .rounded(px(4.))
                                .font_family(theme.typography.mono_font_family.clone())
                                .text_size(px(13.))
                                .children(edit.edits.iter().map(|text| {
                                    let bg = if text.starts_with('+') {
                                        theme.colors.diff_add_bg
                                    } else {
                                        theme.colors.diff_del_bg
                                    };
                                    div()
                                        .px(px(8.))
                                        .whitespace_nowrap()
                                        .bg(to_hsla(bg))
                                        .child(text.clone())
                                })),
                        )
                })),
        )
    }
}
