use std::process::Command;

fn assert_rejected(args: &[&str], expected: &str) {
    // Invalid requests must fail before invoking Cargo or any packaging tools.
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        .env("PATH", "")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains(expected), "{stderr}");
}

#[test]
fn missing_or_unknown_command_shows_usage() {
    assert_rejected(&[], "usage: cargo xtask");
    assert_rejected(&["unknown"], "usage: cargo xtask");
}

#[test]
fn rejects_unknown_and_repeated_bundle_flags() {
    let usage = "usage: cargo xtask bundle-mac [--app-only]";
    assert_rejected(&["bundle-mac", "--unknown"], usage);
    assert_rejected(&["bundle-mac", "--app-only", "--app-only"], usage);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn rejects_macos_packaging_on_other_hosts() {
    assert_rejected(&["bundle-mac"], "bundle-mac requires macOS");
}
