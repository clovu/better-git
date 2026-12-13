# M2 acceptance — 2026-12-13

The daily commit loop is implemented. Tests create temporary repositories, not commits on the developer's branch.

| Roadmap check | Evidence |
| --- | --- |
| Commit Grove's own changes | `shell::acceptance::changes_window` renders the Grove shell in a GPUI test window, loads three Grove source files, toggles Tree with a user chord, folds and expands a directory, Shift-selects the files, stages with Space, types a summary and submits with ⌘Enter. Git verifies the subject and a committed blob. `grove_commits_its_own_sources_in_an_isolated_repository` separately stages and commits a source snapshot through the services. |
| Partial staging | `crates/grove-git/tests/changes.rs` exercises hunk and line operations, patch boundaries, line endings, renames, stale selections, conflicts, discard, undo, index contention and hooks. |
| External change within 100 ms | Five local macOS debug runs measured 40.7–43.9 ms from a new working-tree file to a completed headless frame in the small fixture. Native notifications cross a test-only channel because GPUI's deterministic test executor requires wakeups on its own thread. The same test drags the new file to Staged and checks its index contents. This is not a GPU presentation or large-repository latency guarantee. |
| Git Output | The UI test checks stage and commit records. Adapter tests cover success, failures, hook output and credential redaction. Failed retries are recorded separately. |

## Reproduce

```sh
cargo fmt --all -- --check
git diff --check
cargo xtask check-arch
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo test -p grove-ui --locked --offline --lib changes_window -- --nocapture
cargo run --locked --offline -p grove-app -- --smoke-check
```

A fresh installation needs to fetch the locked dependencies, including the GPUI test-support dependencies, before using `--offline`.

## Native macOS checks not covered by the test window

- Open a disposable repository. Exercise the File menu against installed Terminal, editor and Finder applications; verify Copy Repository Path in another app.
- Review and cancel a mixed-file Discard prompt. Check that no files changed. Confirm only in a disposable repository. Check the signing prompt with a locally configured signing provider if available.
- Check physical display latency on a large repository, including a branch switch and rapid editor saves. The automated timing above covers a small working tree and a headless frame only.

Settings are scoped to M2. Remote workflows remain in M3; broader settings and cache management are not part of this acceptance run.
