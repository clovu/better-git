//! Platform-specific UI capability detection (`docs/02-architecture.md` §4.5, `NFR-A11Y-03`).
//!
//! Non-macOS targets compile cleanly with sensible defaults so `grove-ui` stays
//! portable (`G6`, `S0-4`).

use std::path::PathBuf;

use gpui_kit::{
    App, DisplayId, Pixels, Size, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions,
};

/// GPUI's macOS path prompt opens a detached panel. Give AppKit the
/// initiating window so it presents a document-modal sheet instead.
#[cfg(all(target_os = "macos", not(test)))]
pub(crate) fn prompt_for_directory(
    window: &Window,
    _cx: &App,
) -> impl Future<Output = Option<PathBuf>> + use<> {
    use block2::RcBlock;
    use objc2_app_kit::{NSApplication, NSModalResponseOK, NSOpenPanel};
    use objc2_foundation::MainThreadMarker;

    let (sender, receiver) = smol::channel::bounded(1);
    let mtm = MainThreadMarker::new().expect("GPUI actions run on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    if window.is_window_active()
        && let Some(owner) = app.keyWindow()
        && !owner.isSheet()
        && owner.attachedSheet().is_none()
    {
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(false);
        panel.setCanChooseDirectories(true);
        panel.setAllowsMultipleSelection(false);
        panel.setCanCreateDirectories(true);
        panel.setResolvesAliases(false);
        panel.setMovable(false);
        let completion = RcBlock::new({
            let panel = panel.clone();
            move |response| {
                let path = if response == NSModalResponseOK {
                    panel
                        .URL()
                        .filter(|url| url.isFileURL())
                        .and_then(|url| url.to_file_path())
                } else {
                    None
                };
                let _ = sender.try_send(path);
            }
        });
        panel.beginSheetModalForWindow_completionHandler(&owner, &completion);
    }
    async move { receiver.recv().await.ok().flatten() }
}

#[cfg(any(not(target_os = "macos"), test))]
pub(crate) fn prompt_for_directory(
    _window: &Window,
    cx: &App,
) -> impl Future<Output = Option<PathBuf>> + use<> {
    let selection = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: None,
    });
    async move {
        let Ok(Ok(Some(paths))) = selection.await else {
            return None;
        };
        paths.into_iter().next()
    }
}

/// Explicit bounds disable GPUI's implicit display selection. Center and create
/// the window on the same screen, even when it is not the primary display.
pub(crate) fn centered_window(
    owner: Option<&Window>,
    size: Size<Pixels>,
    cx: &App,
) -> WindowOptions {
    let display_id = owner
        .and_then(|window| window.display(cx))
        .or_else(|| cx.active_display())
        .map(|display| display.id())
        .or_else(|| pointer_display(cx));
    WindowOptions {
        display_id,
        window_bounds: Some(WindowBounds::centered(display_id, size, cx)),
        ..gpui_kit::component::TitleBar::window_options()
    }
}

#[cfg(target_os = "macos")]
fn pointer_display(cx: &App) -> Option<DisplayId> {
    use objc2_core_graphics::{CGDisplayBounds, CGEvent, CGRectContainsPoint};

    // GPUI's macOS display bounds are screen-local. Use Quartz global coordinates
    // for both the pointer and display frames, including screens left of the main one.
    let event = CGEvent::new(None)?;
    let pointer = CGEvent::location(Some(&event));
    cx.displays()
        .into_iter()
        .map(|display| display.id())
        .find(|&id| {
            let raw_id = u64::from(id) as u32;
            CGRectContainsPoint(CGDisplayBounds(raw_id), pointer)
        })
}

#[cfg(not(target_os = "macos"))]
fn pointer_display(_: &App) -> Option<DisplayId> {
    None
}

/// Choose the window background appearance for the current platform and user setting.
pub fn select_window_background(translucency_enabled: bool) -> WindowBackgroundAppearance {
    if !translucency_enabled || system_reduce_transparency() {
        return WindowBackgroundAppearance::Opaque;
    }

    #[cfg(target_os = "macos")]
    {
        WindowBackgroundAppearance::Blurred
    }

    #[cfg(not(target_os = "macos"))]
    {
        WindowBackgroundAppearance::Opaque
    }
}

/// Whether the host OS requests reduced transparency.
pub fn system_reduce_transparency() -> bool {
    false
}

/// Whether the host OS requests reduced motion.
pub fn system_reduce_motion() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{Empty, TestAppContext, px, size};

    #[gpui_kit::test]
    fn follows_owner_or_active_window_instead_of_primary(cx: &mut TestAppContext) {
        let owner = cx.add_window(|_, _| Empty);
        let screen = cx.read(|cx| cx.primary_display().unwrap().id());
        // Keep the owner's display ID but make another display primary.
        let primary = DisplayId::new(2);
        cx.simulate_display_added(primary, None);
        cx.simulate_display_removed(screen);
        cx.simulate_display_added(screen, None);
        let other = cx.add_window(|_, _| Empty);
        other.update(cx, |_, w, _| w.activate_window()).unwrap();
        let size = size(px(740.), px(480.));
        owner
            .update(cx, |_, w, cx| {
                assert_eq!(cx.primary_display().unwrap().id(), primary);
                assert_eq!(cx.active_display().unwrap().id(), primary);
                assert_eq!(centered_window(Some(w), size, cx).display_id, Some(screen));
                w.activate_window();
            })
            .unwrap();
        cx.read(|cx| assert_eq!(centered_window(None, size, cx).display_id, Some(screen)));
    }
}
