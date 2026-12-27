//! Row-specific commands always target the clicked path, even in a multi-selection.
use super::{BetterGitShell, tools::IgnoreRule, tree::ancestors};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{ClipboardItem, Context, WeakEntity, Window};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub(super) struct FileMenu {
    pub shell: WeakEntity<BetterGitShell>,
    pub root: PathBuf,
    pub path: String,
    pub history: Option<(app_core::model::CommitId, String)>,
}

impl FileMenu {
    fn ignore(&self, label: String, rule: IgnoreRule) -> PopupMenuItem {
        let shell = self.shell.clone();
        let root = self.root.clone();
        PopupMenuItem::new(label).on_click(move |_, w, cx| {
            let _ = shell.update(cx, |shell, cx| {
                if let Some(session) = shell.active_session()
                    && session.read(cx).handle.workdir == root
                {
                    shell.edit_ignore_rules(vec![rule.clone()], w, cx);
                }
            });
        })
    }

    pub fn append(
        &self,
        mut menu: PopupMenu,
        w: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let owner = self.shell.clone();
        let root = self.root.clone();
        menu = menu.item(
            PopupMenuItem::new("Stash Selected Files…").on_click(move |_, w, cx| {
                let _ = owner.update(cx, |shell, cx| {
                    if shell
                        .active_session()
                        .is_some_and(|s| s.read(cx).handle.workdir == root)
                    {
                        shell.save_stash_dialog(true, w, cx);
                    }
                });
            }),
        );
        if let Some((id, path)) = self.history.clone() {
            let owner = self.shell.clone();
            let root = self.root.clone();
            menu = menu
                .item(
                    PopupMenuItem::new("File History").on_click(move |_, w, cx| {
                        let _ = owner.update(cx, |shell, cx| {
                            if shell
                                .active_session()
                                .is_some_and(|s| s.read(cx).handle.workdir == root)
                            {
                                shell.file_history(id, path.clone(), w, cx);
                            }
                        });
                    }),
                )
                .separator();
        }
        if self.path.contains('/') {
            let target = self.clone();
            menu = menu.submenu(
                "Ignore Folder (Add to .gitignore)",
                w,
                cx,
                move |mut sub, _, _| {
                    for path in ancestors(&target.path) {
                        let folder = format!("{path}/");
                        sub = sub.item(target.ignore(folder.clone(), IgnoreRule::Literal(folder)));
                    }
                    sub
                },
            );
        }
        if let Some(ext) = Path::new(&self.path)
            .extension()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
        {
            menu = menu.item(self.ignore(
                format!("Ignore All .{ext} Files (Add to .gitignore)"),
                IgnoreRule::Extension(ext.into()),
            ));
        }
        let absolute = self.root.join(&self.path);
        let reveal = absolute.clone();
        menu.separator()
            .item(copy("Copy File Path", absolute.display().to_string()))
            .item(copy("Copy Relative File Path", self.path.clone()))
            .separator()
            .item(
                PopupMenuItem::new("Reveal in Finder")
                    .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
            )
            .item(
                PopupMenuItem::new("Open with Default Program")
                    .on_click(move |_, _, cx| cx.open_with_system(&absolute)),
            )
    }
}

fn copy(label: &'static str, path: String) -> PopupMenuItem {
    PopupMenuItem::new(label)
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(path.clone())))
}
