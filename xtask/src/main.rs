//! Workspace automation tasks, including `cargo xtask check-arch`.
//!
//! Enforces the one-way dependency matrix and single-GPUI rule defined in
//! `docs/02-architecture.md` §3.2 and §9.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

const WORKSPACE_CRATES: &[&str] = &[
    "grove-core",
    "grove-git",
    "grove-store",
    "grove-theme",
    "grove-ui",
    "grove-app",
];

const UI_FRAMEWORK_PREFIXES: &[&str] = &["gpui", "gpui-kit", "gpui-component", "gpui-base"];

#[derive(Debug, Deserialize)]
struct CargoMetadata {
    packages: Vec<Package>,
    workspace_members: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Package {
    id: String,
    name: String,
    license: Option<String>,
    dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, Deserialize)]
struct Dependency {
    name: String,
    kind: Option<String>,
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("check-arch") => check_arch(),
        Some(other) => bail!("unknown xtask subcommand `{other}` (expected `check-arch`)"),
        None => bail!("missing xtask subcommand (expected `check-arch`)"),
    }
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives one level below workspace root")
        .to_path_buf()
}

fn check_arch() -> Result<()> {
    let root = workspace_root();
    let output = Command::new("cargo")
        .arg("metadata")
        .arg("--format-version")
        .arg("1")
        .current_dir(&root)
        .output()
        .context("failed to invoke `cargo metadata`")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("`cargo metadata` failed:\n{stderr}");
    }

    let metadata: CargoMetadata =
        serde_json::from_slice(&output.stdout).context("failed to parse `cargo metadata` JSON")?;
    let active_gpui_cores = collect_active_gpui_cores(&root)?;

    let violations = validate_architecture(&metadata, &active_gpui_cores);
    if !violations.is_empty() {
        eprintln!(
            "Architecture check failed with {} violation(s):",
            violations.len()
        );
        for v in &violations {
            eprintln!("  - {v}");
        }
        bail!("architecture boundary check failed");
    }

    println!(
        "Architecture check passed ({} workspace crates verified, GPUI core: {:?}).",
        WORKSPACE_CRATES.len(),
        active_gpui_cores
    );
    Ok(())
}

fn collect_active_gpui_cores(root: &Path) -> Result<BTreeSet<String>> {
    let output = Command::new("cargo")
        .args([
            "tree",
            "--workspace",
            "--edges",
            "normal,build",
            "--prefix",
            "none",
        ])
        .current_dir(root)
        .output()
        .context("failed to invoke `cargo tree`")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("`cargo tree` failed:\n{stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_gpui_cores_from_tree(&stdout))
}

fn parse_gpui_cores_from_tree(tree_stdout: &str) -> BTreeSet<String> {
    let mut cores = BTreeSet::new();
    for line in tree_stdout.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(version)) = (parts.next(), parts.next())
            && matches!(name, "gpui" | "gpui-pre" | "gpui-fast")
        {
            cores.insert(format!("{name} {version}"));
        }
    }
    cores
}

fn allowed_internal_deps(crate_name: &str, is_dev: bool) -> &'static [&'static str] {
    match crate_name {
        "grove-core" => &[],
        "grove-theme" => &[],
        "grove-git" => &["grove-core"],
        "grove-store" => &["grove-core"],
        "grove-ui" if is_dev => &["grove-core", "grove-theme", "grove-git", "grove-store"],
        "grove-ui" => &["grove-core", "grove-theme"],
        "grove-app" => &[
            "grove-core",
            "grove-git",
            "grove-store",
            "grove-theme",
            "grove-ui",
        ],
        _ => &[],
    }
}

fn allows_gpui(crate_name: &str) -> bool {
    matches!(crate_name, "grove-ui" | "grove-app")
}

fn is_ui_framework_dep(dep_name: &str) -> bool {
    UI_FRAMEWORK_PREFIXES.iter().any(|prefix| {
        dep_name == *prefix
            || dep_name.starts_with(&format!("{prefix}-"))
            || dep_name.starts_with(&format!("{prefix}_"))
    })
}

