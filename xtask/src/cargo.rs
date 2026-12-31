//! Cargo queries used by workspace tasks. Diagnostics go straight to the terminal.

use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct Package {
    pub name: String,
    pub license: Option<String>,
    pub dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
pub(crate) struct Dependency {
    pub name: String,
    pub kind: Option<String>,
}

pub(crate) fn workspace_packages(root: &Path) -> Result<Vec<Package>> {
    #[derive(Deserialize)]
    struct Metadata {
        packages: Vec<Package>,
    }

    // --no-deps returns just workspace members, with all declared dependencies.
    let stdout = run(root, "metadata", &["--format-version", "1", "--no-deps"])?;
    let metadata: Metadata =
        serde_json::from_slice(&stdout).context("invalid `cargo metadata` JSON")?;
    Ok(metadata.packages)
}

pub(crate) fn active_dependency_tree(root: &Path) -> Result<String> {
    let stdout = run(
        root,
        "tree",
        &["--workspace", "--edges", "normal,build", "--prefix", "none"],
    )?;
    String::from_utf8(stdout).context("invalid UTF-8 in `cargo tree` output")
}

pub(crate) fn run(root: &Path, command: &str, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("cargo")
        .current_dir(root)
        .arg(command)
        .args(args)
        .stderr(Stdio::inherit())
        .output()
        .with_context(|| format!("failed to invoke `cargo {command}`"))?;
    ensure!(
        output.status.success(),
        "`cargo {command}` failed ({})",
        output.status
    );
    Ok(output.stdout)
}
