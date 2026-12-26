use super::*;
use gpui_kit::component::tooltip::Tooltip;
pub(super) fn render_sidebar_panel(
    focused: bool,
    session_ent: Option<&Entity<RepoTabSession>>,
    shell_weak: Option<WeakEntity<BetterGitShell>>,
    row_height: f32,
    theme: &Theme,
    cx: &App,
) -> Div {
    let Some(session_ent) = session_ent else {
        return render_no_repo_state(&AppState::global(cx).i18n, theme);
    };
    let session = session_ent.read(cx);
    let filter_input = Input::new(&session.ref_filter_input)
        .h(px(28.))
        .prefix(glyph(IconName::Search))
        .cleanable(true);
    let source = session_ent.clone();
    let scroll = gpui_kit::uniform_list(
        "sidebar-refs-scroll",
        session.sidebar_rows.len(),
        move |range, _, cx| {
            let s = source.read(cx);
            let app = AppState::global(cx);
            let cursor = s.sidebar_nav[s.sidebar_cursor_ix];
            range
                .map(|ix| {
                    render_sidebar_row(
                        s,
                        ix,
                        focused && cursor == ix,
                        row_height,
                        app,
                        shell_weak.clone(),
                    )
                })
                .collect()
        },
    )
    .track_scroll(&session.sidebar_scroll)
    .w_full()
    .flex_1()
    .min_h_0();

    v_flex()
        .size_full()
        .p(px(10.0))
        .gap(px(8.0))
        .child(div().flex_shrink_0().w_full().child(filter_input))
        .child(scroll)
}

