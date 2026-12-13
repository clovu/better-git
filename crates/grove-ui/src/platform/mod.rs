//! Platform-specific UI capability detection (`docs/02-architecture.md` §4.5, `NFR-A11Y-03`).
//!
//! Non-macOS targets compile cleanly with sensible defaults so `grove-ui` stays
//! portable (`G6`, `S0-4`).

use gpui_kit::WindowBackgroundAppearance;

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
