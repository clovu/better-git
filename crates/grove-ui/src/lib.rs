//! GPUI user interface crate for Grove (`docs/02-architecture.md` §4.5).
//!
//! `grove-ui` is the sole UI crate depending on `gpui-kit`. It consumes domain
//! models and services strictly through `grove-core` and visual tokens through
//! `grove-theme`.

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
pub use shell::{GroveShell, main_window_options, open_main_window};
