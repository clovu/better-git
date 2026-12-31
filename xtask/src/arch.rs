//! Dependency boundaries in docs/02-architecture.md §3.2.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Result, bail};

use crate::cargo::{self, Package};

#[cfg(test)]
mod tests;

const WORKSPACE_CRATES: &[&str] = &["core", "git", "store", "theme", "ui", "app"];

pub(crate) fn check(root: &Path) -> Result<()> {
    let packages = cargo::workspace_packages(root)?;
    let cores = gpui_cores(&cargo::active_dependency_tree(root)?);
    let violations = validate(&packages, &cores);
    if !violations.is_empty() {
        eprintln!(
            "Architecture check failed with {} violation(s):",
            violations.len()
        );
        for violation in violations {
            eprintln!("  - {violation}");
        }
        bail!("architecture boundary check failed");
    }

    println!(
        "Architecture check passed ({} workspace crates verified, GPUI core: {cores:?}).",
        WORKSPACE_CRATES.len(),
    );
    Ok(())
}

// Only the resolved normal/build graph determines which GPUI cores are active.
fn gpui_cores(tree: &str) -> BTreeSet<String> {
    let mut cores = BTreeSet::new();
    for line in tree.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(version)) = (parts.next(), parts.next())
            && matches!(name, "gpui" | "gpui-pre" | "gpui-fast")
        {
            cores.insert(format!("{name} {version}"));
        }
    }
    cores
}

fn validate(packages: &[Package], cores: &BTreeSet<String>) -> Vec<String> {
    let mut violations = Vec::new();
    for &name in WORKSPACE_CRATES {
        match packages.iter().find(|pkg| pkg.name == name) {
            Some(package) => check_package(package, &mut violations),
            None => violations.push(format!("missing required workspace crate `{name}`")),
        }
    }
    if cores.len() > 1 {
        violations.push(format!(
            "multiple GPUI core packages detected in active dependency graph: {cores:?}"
        ));
    }
    violations
}

fn check_package(package: &Package, violations: &mut Vec<String>) {
    let name = package.name.as_str();
    if package.license.as_deref() != Some("MIT") {
        violations.push(format!(
            "crate `{name}` must declare `license = \"MIT\"` (found {:?})",
            package.license
        ));
    }

    for dep in &package.dependencies {
        let dependency = dep.name.as_str();
        let kind = dep.kind.as_deref().unwrap_or("normal");
        let allowed = allowed_dependencies(name, kind);
        if WORKSPACE_CRATES.contains(&dependency) && !allowed.contains(&dependency) {
            violations.push(format!(
                "forbidden {kind} dependency `{name}` -> `{dependency}` (allowed: {allowed:?})"
            ));
        }
        if !matches!(name, "ui" | "app") && is_ui_framework(dependency) {
            violations.push(format!(
                "crate `{name}` must remain UI-independent, but depends on `{dependency}`"
            ));
        }
    }
}

fn allowed_dependencies(name: &str, kind: &str) -> &'static [&'static str] {
    match name {
        "git" | "store" => &["core"],
        "ui" if kind == "dev" => &["core", "theme", "git", "store"],
        "ui" => &["core", "theme"],
        "app" => &["core", "git", "store", "theme", "ui"],
        _ => &[],
    }
}

fn is_ui_framework(name: &str) -> bool {
    name == "gpui" || name.starts_with("gpui-") || name.starts_with("gpui_")
}
