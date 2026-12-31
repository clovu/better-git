# Workspace tasks

Start in [main.rs](src/main.rs) for command dispatch. The Cargo alias lives in
[.cargo/config.toml](../.cargo/config.toml). Run `cargo test -p xtask` for the
rule, build output and CLI tests.

## Architecture checks

`cargo xtask check-arch` uses two views of the workspace. [cargo.rs](src/cargo.rs)
reads declared dependencies from Cargo metadata and the active normal/build graph
from Cargo tree. [arch.rs](src/arch.rs) applies the [dependency rules](../docs/02-architecture.md#32-dependency-rules)
to declarations, including dev dependencies. Only the active graph counts toward
the single GPUI core check.

## Packaging

`cargo xtask bundle-mac` starts in [bundle/macos.rs](src/bundle/macos.rs). It
checks the options and host before calling [build_release](src/bundle.rs).
The build returns the workspace version and the executable path reported by
Cargo. [bundle.sh](macos/bundle.sh) assembles and signs the app, creates the
DMG unless `--app-only` was requested, and publishes verified artifacts in
`bundle/` beside the executable.

For another platform, register its command in `main.rs` and add a sibling of
`bundle/macos.rs`. Reuse `build_release` and keep host checks, packaging tools,
formats and signing in the platform implementation. The shared build has no
shell requirement.
