//! GPUI user interface crate for Better Git (`docs/02-architecture.md` §4.5).
//!
//! `ui` is the sole UI crate depending on `gpui-kit`. It consumes domain
//! models and services strictly through `core` and visual tokens through
//! `theme`.

pub mod app;
pub mod keymap;
pub mod platform;
pub mod shell;
pub mod theme;
pub mod util;
pub mod views;
pub mod widgets;
mod windows;

pub use app::{AppInit, AppState, CommandRegistry};
pub use shell::{BetterGitShell, main_window_options, open_main_window};
