use super::*;
use crate::cargo::Dependency;

fn dep(name: &str, kind: Option<&str>) -> Dependency {
    Dependency {
        name: name.into(),
        kind: kind.map(str::to_owned),
    }
}

fn package(name: &str, dependencies: Vec<Dependency>) -> Package {
    Package {
        name: name.into(),
        license: Some("MIT".into()),
        dependencies,
    }
}

fn valid_workspace() -> Vec<Package> {
    vec![
        package("core", vec![]),
        package("theme", vec![]),
        package("git", vec![dep("core", None)]),
        package("store", vec![dep("core", None)]),
        package(
            "ui",
            vec![
                dep("core", None),
                dep("theme", None),
                dep("gpui-kit", None),
                dep("git", Some("dev")),
                dep("store", Some("dev")),
            ],
        ),
        package(
            "app",
            vec![
                dep("core", None),
                dep("git", None),
                dep("store", None),
                dep("theme", None),
                dep("ui", None),
                dep("gpui-kit", None),
            ],
        ),
    ]
}

#[test]
fn accepts_valid_architecture() {
    let cores = gpui_cores("gpui-pre v0.3.16\ngpui-kit v0.13.0\ngpui-pre v0.3.16 (*)\n");
    assert_eq!(cores, BTreeSet::from(["gpui-pre v0.3.16".to_owned()]));
    assert!(validate(&valid_workspace(), &cores).is_empty());
}

#[test]
fn ui_adapters_are_dev_only() {
    let ui = package("ui", vec![dep("store", None), dep("git", Some("build"))]);
    let mut violations = Vec::new();
    check_package(&ui, &mut violations);
    assert_eq!(violations.len(), 2);
    assert!(violations[0].contains("normal dependency `ui` -> `store`"));
    assert!(violations[1].contains("build dependency `ui` -> `git`"));
}

#[test]
fn rejects_gpui_in_core() {
    let core = package(
        "core",
        vec![
            dep("gpui", None),
            dep("gpui-kit", Some("dev")),
            dep("gpui_component", Some("build")),
            dep("gpuitable", None),
        ],
    );
    let mut violations = Vec::new();
    check_package(&core, &mut violations);
    assert_eq!(violations.len(), 3);
    assert!(violations.iter().all(|v| v.contains("UI-independent")));
}

#[test]
fn reports_missing_members_and_incorrect_licenses_together() {
    let mut packages = valid_workspace();
    packages.retain(|p| p.name != "theme");
    packages
        .iter_mut()
        .find(|p| p.name == "git")
        .unwrap()
        .license = None;
    let violations = validate(&packages, &BTreeSet::new());
    assert_eq!(violations.len(), 2);
    assert!(violations[0].contains("crate `git` must declare"));
    assert!(violations[1].contains("missing required workspace crate `theme`"));
}

#[test]
fn rejects_multiple_gpui_instances() {
    for tree in [
        "gpui v0.3.0\ngpui-pre v0.3.16 (*)",
        "gpui-fast v1\ngpui-fast v2",
    ] {
        let violations = validate(&valid_workspace(), &gpui_cores(tree));
        assert_eq!(violations.len(), 1);
        assert!(violations[0].contains("multiple GPUI core packages"));
    }
}
