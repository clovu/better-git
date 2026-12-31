//! Each platform validates its options and host before requesting a release.
//! Use Cargo's reported path so custom target directories and triples work.

pub(crate) mod macos;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::cargo;

const BINARY: &str = "better-git";

struct Release {
    executable: PathBuf,
    version: &'static str,
}

fn build_release(root: &Path) -> Result<Release> {
    let stdout = cargo::run(
        root,
        "build",
        &[
            "--locked",
            "--release",
            "-p",
            "app",
            "--bin",
            BINARY,
            "--message-format=json-render-diagnostics",
        ],
    )
    .context("release build failed")?;

    Ok(Release {
        executable: find_executable(&stdout)?,
        version: env!("CARGO_PKG_VERSION"),
    })
}

fn find_executable(stdout: &[u8]) -> Result<PathBuf> {
    let messages = serde_json::Deserializer::from_slice(stdout).into_iter::<serde_json::Value>();
    for message in messages {
        let message = message.context("invalid `cargo build` JSON")?;
        if message["reason"] != "compiler-artifact" || message["target"]["name"] != BINARY {
            continue;
        }
        if let Some(path) = message["executable"].as_str() {
            return Ok(PathBuf::from(path));
        }
    }
    bail!("Cargo did not report the {BINARY} executable")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_reported_binary_path() {
        let messages = br#"
            {"reason":"compiler-artifact","target":{"name":"other"},"executable":"wrong"}
            {"reason":"compiler-artifact","target":{"name":"better-git"},"executable":null}
            {"reason":"compiler-artifact","target":{"name":"better-git"},"executable":"custom dir/triple/release/better-git.exe"}
            {"reason":"build-finished","success":true}
        "#;
        assert_eq!(
            find_executable(messages).unwrap(),
            Path::new("custom dir/triple/release/better-git.exe")
        );
    }

    #[test]
    fn fails_when_cargo_reports_no_executable() {
        let messages = br#"{"reason":"build-finished","success":true}"#;
        let err = find_executable(messages).unwrap_err();
        assert!(err.to_string().contains("better-git executable"));
    }
}
