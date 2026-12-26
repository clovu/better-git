//! Incremental, page-by-page commit graph layout engine (`FR-HIST-01`, `S1-4`).
//!
//! Takes commits in topological/display order together with their parent OIDs and
//! emits a `GraphRow` per commit containing:
//! - `node_lane`: horizontal column index (`0..lane_count`) of the commit dot
//! - `node_color`: palette lane color index (`0..PALETTE_LANES`, mapped to `lane.1..lane.8`)
//! - `is_merge`: whether the commit has 2+ parents (including octopus merges)
//! - `edges`: straight pass-throughs, incoming branch joins (top -> node), and
//!   outgoing parent continuations/forks/merges (node -> bottom).
//!
//! State is carried across batches so 100,000-commit walks stream incrementally
//! in O(active_lanes) time per commit without recomputing previous pages.

use crate::model::oid::CommitId;

/// Number of distinct lane colors in Better Git's theme palette (`lane.1`..`lane.8`).
pub const PALETTE_LANES: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LaneSlot {
    target: CommitId,
    color: u8,
}

/// Which vertical half(ves) of a commit row an edge spans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EdgeSpan {
    /// Full row height (`top -> bottom`) in `from_lane == to_lane` for pass-through lanes.
    Full,
    /// Upper half (`top -> row center`), joining an earlier child lane into `node_lane`.
    TopToNode,
    /// Lower half (`row center -> bottom`), routing from `node_lane` toward a parent lane.
    NodeToBottom,
}

/// One visual line/curve segment within a single commit graph row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GraphEdge {
    pub from_lane: usize,
    pub to_lane: usize,
    pub color: u8,
    pub span: EdgeSpan,
}

/// Computed visual layout for a single commit row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRow {
    pub commit_id: CommitId,
    pub node_lane: usize,
    pub node_color: u8,
    pub is_merge: bool,
    pub parent_count: u8,
    pub lane_count: usize,
    pub edges: Vec<GraphEdge>,
}

/// Stateful, streaming commit graph layout calculator.
#[derive(Debug, Clone, Default)]
pub struct GraphLayoutEngine {
    lanes: Vec<Option<LaneSlot>>,
    next_color: u8,
}

impl GraphLayoutEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.lanes.clear();
        self.next_color = 0;
    }

    fn alloc_color(&mut self) -> u8 {
        let color = self.next_color % PALETTE_LANES;
        self.next_color = self.next_color.wrapping_add(1);
        color
    }

    fn alloc_lane(&mut self, slot: LaneSlot) -> usize {
        if let Some((idx, empty)) = self.lanes.iter_mut().enumerate().find(|(_, s)| s.is_none()) {
            *empty = Some(slot);
            idx
        } else {
            let idx = self.lanes.len();
            self.lanes.push(Some(slot));
            idx
        }
    }

    fn trim_trailing_empty_lanes(&mut self) {
        while matches!(self.lanes.last(), Some(None)) {
            self.lanes.pop();
        }
    }

    /// Lay out a batch of `(commit_id, parents)` pairs, advancing internal lane state.
    pub fn layout_pairs<'a, I>(&mut self, commits: I) -> Vec<GraphRow>
    where
        I: IntoIterator<Item = (CommitId, &'a [CommitId])>,
    {
        let iter = commits.into_iter();
        let (lower, _) = iter.size_hint();
        let mut out = Vec::with_capacity(lower);
        for (id, parents) in iter {
            out.push(self.layout_one(id, parents));
        }
        out
    }

    /// Lay out a single commit row and advance internal lane state.
    pub fn layout_one(&mut self, commit_id: CommitId, parents: &[CommitId]) -> GraphRow {
        let mut matching_lanes = Vec::new();
        for (idx, slot) in self.lanes.iter().enumerate() {
            if let Some(s) = slot
                && s.target == commit_id
            {
                matching_lanes.push((idx, s.color));
            }
        }

        let (node_lane, node_color, had_incoming) =
            if let Some(&(first_lane, first_color)) = matching_lanes.first() {
                (first_lane, first_color, true)
            } else {
                let color = self.alloc_color();
                let lane = self.alloc_lane(LaneSlot {
                    target: commit_id,
                    color,
                });
                (lane, color, false)
            };

        let mut edges = Vec::new();

        // 1. Incoming lanes targeting this commit join `node_lane` in the upper half;
        //    unrelated active lanes pass straight through the full row.
        for (idx, slot) in self.lanes.iter().copied().enumerate() {
            if let Some(slot) = slot {
                if slot.target == commit_id {
                    if had_incoming {
                        edges.push(GraphEdge {
                            from_lane: idx,
                            to_lane: node_lane,
                            color: slot.color,
                            span: EdgeSpan::TopToNode,
                        });
                    }
                } else {
                    edges.push(GraphEdge {
                        from_lane: idx,
                        to_lane: idx,
                        color: slot.color,
                        span: EdgeSpan::Full,
                    });
                }
            }
        }

        // Free all lanes that were waiting for `commit_id`.
        for &(idx, _) in &matching_lanes {
            self.lanes[idx] = None;
        }
        if !had_incoming {
            self.lanes[node_lane] = None;
        }

        // 2. Route outgoing edges from `node_lane` to each parent (supports root, linear,
        //    standard 2-parent merge, and N-parent octopus merges).
        for (p_idx, &parent_id) in parents.iter().enumerate() {
            let existing_lane = self.lanes.iter().enumerate().find_map(|(idx, s)| {
                s.filter(|slot| slot.target == parent_id)
                    .map(|slot| (idx, slot.color))
            });

            if p_idx == 0 {
                if let Some((target_lane, existing_color)) = existing_lane
                    && target_lane <= node_lane
                {
                    // Another active branch to our left (or same lane) is already heading
                    // to our first parent: merge smoothly into that leftmost lane.
                    let edge_color = if target_lane == node_lane {
                        node_color
                    } else {
                        existing_color
                    };
                    edges.push(GraphEdge {
                        from_lane: node_lane,
                        to_lane: target_lane,
                        color: edge_color,
                        span: EdgeSpan::NodeToBottom,
                    });
                } else {
                    self.lanes[node_lane] = Some(LaneSlot {
                        target: parent_id,
                        color: node_color,
                    });
                    edges.push(GraphEdge {
                        from_lane: node_lane,
                        to_lane: node_lane,
                        color: node_color,
                        span: EdgeSpan::NodeToBottom,
                    });
                }
            } else if let Some((target_lane, existing_color)) = existing_lane {
                edges.push(GraphEdge {
                    from_lane: node_lane,
                    to_lane: target_lane,
                    color: existing_color,
                    span: EdgeSpan::NodeToBottom,
                });
            } else {
                let branch_color = self.alloc_color();
                let target_lane = self.alloc_lane(LaneSlot {
                    target: parent_id,
                    color: branch_color,
                });
                edges.push(GraphEdge {
                    from_lane: node_lane,
                    to_lane: target_lane,
                    color: branch_color,
                    span: EdgeSpan::NodeToBottom,
                });
            }
        }

        self.trim_trailing_empty_lanes();

        let max_edge_lane = edges
            .iter()
            .map(|e| e.from_lane.max(e.to_lane))
            .max()
            .unwrap_or(node_lane);
        let lane_count = self.lanes.len().max(max_edge_lane + 1).max(node_lane + 1);

        GraphRow {
            commit_id,
            node_lane,
            node_color,
            is_merge: parents.len() > 1,
            parent_count: parents.len().min(u8::MAX as usize) as u8,
            lane_count,
            edges,
        }
    }
}

