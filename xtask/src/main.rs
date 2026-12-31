//! Workspace tasks. See .cargo/config.toml for the `cargo xtask` alias.

mod arch;
mod bundle;
mod cargo;

use std::env;
use std::path::Path;

use anyhow::{Result, bail};

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives one level below the workspace root");
    let args: Vec<_> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("check-arch") => arch::check(root),
        Some("bundle-mac") => bundle::macos::run(root, &args[1..]),
        _ => bail!("usage: cargo xtask check-arch | bundle-mac [--app-only]"),
    }
}