fn validate_architecture(
    metadata: &CargoMetadata,
    active_gpui_cores: &BTreeSet<String>,
) -> Vec<String> {
    let mut violations = Vec::new();
    let member_ids: BTreeSet<&str> = metadata
        .workspace_members
        .iter()
        .map(String::as_str)
        .collect();

    let workspace_pkgs: BTreeMap<&str, &Package> = metadata
        .packages
        .iter()
        .filter(|pkg| member_ids.contains(pkg.id.as_str()))
        .map(|pkg| (pkg.name.as_str(), pkg))
        .collect();

    for &expected in WORKSPACE_CRATES {
        let Some(pkg) = workspace_pkgs.get(expected) else {
            violations.push(format!("missing required workspace crate `{expected}`"));
            continue;
        };

        if pkg.license.as_deref() != Some("MIT") {
            violations.push(format!(
                "crate `{expected}` must declare `license = \"MIT\"` (found {:?})",
                pkg.license
            ));
        }

        for dep in &pkg.dependencies {
            let is_dev = dep.kind.as_deref() == Some("dev");
            let dep_name = dep.name.as_str();

            if WORKSPACE_CRATES.contains(&dep_name) {
                let allowed = allowed_internal_deps(expected, is_dev);
                if !allowed.contains(&dep_name) {
                    let kind_label = dep.kind.as_deref().unwrap_or("normal");
                    violations.push(format!(
                        "forbidden {kind_label} dependency `{expected}` -> `{dep_name}` (allowed: {allowed:?})"
                    ));
                }
            }

            if is_ui_framework_dep(dep_name) && !allows_gpui(expected) {
                violations.push(format!(
                    "crate `{expected}` must remain UI-independent, but depends on `{dep_name}`"
                ));
            }
        }
    }

    // Enforce single active GPUI core instance across the resolved normal/build graph.
    if active_gpui_cores.len() > 1 {
        violations.push(format!(
            "multiple GPUI core packages detected in active dependency graph: {active_gpui_cores:?}"
        ));
    }

    violations
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single_gpui_core() -> BTreeSet<String> {
        BTreeSet::from(["gpui-pre v0.3.16".to_string()])
    }

    fn pkg(name: &str, deps: Vec<(&str, Option<&str>)>) -> Package {
        Package {
            id: format!("path+file:///{name}#0.1.0"),
            name: name.to_string(),
            license: Some("MIT".to_string()),
            dependencies: deps
                .into_iter()
                .map(|(n, k)| Dependency {
                    name: n.to_string(),
                    kind: k.map(str::to_string),
                })
                .collect(),
        }
    }

    fn valid_fixture() -> CargoMetadata {
        let packages = vec![
            pkg("grove-core", vec![]),
            pkg("grove-theme", vec![]),
            pkg("grove-git", vec![("grove-core", None)]),
            pkg("grove-store", vec![("grove-core", None)]),
            pkg(
                "grove-ui",
                vec![
                    ("grove-core", None),
                    ("grove-theme", None),
                    ("gpui-kit", None),
                    ("grove-store", Some("dev")),
                ],
            ),
            pkg(
                "grove-app",
                vec![
                    ("grove-core", None),
                    ("grove-git", None),
                    ("grove-store", None),
                    ("grove-theme", None),
                    ("grove-ui", None),
                    ("gpui-kit", None),
                ],
            ),
        ];
        let workspace_members = packages.iter().map(|p| p.id.clone()).collect();
        CargoMetadata {
            packages,
            workspace_members,
        }
    }

    #[test]
    fn accepts_valid_architecture() {
        let meta = valid_fixture();
        assert_eq!(
            validate_architecture(&meta, &single_gpui_core()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn rejects_ui_depending_on_store_normally() {
        let mut meta = valid_fixture();
        let ui = meta
            .packages
            .iter_mut()
            .find(|p| p.name == "grove-ui")
            .unwrap();
        ui.dependencies.push(Dependency {
            name: "grove-store".to_string(),
            kind: None,
        });
        let errs = validate_architecture(&meta, &single_gpui_core());
        assert!(
            errs.iter()
                .any(|e| e.contains("`grove-ui` -> `grove-store`"))
        );
    }

    #[test]
    fn rejects_gpui_in_core() {
        let mut meta = valid_fixture();
        let core = meta
            .packages
            .iter_mut()
            .find(|p| p.name == "grove-core")
            .unwrap();
        core.dependencies.push(Dependency {
            name: "gpui-kit".to_string(),
            kind: None,
        });
        let errs = validate_architecture(&meta, &single_gpui_core());
        assert!(errs.iter().any(|e| e.contains("UI-independent")));
    }

    #[test]
    fn rejects_multiple_gpui_instances() {
        let meta = valid_fixture();
        let cores = parse_gpui_cores_from_tree("gpui v0.3.0\ngpui-pre v0.3.16 (*)\n");
        let errs = validate_architecture(&meta, &cores);
        assert!(
            errs.iter()
                .any(|e| e.contains("multiple GPUI core packages"))
        );
    }
}
