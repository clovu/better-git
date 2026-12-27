//! The gutter and source share one virtual list, so attribution cannot drift
//! out of alignment when scrolling, resizing or changing revisions.
use super::*;
use crate::util::time::format_utc_timestamp;
use app_core::op::history::{BlameBlock, BlameSpec};

#[derive(Default)]
pub(super) struct Blame {
    pub enabled: bool,
    pub ignore_whitespace: bool,
    blocks: Vec<BlameBlock>,
    hovered: Option<usize>,
    pub selected: Option<CommitId>,
    task: Option<gpui_kit::Task<()>>,
    timing: Option<(Instant, bool)>,
    note: String,
}

impl Blame {
    // A row recycled by the virtual list may not get a final mouse-leave event.
    pub fn leave_gutter(&mut self, cx: &mut Context<Timeline>) {
        if self.hovered.take().is_some() {
            cx.notify();
        }
    }

    fn block(&self, line: usize) -> Option<&BlameBlock> {
        let n = self.blocks.partition_point(|b| b.first <= line);
        self.blocks.get(n.checked_sub(1)?)
    }

    pub fn clear(&mut self) {
        self.task = None;
        self.blocks.clear();
        self.selected = None;
        self.hovered = None;
        self.timing = None;
        self.note.clear();
    }

    pub fn measure(&mut self, w: &mut Window, lines: usize) {
        if let Some((start, cached)) = self.timing.take() {
            w.on_next_frame(move |_, _| {
                tracing::debug!(
                    elapsed_ms = start.elapsed().as_millis(),
                    lines,
                    cached,
                    "blame rendered"
                );
            });
        }
    }

    pub fn gutter(
        &self,
        line: usize,
        first_visible: usize,
        theme: &Theme,
        owner: Entity<Timeline>,
    ) -> Option<impl IntoElement> {
        let block = self.block(line)?;
        let c = &block.commit;
        let id = c.id;
        let now = now_unix_seconds();
        let age = format_relative_seconds(c.author_time, now);
        let mut color = theme.colors.accent_default;
        color.a = match now.saturating_sub(c.author_time) / 86400 {
            ..=7 => 48,
            8..=30 => 34,
            31..=365 => 22,
            _ => 12,
        };
        let selected = self.selected == Some(id);
        if selected {
            color.a = 88;
        }
        let hover_owner = owner.clone();
        let hover = to_hsla(theme.colors.bg_hover);
        Some(
            h_flex()
                .id(("attribution", line))
                .test_support()
                .role(gpui_kit::Role::Button)
                .aria_label(format!(
                    "Blame line {line}: {} · {} · {}",
                    c.summary,
                    c.author_name,
                    id.short_hex()
                ))
                .aria_selected(selected)
                .cursor_pointer()
                .flex_shrink_0()
                .w(px(315.))
                .h_full()
                .gap(px(8.))
                .px(px(8.))
                .bg(to_hsla(color))
                .hover(move |d| d.bg(hover))
                .when(line == block.first.max(first_visible), |d| {
                    d.child(
                        metadata(theme)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(to_hsla(theme.colors.fg_primary))
                            .child(c.summary.clone()),
                    )
                    .child(
                        metadata(theme)
                            .max_w(px(95.))
                            .truncate()
                            .child(c.author_name.clone()),
                    )
                    .child(metadata(theme).flex_shrink_0().child(age))
                })
                .on_hover(move |over, _, cx| {
                    hover_owner.update(cx, |view, cx| {
                        let hovered = &mut view.blame.hovered;
                        if *over {
                            *hovered = Some(line);
                        } else if *hovered == Some(line) {
                            *hovered = None;
                        }
                        cx.notify();
                    })
                })
                .on_click(move |_, w, cx| {
                    owner.update(cx, |view, cx| {
                        view.blame.selected = Some(id);
                        view.focus.focus(w, cx);
                        cx.notify();
                    })
                }),
        )
    }

    pub fn footer(&self, theme: &Theme, cx: &mut Context<Timeline>) -> impl IntoElement {
        let mut bar = h_flex()
            .h(px(if self.enabled { 42. } else { 26. }))
            .gap(px(10.));
        if !self.note.is_empty() {
            return bar.child(metadata(theme).child(self.note.clone()));
        }
        if let Some(id) = self.selected {
            bar = bar.child(
                button("show-blame-commit")
                    .label(format!("Show {} in History  ↵", id.short_hex()))
                    .on_click(cx.listener(move |view, _, w, cx| view.reveal(id, w, cx))),
            );
        }
        if let Some(block) = self.hovered.and_then(|line| self.block(line)) {
            let c = &block.commit;
            return bar.child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(heading(theme).child(format!("{}   {}", c.id.short_hex(), c.summary)))
                    .child(metadata(theme).truncate().child(format!(
                        "{} <{}>   ·   {}   ·   {}",
                        c.author_name,
                        c.author_email,
                        format_utc_timestamp(c.author_time),
                        c.id.to_hex()
                    ))),
            );
        }
        if self.enabled && self.selected.is_none() {
            bar = bar.child(
                metadata(theme).child("Select an attribution and press Return to open its commit."),
            );
        }
        bar.child(metadata(theme).child("Click a line to see its edit history."))
    }
}

impl Timeline {
    pub(super) fn load_blame(&mut self, cx: &mut Context<Self>) {
        self.blame.clear();
        cx.notify();
        if !self.blame.enabled || self.lines.is_empty() {
            return;
        }
        let start = Instant::now();
        let row = &self.revisions[self.selected];
        let spec = BlameSpec {
            at: row.commit.id,
            path: row.path.clone(),
            ignore_whitespace: self.blame.ignore_whitespace,
        };
        let history = AppState::global(cx).history_service.clone();
        let session = self.session.read(cx);
        let repo = session.handle.clone();
        let repo_id = session.record.id;
        self.blame.note = "Reading line authors…".into();
        self.blame.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { history.blame(repo_id, &repo, &spec) })
                .await;
            let _ = this.update(cx, |view, cx| {
                let state = &mut view.blame;
                match result {
                    Ok(data) => {
                        state.blocks = data.blocks;
                        state.note.clear();
                        state.timing = Some((start, data.cached));
                    }
                    Err(e) => state.note = message(e),
                }
                cx.notify();
            });
        }));
    }
}