/// Render a deterministic text snapshot of laid-out `GraphRow`s for regression testing (`S1-4`).
pub fn render_ascii_snapshot(rows: &[(&str, &GraphRow)]) -> String {
    let mut out = String::new();
    for (label, row) in rows {
        let width = row.lane_count * 2;
        let mut cells = vec![' '; width.max(2)];

        for edge in &row.edges {
            match edge.span {
                EdgeSpan::Full => {
                    let col = edge.from_lane * 2;
                    if cells[col] == ' ' {
                        cells[col] = '│';
                    }
                }
                EdgeSpan::TopToNode if edge.from_lane != edge.to_lane => {
                    let lo = edge.from_lane.min(edge.to_lane) * 2;
                    let hi = edge.from_lane.max(edge.to_lane) * 2;
                    for cell in &mut cells[(lo + 1)..hi] {
                        *cell = match *cell {
                            ' ' => '─',
                            '│' => '┼',
                            '╯' | '╰' => '┴',
                            other => other,
                        };
                    }
                    let join_col = edge.from_lane * 2;
                    let corner = if edge.from_lane > edge.to_lane {
                        '╯'
                    } else {
                        '╰'
                    };
                    cells[join_col] = match cells[join_col] {
                        ' ' => corner,
                        '─' => '┴',
                        '│' => {
                            if edge.from_lane > edge.to_lane {
                                '┤'
                            } else {
                                '├'
                            }
                        }
                        other => other,
                    };
                }
                EdgeSpan::NodeToBottom if edge.from_lane != edge.to_lane => {
                    let lo = edge.from_lane.min(edge.to_lane) * 2;
                    let hi = edge.from_lane.max(edge.to_lane) * 2;
                    for cell in &mut cells[(lo + 1)..hi] {
                        *cell = match *cell {
                            ' ' => '─',
                            '│' => '┼',
                            '╮' | '╭' => '┬',
                            other => other,
                        };
                    }
                    let fork_col = edge.to_lane * 2;
                    let corner = if edge.to_lane > edge.from_lane {
                        '╮'
                    } else {
                        '╭'
                    };
                    cells[fork_col] = match cells[fork_col] {
                        ' ' => corner,
                        '─' => '┬',
                        other => other,
                    };
                }
                _ => {}
            }
        }

        cells[row.node_lane * 2] = if row.is_merge { '◉' } else { '●' };
        let line: String = cells.into_iter().collect();
        out.push_str(&format!(
            "{} [L{} C{}] {label}\n",
            line.trim_end(),
            row.node_lane,
            row.node_color
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oid(n: u8) -> CommitId {
        let mut raw = [0u8; 20];
        raw[0] = n;
        CommitId::from_bytes(&raw).unwrap()
    }

    #[test]
    fn snapshot_linear_and_branch_merge() {
        // c5 (merge c4 + c3) -> c4 (on feature, parent c2) -> c3 (on main, parent c2) -> c2 -> c1
        let history: &[(u8, &[u8], &str)] = &[
            (5, &[3, 4], "Merge branch 'feature'"),
            (4, &[2], "feat: add parser"),
            (3, &[2], "fix: main hotfix"),
            (2, &[1], "chore: base"),
            (1, &[], "init"),
        ];

        let mut engine = GraphLayoutEngine::new();
        let mut rows = Vec::new();
        for &(id, parents, _) in history {
            let p: Vec<CommitId> = parents.iter().copied().map(oid).collect();
            rows.push(engine.layout_one(oid(id), &p));
        }
        let labeled: Vec<(&str, &GraphRow)> = history
            .iter()
            .zip(rows.iter())
            .map(|(h, r)| (h.2, r))
            .collect();
        let snap = render_ascii_snapshot(&labeled);
        let expected = concat!(
            "◉─╮ [L0 C0] Merge branch 'feature'\n",
            "│ ● [L1 C1] feat: add parser\n",
            "● │ [L0 C0] fix: main hotfix\n",
            "●─╯ [L0 C0] chore: base\n",
            "● [L0 C0] init\n",
        );
        assert_eq!(snap, expected);
    }

    #[test]
    fn snapshot_octopus_merge_and_crossings() {
        // 4-parent octopus merge across concurrent branches with lane crossings:
        // c8 (octopus: parents 4, 5, 6, 7)
        // c7 (parent 2) — crosses lanes 1 and 2!
        // c6 (parent 3)
        // c5 (parent 1) — crosses lane 0/1!
        // c4 (parent 3)
        // c3 (parent 2)
        // c2 (parent 1)
        // c1 (root)
        let history: &[(u8, &[u8], &str)] = &[
            (8, &[4, 5, 6, 7], "Merge branches 'a', 'b', 'c' (octopus)"),
            (7, &[2], "c: leaf on old base"),
            (6, &[3], "b: topic work"),
            (5, &[1], "a: long-lived branch"),
            (4, &[3], "main: prepare release"),
            (3, &[2], "main: mid"),
            (2, &[1], "main: early"),
            (1, &[], "root"),
        ];

        let mut engine = GraphLayoutEngine::new();
        let mut rows = Vec::new();
        for &(id, parents, _) in history {
            let p: Vec<CommitId> = parents.iter().copied().map(oid).collect();
            rows.push(engine.layout_one(oid(id), &p));
        }
        assert!(rows[0].is_merge);
        assert_eq!(rows[0].parent_count, 4);
        assert_eq!(rows[0].lane_count, 4);

        let labeled: Vec<(&str, &GraphRow)> = history
            .iter()
            .zip(rows.iter())
            .map(|(h, r)| (h.2, r))
            .collect();
        let snap = render_ascii_snapshot(&labeled);
        let expected = concat!(
            "◉─┬─┬─╮ [L0 C0] Merge branches 'a', 'b', 'c' (octopus)\n",
            "│ │ │ ● [L3 C3] c: leaf on old base\n",
            "│ │ ● │ [L2 C2] b: topic work\n",
            "│ ● │ │ [L1 C1] a: long-lived branch\n",
            "● │ │ │ [L0 C0] main: prepare release\n",
            "●─┼─╯ │ [L0 C0] main: mid\n",
            "●─┼───╯ [L0 C0] main: early\n",
            "●─╯ [L0 C0] root\n",
        );
        assert_eq!(snap, expected);
    }

    #[test]
    fn incremental_paged_layout_matches_single_pass() {
        // Criss-cross merge topology split across 3 pages
        let history: Vec<(CommitId, Vec<CommitId>)> = vec![
            (oid(9), vec![oid(7), oid(8)]),
            (oid(8), vec![oid(5), oid(6)]), // criss-cross B
            (oid(7), vec![oid(5), oid(6)]), // criss-cross A
            (oid(6), vec![oid(3)]),
            (oid(5), vec![oid(4)]),
            (oid(4), vec![oid(2)]),
            (oid(3), vec![oid(2)]),
            (oid(2), vec![oid(1)]),
            (oid(1), vec![]),
        ];

        let mut full_engine = GraphLayoutEngine::new();
        let full_rows: Vec<GraphRow> = history
            .iter()
            .map(|(id, p)| full_engine.layout_one(*id, p))
            .collect();

        let mut paged_engine = GraphLayoutEngine::new();
        let mut paged_rows = Vec::new();
        for chunk in history.chunks(3) {
            paged_rows
                .extend(paged_engine.layout_pairs(chunk.iter().map(|(id, p)| (*id, p.as_slice()))));
        }

        assert_eq!(full_rows, paged_rows);
    }
}