fn render_sidebar_row(
    s: &RepoTabSession,
    ix: usize,
    is_cursor: bool,
    row_height: f32,
    app: &AppState,
    shell: Option<WeakEntity<BetterGitShell>>,
) -> Div {
    let theme = &app.active_theme;
    let i18n = &app.i18n;
    let row = div().w_full().h(px(row_height + 2.)).flex().items_center();
    match s.sidebar_rows[ix] {
        SidebarRow::All | SidebarRow::Current => {
            let (id, label, badge, scope) = if matches!(s.sidebar_rows[ix], SidebarRow::All) {
                (
                    "sidebar-scope-all",
                    i18n.t("sidebar.all_commits").to_owned(),
                    None,
                    GraphScopeMode::AllBranches,
                )
            } else {
                (
                    "sidebar-scope-current",
                    s.current_branch_label(),
                    Some("HEAD"),
                    GraphScopeMode::CurrentBranch,
                )
            };
            row.child(render_scope_row(
                id,
                &label,
                badge,
                s.filter.mode == scope,
                is_cursor,
                row_height,
                theme,
                move |w, cx| {
                    if let Some(weak) = &shell {
                        let _ = weak
                            .update(cx, |shell, cx| shell.set_graph_scope(scope.clone(), w, cx));
                    }
                },
            ))
        }
        SidebarRow::Header(section, count) => {
            let (_, key) = section.labels();
            row.child(render_ref_header(
                i18n.t(key),
                section,
                s.folders
                    .section_closed(section, !s.ref_filter_query.is_empty()),
                count,
                theme,
                shell,
            ))
        }
        SidebarRow::Empty => {
            row.child(metadata(theme).child(i18n.t("sidebar.no_matching_refs").to_owned()))
        }
        SidebarRow::Folder {
            section,
            index,
            end,
            collapsed,
        } => {
            let path = &s.refs[index].short_name[..end];
            row.child(render_folder(section, path, collapsed, theme, shell))
        }
        SidebarRow::Ref { index, nested } => {
            let r = &s.refs[index];
            let selected = matches!(&s.filter.mode, GraphScopeMode::Ref(f) if f == &r.full_name);
            row.child(render_ref_row(
                nested, r, selected, is_cursor, row_height, app, shell,
            ))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_scope_row(
    id: &'static str,
    label: &str,
    badge: Option<&str>,
    is_selected: bool,
    is_cursor: bool,
    row_height: f32,
    theme: &Theme,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let bg = if is_selected {
        to_hsla(theme.colors.accent_subtle)
    } else if is_cursor {
        to_hsla(theme.colors.bg_hover)
    } else {
        gpui_kit::Hsla::transparent_black()
    };
    let fg = if is_selected {
        to_hsla(theme.colors.accent_default)
    } else {
        to_hsla(theme.colors.fg_primary)
    };

    let mut row = h_flex()
        .id(id)
        .test_support()
        .role(gpui_kit::Role::Button)
        .aria_label(label.to_owned())
        .aria_selected(is_selected)
        .w_full()
        .h(px(row_height))
        .px(px(8.0))
        .rounded(px(theme.metrics.control_radius))
        .items_center()
        .justify_between()
        .cursor_pointer()
        .bg(bg)
        .hover(|s| s.bg(to_hsla(theme.colors.bg_hover)))
        .gap(px(8.))
        .child(
            glyph(if badge.is_some() {
                IconName::GitBranch
            } else {
                IconName::GitCommitHorizontal
            })
            .text_color(fg),
        )
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(theme.typography.secondary_size))
                .text_color(fg)
                .child(SharedString::from(label.to_string())),
        );

    if let Some(b) = badge {
        row = row.child(
            div()
                .flex_shrink_0()
                .px(px(4.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(to_hsla(theme.colors.bg_muted))
                .text_size(px(theme.typography.caption_size - 1.0))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .child(SharedString::from(b.to_string())),
        );
    }
    row
}

fn render_ref_header(
    title: &str,
    section: RefSection,
    collapsed: bool,
    count: usize,
    theme: &Theme,
    shell_toggle: Option<WeakEntity<BetterGitShell>>,
) -> impl IntoElement {
    let (id_prefix, _) = section.labels();
    let arrow = glyph(if collapsed {
        IconName::ChevronRight
    } else {
        IconName::ChevronDown
    });
    h_flex()
        .id(SharedString::from(format!("ref-sec-{id_prefix}")))
        .test_support()
        .role(gpui_kit::Role::Button)
        .aria_label(title.to_owned())
        .aria_expanded(!collapsed)
        .w_full()
        .px(px(4.0))
        .py(px(2.0))
        .items_center()
        .justify_between()
        .cursor_pointer()
        .rounded(px(4.0))
        .hover(|s| s.bg(to_hsla(theme.colors.bg_hover)))
        .on_click(move |_, _window, cx| {
            if let Some(weak) = &shell_toggle {
                let _ = weak.update(cx, |shell, cx| {
                    shell.toggle_ref_section(section, cx);
                });
            }
        })
        .child(
            h_flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(arrow)
                .child(SharedString::from(title.to_string())),
        )
        .child(
            div()
                .text_size(px(theme.typography.caption_size))
                .text_color(to_hsla(theme.colors.fg_disabled))
                .child(SharedString::from(count.to_string())),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_ref_row(
    nested: bool,
    r: &Ref,
    is_selected: bool,
    is_cursor: bool,
    row_height: f32,
    app: &AppState,
    shell_ref: Option<WeakEntity<BetterGitShell>>,
) -> impl IntoElement {
    let theme = &app.active_theme;
    let trigger = shell_ref
        .clone()
        .filter(|_| matches!(r.kind, RefKind::LocalBranch | RefKind::RemoteBranch))
        .map(|shell| super::branches::trigger(r, shell, app.i18n.t("branch.actions")));
    let bg = if is_selected {
        to_hsla(theme.colors.accent_subtle)
    } else if is_cursor {
        to_hsla(theme.colors.bg_hover)
    } else {
        gpui_kit::Hsla::transparent_black()
    };
    let fg = if is_selected || r.is_head {
        to_hsla(theme.colors.accent_default)
    } else {
        to_hsla(theme.colors.fg_primary)
    };

    let symbol = match r.kind {
        RefKind::Tag => IconName::Tag,
        RefKind::RemoteBranch => IconName::Cloud,
        _ if r.is_head => IconName::Check,
        _ => IconName::GitBranch,
    };
    let (indent, display_name) = if nested {
        path_label(&r.short_name)
    } else {
        (8., r.short_name.clone())
    };
    let detail = match &r.upstream {
        Some(up) => format!("{} → {up}", r.short_name),
        None => r.short_name.clone(),
    };
    let mut tracking = String::new();
    if let Some(a) = r.ahead
        && a > 0
    {
        tracking.push_str(&format!("↑{a}"));
    }
    if let Some(b) = r.behind
        && b > 0
    {
        if !tracking.is_empty() {
            tracking.push(' ');
        }
        tracking.push_str(&format!("↓{b}"));
    }

    let full_name = r.full_name.clone();
    let mut item = h_flex()
        .id(SharedString::from(format!("ref-{full_name}")))
        .test_support()
        .role(gpui_kit::Role::Button)
        .aria_label(detail.clone())
        .tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx))
        .aria_selected(is_selected)
        .w_full()
        .h(px(row_height))
        .pl(px(indent))
        .pr(px(8.))
        .rounded(px(theme.metrics.control_radius))
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .cursor_pointer()
        .bg(bg)
        .hover(|s| s.bg(to_hsla(theme.colors.bg_hover)))
        .on_click(move |_, window, cx| {
            if let Some(weak) = &shell_ref {
                let target = GraphScopeMode::Ref(full_name.clone());
                let _ = weak.update(cx, |shell, cx| {
                    shell.set_graph_scope(target, window, cx);
                });
            }
        })
        .child(glyph(symbol).text_color(if r.is_head {
            fg
        } else {
            to_hsla(theme.colors.fg_secondary)
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(theme.typography.secondary_size))
                .text_color(fg)
                .child(SharedString::from(display_name)),
        );

    if !tracking.is_empty() {
        item = item.child(
            div()
                .flex_shrink_0()
                .text_size(px(theme.typography.caption_size - 1.0))
                .text_color(to_hsla(theme.colors.fg_tertiary))
                .child(SharedString::from(tracking)),
        );
    }
    item.children(trigger)
}

fn path_label(path: &str) -> (f32, String) {
    let depth = path.matches('/').count().min(6);
    (
        8. + depth as f32 * 12.,
        path.rsplit('/').next().unwrap_or(path).to_owned(),
    )
}

fn render_folder(
    section: RefSection,
    path: &str,
    collapsed: bool,
    theme: &Theme,
    shell: Option<WeakEntity<BetterGitShell>>,
) -> impl IntoElement {
    let (indent, label) = path_label(path);
    let path = path.to_owned();
    h_flex()
        .id(SharedString::from(format!(
            "ref-folder-{}-{path}",
            section.labels().0
        )))
        .test_support()
        .role(gpui_kit::Role::Button)
        .aria_label(path.clone())
        .aria_expanded(!collapsed)
        .w_full()
        .h_full()
        .pl(px(indent))
        .gap(px(6.))
        .items_center()
        .cursor_pointer()
        .rounded(px(theme.metrics.control_radius))
        .hover(|s| s.bg(to_hsla(theme.colors.bg_hover)))
        .text_size(px(theme.typography.secondary_size))
        .text_color(to_hsla(theme.colors.fg_secondary))
        .child(glyph(if collapsed {
            IconName::ChevronRight
        } else {
            IconName::ChevronDown
        }))
        .child(div().min_w_0().truncate().child(label))
        .on_click(move |_, _, cx| {
            if let Some(shell) = &shell {
                let _ = shell.update(cx, |shell, cx| {
                    if let Some(session) = shell.active_session() {
                        session.update(cx, |s, cx| {
                            s.folders.toggle(section, &path);
                            s.rebuild_sidebar();
                            cx.notify();
                        });
                        shell.panels[0].update(cx, |_, cx| cx.notify());
                    }
                });
            }
        })
}
