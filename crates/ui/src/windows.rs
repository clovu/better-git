//! Better Git has one window per content view type, including while GPUI is opening it.
use std::{any::TypeId, collections::HashSet};

use gpui_kit::{AnyWindowHandle, App, Entity, Global, Render, Window, WindowOptions, base::Root};

#[derive(Default)]
struct OpeningWindows(HashSet<TypeId>);
impl Global for OpeningWindows {}

fn activate(handle: AnyWindowHandle, cx: &mut App) {
    let _ = handle.update(cx, |_, window, cx| {
        // Making a window key does not bring a background macOS app forward.
        cx.activate(true);
        window.activate_window();
    });
}

pub(crate) fn open_or_activate<V: Render>(
    cx: &mut App,
    options: impl FnOnce(&App) -> WindowOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    let kind = TypeId::of::<V>();
    // Kit wraps every window in Root, so match its content, not the handle type.
    let existing = cx.windows().into_iter().find(|handle| {
        handle
            .downcast::<Root>()
            .and_then(|handle| handle.read(cx).ok())
            .is_some_and(|root| root.view().entity_type() == kind)
    });
    if let Some(handle) = existing {
        activate(handle, cx);
        return;
    }

    // The window won't appear in cx.windows() until the async open runs.
    if !cx.default_global::<OpeningWindows>().0.insert(kind) {
        return;
    }
    let task = gpui_kit::open_window(options(cx), cx, build);
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| {
            cx.global_mut::<OpeningWindows>().0.remove(&kind);
            match result {
                Ok((handle, _)) => activate(handle, cx),
                Err(error) => tracing::error!(
                    ?error,
                    view = std::any::type_name::<V>(),
                    "failed to open window"
                ),
            }
        });
    })
    .detach();
}
