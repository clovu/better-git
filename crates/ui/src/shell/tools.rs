//! Repository tools. File and Git reads stay off the window thread.
use super::{AppState, BetterGitShell, composer::Write};
use app_core::model::ChangeGroup;
use gpui_kit::component::{
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    input::{Textarea, TextareaState},
    v_flex,
};
use gpui_kit::{AppContext as _, Context, ParentElement as _, Styled as _, Window, px};

#[derive(Clone)]
pub(super) enum IgnoreRule {
    Literal(String),
    Extension(String),
}

fn append_rules(mut text: String, paths: &[IgnoreRule]) -> Result<String, String> {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    for input in paths {
        let (prefix, path) = match input {
            IgnoreRule::Literal(path) => ("/", path),
            IgnoreRule::Extension(ext) => ("*.", ext),
        };
        if path.contains(['\r', '\n', '\0']) {
            return Err("Cannot encode a multiline filename in .gitignore".into());
        }
        let mut rule = String::from(prefix);
        for c in path.chars() {
            if matches!(c, '*' | '?' | '[' | ']' | '\\' | ' ') {
                rule.push('\\');
            }
            rule.push(c);
        }
        if !text.lines().any(|line| line == rule) {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push_str(eol);
            }
            text.push_str(&rule);
            text.push_str(eol);
        }
    }
    Ok(text)
}

impl BetterGitShell {
    pub(super) fn edit_ignore(&mut self, add: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        let state = &session.read(cx).changes;
        if state.writing {
            return;
        }
        let mut paths = Vec::new();
        if add {
            let files = state.selection();
            if files.is_empty() || files.iter().any(|f| f.group != ChangeGroup::Untracked) {
                return;
            }
            paths.extend(files.into_iter().map(|f| IgnoreRule::Literal(f.path)));
        }
        self.edit_ignore_rules(paths, window, cx);
    }

    pub(super) fn edit_ignore_rules(
        &mut self,
        paths: Vec<IgnoreRule>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        if session.read(cx).changes.writing {
            return;
        }
        let service = AppState::global(cx).changes_service.clone();
        let repo = session.read(cx).handle.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let original = service.ignore_text(&repo).map_err(|e| e.to_string())?;
                    let text = append_rules(original.clone().unwrap_or_default(), &paths)?;
                    Ok::<_, String>((original, text))
                })
                .await;
            let _ = this.update_in(cx, |shell, window, cx| {
                if shell.active_session().as_ref() != Some(&session) {
                    return;
                }
                let (original, text) = match result {
                    Ok(data) => data,
                    Err(e) => {
                        window
                            .open_dialog(cx, move |d, _, _| d.title(".gitignore").child(e.clone()));
                        return;
                    }
                };
                let editor = cx.new(|cx| {
                    let mut state = TextareaState::new(window, cx);
                    state.set_value(text, window, cx);
                    state
                });
                let weak = cx.weak_entity();
                let save = AppState::global(cx).i18n.t("ignore.save").to_owned();
                window.open_dialog(cx, move |d, _, _| {
                    let session = session.clone();
                    let weak = weak.clone();
                    let original = original.clone();
                    let editor = editor.clone();
                    d.title(".gitignore")
                        .w(px(610.))
                        .child(Textarea::new(&editor).h(px(320.)))
                        .child(
                            Button::new("save-ignore")
                                .primary()
                                .label(save.clone())
                                .on_click(move |_, w, cx| {
                                    let text = editor.read(cx).value().to_string();
                                    let _ = weak.update(cx, |shell, cx| {
                                        if shell.active_session().as_ref() != Some(&session)
                                            || session.read(cx).changes.writing
                                        {
                                            return;
                                        }
                                        w.close_dialog(cx);
                                        shell.write_changes(
                                            session.clone(),
                                            Write::Ignore(original.clone(), text),
                                            w,
                                            cx,
                                        );
                                    });
                                }),
                        )
                });
            });
        })
        .detach();
    }

    pub(super) fn load_messages(
        &mut self,
        template: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.active_session() else {
            return;
        };
        let service = AppState::global(cx).changes_service.clone();
        let repo = session.read(cx).handle.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { service.messages(&repo, template) })
                .await;
            let _ = this.update_in(cx, |shell, w, cx| {
                if shell.active_session().as_ref() != Some(&session) {
                    return;
                }
                let i18n = AppState::global(cx).i18n.clone();
                let weak = cx.weak_entity();
                w.open_dialog(cx, move |d, _, _| {
                    let mut items = v_flex().gap(px(4.));
                    match &result {
                        Err(e) => items = items.child(e.to_string()),
                        Ok(messages) if messages.is_empty() => {
                            items = items.child(i18n.t("composer.no_messages").to_owned())
                        }
                        Ok(messages) => {
                            for (ix, message) in messages.iter().enumerate() {
                                let message = message.clone();
                                let weak = weak.clone();
                                let session = session.clone();
                                items = items.child(
                                    Button::new(("message", ix))
                                        .label(
                                            message
                                                .lines()
                                                .next()
                                                .unwrap_or_default()
                                                .chars()
                                                .take(62)
                                                .collect::<String>(),
                                        )
                                        .on_click(move |_, w, cx| {
                                            w.close_dialog(cx);
                                            let _ = weak.update(cx, |shell, cx| {
                                                if shell.active_session().as_ref() == Some(&session)
                                                {
                                                    session.update(cx, |s, cx| {
                                                        if !s.changes.writing {
                                                            s.changes
                                                                .composer
                                                                .insert_message(&message, w, cx);
                                                        }
                                                    });
                                                    shell.notify_panels(cx);
                                                }
                                            });
                                        }),
                                );
                            }
                        }
                    }
                    d.title(
                        i18n.t(if template {
                            "composer.template"
                        } else {
                            "composer.recent"
                        })
                        .to_owned(),
                    )
                    .w(px(560.))
                    .child(items)
                });
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignore_paths_are_literal_root_relative_and_idempotent() {
        let paths = vec![IgnoreRule::Literal("!a/b*?[1] ".into())];
        let text = append_rules("# note\r\nfoo".into(), &paths).unwrap();
        assert_eq!(text, "# note\r\nfoo\r\n/!a/b\\*\\?\\[1\\]\\ \r\n");
        assert_eq!(append_rules(text.clone(), &paths).unwrap(), text);
        assert!(append_rules(String::new(), &[IgnoreRule::Literal("a\nb".into())]).is_err());
    }
    #[test]
    fn folder_and_extension_rules_escape_only_literal_characters() {
        let rules = [
            IgnoreRule::Literal("a/b [1]/".into()),
            IgnoreRule::Extension("json".into()),
            IgnoreRule::Extension("a*".into()),
        ];
        let text = append_rules("*.json\n".into(), &rules).unwrap();
        assert_eq!(text, "*.json\n/a/b\\ \\[1\\]/\n*.a\\*\n");
    }
}
