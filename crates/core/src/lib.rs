//! Core domain model, commit graph layout engine, ports, use cases, and string catalog for Better Git.
//!
//! `core` has zero UI, storage-driver, or git-library dependencies so it
//! can be exercised in unit tests or reused across alternative frontends.

pub mod cancel;
pub mod error;
pub mod event;
pub mod graph;
pub mod i18n;
pub mod model;
pub mod op;
pub mod port;
pub mod service;
pub mod shared;

pub use cancel::CancellationToken;
pub use error::{Error, Result};
pub use i18n::{I18n, Locale};