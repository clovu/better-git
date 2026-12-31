use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, ensure};

use super::{Release, build_release};

pub(crate) fn run(root: &Path, args: &[String]) -> Result<()> {
    ensure!(
        args.is_empty() || args == ["--app-only"],
        "usage: cargo xtask bundle-mac [--app-only]"
    );
    ensure!(cfg!(target_os = "macos"), "bundle-mac requires macOS");

    let release = build_release(root)?;
    package(root, &release, args)
}

fn package(root: &Path, release: &Release, args: &[String]) -> Result<()> {
    let status = Command::new("/bin/bash")
        .current_dir(root)
        .arg("xtask/macos/bundle.sh")
        .arg(&release.executable)
        .arg(release.version)
        .args(args)
        .status()
        .context("failed to run xtask/macos/bundle.sh")?;
    ensure!(status.success(), "macOS packaging failed ({status})");
    Ok(())
}
