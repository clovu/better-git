//! Vector commit-graph lane painter and reference badges (`FR-HIST-01`, `docs/03-ui-design.md` §3.3).

use gpui_kit::component::h_flex;
use gpui_kit::{
    Bounds, Div, IntoElement, ParentElement as _, PathBuilder, Pixels, Styled as _, canvas, div,
    fill, point, px,
};
use grove_core::graph::{EdgeSpan, GraphRow};
use grove_core::model::{Ref, RefKind};
use grove_theme::{Rgba, Theme};

use crate::theme::to_hsla;

pub const LANE_STRIDE_PX: f32 = 14.0;
pub const LANE_LEFT_PAD_PX: f32 = 10.0;
pub const MAX_VISIBLE_LANES: usize = 12;

/// Compute the fixed horizontal width reserved for a commit row's graph lanes.
pub fn graph_column_width(lane_count: usize) -> f32 {
    let capped = lane_count.clamp(1, MAX_VISIBLE_LANES);
    LANE_LEFT_PAD_PX * 2.0 + (capped as f32) * LANE_STRIDE_PX
}

fn lane_color(theme: &Theme, color_ix: u8) -> Rgba {
    theme.colors.lanes[(color_ix as usize) % theme.colors.lanes.len()]
}

fn lane_x(origin_x: Pixels, lane: usize) -> Pixels {
    origin_x
        + px(LANE_LEFT_PAD_PX + (lane.min(MAX_VISIBLE_LANES - 1) as f32 + 0.5) * LANE_STRIDE_PX)
}

/// Render a vector canvas drawing pass-through lanes, smooth branch/merge curves, and commit node.
pub fn render_graph_cell(row: &GraphRow, row_height: f32, theme: &Theme) -> impl IntoElement {
    let row_clone = row.clone();
    let palette_lanes = theme.colors.lanes;
    let card_bg = theme.colors.bg_card;
    let width = graph_column_width(row.lane_count);

    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds: Bounds<Pixels>, (), window, _cx| {
            let top_y = bounds.origin.y;
            let mid_y = bounds.origin.y + bounds.size.height * 0.5;
            let bot_y = bounds.origin.y + bounds.size.height;
            let stroke_w = px(1.75);

            for edge in &row_clone.edges {
                if edge.from_lane >= MAX_VISIBLE_LANES && edge.to_lane >= MAX_VISIBLE_LANES {
                    continue;
                }
                let color = to_hsla(palette_lanes[(edge.color as usize) % palette_lanes.len()]);
                let x0 = lane_x(bounds.origin.x, edge.from_lane);
                let x1 = lane_x(bounds.origin.x, edge.to_lane);

                let mut builder = PathBuilder::stroke(stroke_w);
                match edge.span {
                    EdgeSpan::Full => {
                        builder.move_to(point(x0, top_y));
                        if edge.from_lane == edge.to_lane {
                            builder.line_to(point(x1, bot_y));
                        } else {
                            builder.cubic_bezier_to(
                                point(x1, bot_y),
                                point(x0, mid_y),
                                point(x1, mid_y),
                            );
                        }
                    }
                    EdgeSpan::TopToNode => {
                        builder.move_to(point(x0, top_y));
                        if edge.from_lane == edge.to_lane {
                            builder.line_to(point(x1, mid_y));
                        } else {
                            let ctrl_y = top_y + (mid_y - top_y) * 0.65;
                            builder.cubic_bezier_to(
                                point(x1, mid_y),
                                point(x0, ctrl_y),
                                point(x1, ctrl_y),
                            );
                        }
                    }
                    EdgeSpan::NodeToBottom => {
                        builder.move_to(point(x0, mid_y));
                        if edge.from_lane == edge.to_lane {
                            builder.line_to(point(x1, bot_y));
                        } else {
                            let ctrl_y = mid_y + (bot_y - mid_y) * 0.35;
                            builder.cubic_bezier_to(
                                point(x1, bot_y),
                                point(x0, ctrl_y),
                                point(x1, ctrl_y),
                            );
                        }
                    }
                }

                if let Ok(path) = builder.build() {
                    window.paint_path(path, color);
                }
            }

            // Commit node dot (merge commits get an outer ring + hollow inner center).
            let cx_pos = lane_x(bounds.origin.x, row_clone.node_lane);
            let node_color =
                to_hsla(palette_lanes[(row_clone.node_color as usize) % palette_lanes.len()]);
            let radius = if row_clone.is_merge { px(4.5) } else { px(3.5) };

            paint_circle(window, cx_pos, mid_y, radius, node_color);
            if row_clone.is_merge {
                paint_circle(window, cx_pos, mid_y, px(2.2), to_hsla(card_bg));
                paint_circle(window, cx_pos, mid_y, px(1.1), node_color);
            }
        },
    )
    .w(px(width))
    .h(px(row_height))
    .flex_shrink_0()
}

fn paint_circle(
    window: &mut gpui_kit::Window,
    center_x: Pixels,
    center_y: Pixels,
    radius: Pixels,
    color: gpui_kit::Hsla,
) {
    let d = radius * 2.0;
    let quad_bounds = Bounds::new(
        point(center_x - radius, center_y - radius),
        gpui_kit::size(d, d),
    );
    window.paint_quad(fill(quad_bounds, color).corner_radii(gpui_kit::Corners::all(radius)));
}

/// Render compact inline reference badges (`HEAD`, local branch, remote branch, tag).
pub fn render_ref_badges(refs: &[Ref], theme: &Theme) -> Div {
    let mut row = h_flex().items_center().gap(px(4.0)).flex_shrink_0();

    for r in refs.iter().take(4) {
        let (accent, bg) = match r.kind {
            RefKind::LocalBranch | RefKind::Head => {
                let c = if r.is_head {
                    theme.colors.accent_default
                } else {
                    lane_color(theme, 0)
                };
                (c, theme.colors.accent_subtle)
            }
            RefKind::RemoteBranch => (theme.colors.fg_secondary, theme.colors.bg_control),
            RefKind::Tag => (theme.colors.status_warning, theme.colors.bg_muted),
            RefKind::Other => (theme.colors.fg_tertiary, theme.colors.bg_muted),
        };

        let mut label = String::new();
        if r.is_head && r.kind == RefKind::LocalBranch {
            label.push_str("● ");
        } else if r.kind == RefKind::Tag {
            label.push_str("🏷 ");
        }
        label.push_str(&r.short_name);
        if let Some(a) = r.ahead
            && a > 0
        {
            label.push_str(&format!(" ↑{a}"));
        }
        if let Some(b) = r.behind
            && b > 0
        {
            label.push_str(&format!(" ↓{b}"));
        }

        let mut pill = div()
            .px(px(5.0))
            .py(px(1.0))
            .rounded(px(4.0))
            .border_1()
            .border_color(to_hsla(accent))
            .bg(to_hsla(bg))
            .text_size(px(theme.typography.caption_size - 0.5))
            .text_color(to_hsla(if r.is_head {
                theme.colors.fg_primary
            } else {
                accent
            }))
            .child(label);

        if r.is_head {
            pill = pill.font_weight(gpui_kit::FontWeight::SEMIBOLD);
        }
        row = row.child(pill);
    }

    if refs.len() > 4 {
        row = row.child(
            div()
                .px(px(4.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(to_hsla(theme.colors.bg_muted))
                .text_size(px(theme.typography.caption_size - 0.5))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .child(format!("+{}", refs.len() - 4)),
        );
    }

    row
}
