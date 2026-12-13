//! Welcome actions do not require a repository tab.
use super::*;
use grove_core::op::sync::CreateRepo;

impl GroveShell {
    pub(in crate::shell) fn setup_repo(
        &mut self,
        clone: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.creating.is_some() {
            return;
        }
        let source = field("", "SSH / HTTPS URL or local path", w, cx);
        let path = field("", "Absolute destination path", w, cx);
        let focus = if clone { &source } else { &path }.clone();
        let weak = cx.weak_entity();
        w.open_dialog(cx, move |d, _, _| {
            let submit = |id: &'static str, label: &'static str, recursive: bool| {
                let weak = weak.clone();
                let path = path.clone();
                let source = source.clone();
                button(id).label(label).on_click(move |_, w, cx| {
                    let _ = weak.update(cx, |shell, cx| {
                        let req = CreateRepo {
                            destination: path.read(cx).value().trim().into(),
                            source: clone.then(|| source.read(cx).value().trim().to_owned()),
                            recursive,
                        };
                        if req.destination.as_os_str().is_empty() {
                            path.read(cx).focus_handle(cx).focus(w, cx);
                            return;
                        }
                        if req.source.as_ref().is_some_and(String::is_empty) {
                            source.read(cx).focus_handle(cx).focus(w, cx);
                            return;
                        }
                        w.close_dialog(cx);
                        shell.create_repo(req, w, cx);
                    });
                })
            };
            let browse = path.clone();
            let owner = weak.clone();
            let mut content = v_flex().gap(px(10.));
            if clone {
                content = content
                    .child("Repository URL · use Git’s credential helper")
                    .child(Input::new(&source));
            }
            let mut actions = h_flex().gap(px(8.)).child(submit(
                "create-repo",
                if clone { "Clone" } else { "Initialize" },
                false,
            ));
            if clone {
                actions = actions.child(submit("clone-recursive", "Clone with submodules", true));
            }
            d.w(px(510.))
                .title(if clone {
                    "Clone repository"
                } else {
                    "Initialize repository"
                })
                .child(
                    content
                        .child("Destination directory")
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .child(div().flex_1().child(Input::new(&path)))
                                .child(button("choose-destination").label("Browse…").on_click(
                                    move |_, w, cx| {
                                        let _ = owner.update(cx, |_, cx| {
                                            let selected = prompt_for_directory(w, cx);
                                            let browse = browse.clone();
                                            cx.spawn_in(w, async move |_, cx| {
                                                if let Some(p) = selected.await {
                                                    let _ = cx.update(|w, cx| {
                                                        browse.update(cx, |input, cx| {
                                                            input.set_value(
                                                                p.display().to_string(),
                                                                w,
                                                                cx,
                                                            )
                                                        })
                                                    });
                                                }
                                            })
                                            .detach();
                                        });
                                    },
                                )),
                        )
                        .child(actions),
                )
        });
        focus.read(cx).focus_handle(cx).focus(w, cx);
    }
    fn create_repo(&mut self, request: CreateRepo, w: &mut Window, cx: &mut Context<Self>) {
        if self.creating.is_some() {
            return;
        }
        let service = AppState::global(cx).changes_service.clone();
        let dest = request.destination.clone();
        let job = Transfer::default();
        job.report("Preparing repository…");
        self.creating = Some(job.clone());
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { service.create_repo(&request, &job, &mpsc::channel().0) },
                )
                .await;
            let _ = this.update_in(cx, |shell, w, cx| {
                shell.creating = None;
                match result {
                    Ok(()) => shell.open_repository_path(dest, w, cx),
                    Err(grove_core::Error::Cancelled) => (),
                    Err(err) => shell.show_git_error(err, w, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
