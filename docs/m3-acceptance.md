# M3 acceptance — branches and sync

**macOS · M3 roadmap acceptance passed with existing keyring-backed authentication.**

The [M3 workflow map](m3-workflow-map.md) connects each requirement to its UI entry point, repository effects, implementation and tests. Of the four [roadmap criteria](05-roadmap.md#m3-branches-and-sync), conflict recovery, force-with-lease and fetch cancellation have local evidence. The [private remote check](#private-remote-acceptance) used a disposable GitHub repository and two independent clones.

## Reproduce

From the workspace root, with the dependencies cached:

```sh
cargo fmt --all -- --check
cargo xtask check-arch
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
git diff --check
```

The final local run passed formatting, the architecture check (six crates), Clippy with warnings denied, **116 workspace tests** and the whitespace check. These are not 116 manual scenarios. The GPUI tests use real windows in the test harness and real Git adapters, separate from the native app run below.

To repeat the highest-risk paths without a hosting account:

```sh
cargo test --locked --offline -p ui publish_after_divergence
cargo test --locked --offline -p ui shell::acceptance
cargo test --locked --offline -p git --test changes sync::
cargo test --locked --offline -p git --lib submodule_counts_agree
```

## Native end-to-end run

The macOS app ran with an isolated home, disposable working copies and local bare remotes. Mouse and keyboard actions drove the app. Screenshots and the accessibility tree checked visible state; Git independently checked repository state. The terminal supplied edits and a second contributor. All short IDs in this section refer to **fixture commits**, not changes to Better Git.

| Step in Better Git | Observed result |
| --- | --- |
| Welcome → Clone into `daily client` | The new tab opened `main` tracking `origin/main` at `89506f7`. |
| Edit `src/item.txt` and add `docs/release.md` externally. Use Tree, Stage All in each group, then show the staged group in Diff. | The preview contained both files, including the file under the collapsed directory. |
| Enter `Document client update` → Commit & Push → review `origin/main` → Cancel. | Local HEAD was `8bc4955`, one ahead, with a clean worktree. The bare remote still pointed to `89506f7`. |
| A second client pushes a competing edit to the same line at `d4b1468`. Sync → Push → Proceed. | Git refused the non-fast-forward update. The window showed `main ↑1 ↓1`; the local commit survived. |
| Sync → Pull → Merge → Proceed. In Resolve, show base, choose Right, undo, choose Both, then Apply and mark resolved. | Better Git displayed the merge in progress and blocked Continue until the index was resolved. Continue produced a merge and the branch showed `↑2`. |
| Sync → Push → Proceed. Restart and inspect History. | The four commits were visible. HEAD, the upstream and the bare remote's `main` all pointed to `557b39b`. Its parents were `8bc4955` and `d4b1468`, in that order. |

`git show HEAD:src/item.txt` returned `start`, `from client`, `from team`, `end` on separate lines. The new document survived. `git status --porcelain` and `git ls-files -u` were empty, `MERGE_HEAD` was absent, and `git fsck --full` exited successfully on both ends (one dangling local tree). The [two-client GPUI regression](../crates/ui/src/shell/acceptance/publish.rs) repeats the rejection, conflict, staged result, parent order and republish checks with a fresh fixture.

### Native follow-up checks

| Issue | Retest and independent check |
| --- | --- |
| Switching remotes reused an unrelated branch name. | Start on `editor` tracking `origin/review/jane`. Select `fork` in Sync: both default targets become `editor`, not `review/jane`. `sync_remote_destinations` also covers selecting a non-current Push source with its own upstream and returning to the original remote. |
| Detached HEAD lacked a direct recovery action. | Detach at `d4b1468`, restart, highlight `89506f7`, then use the status bar to create and switch to `preserved`. Git confirmed `preserved` pointed to `d4b1468`. |
| Review did not reveal conflicts when Changes was already open. | Start an external merge, collapse Conflicted, focus the composer and enter `keep draft`. Review expanded `src/item.txt` and focused the list. Pressing `2` left the draft unchanged. Both → Apply → Continue produced `38a47d4` with parents `a8522fe` and `d4b1468`. The worktree was clean and the draft survived. |
| A submodule was missing from the combined preview and totals. | Clone with submodules into `nested client`. With local file transport allowed only for this fixture, `git submodule status --recursive` showed `vendor/library` at `a64e636` and its nested `deps/leaf` at `f182da6`. The leaf file matched the source. History displayed both paths and `+4` for the root commit, matching Git. |
| Grouped hunk navigation skipped the pointer. | Stage a 70-line text file and a pointer update. Staged → Show All Files displayed two hunks, `+71 / −1`, matching `git diff --cached --numstat`. `F7` reached the old and new pointers; `⇧F7` returned to line one. The single-file card showed `a64e636 → 9ee2d17` and restricted staging to file level. |

## Additional automated and earlier native evidence

Named tests below were rerun in the workspace suite. The earlier native checks are retained for context; they are not additional steps in the two-client run.

| Area | Check | Result |
| --- | --- | --- |
| Branch sidebar | `branch_tree_window`, `branch_actions_window`; try switching with an untracked file in the native app | Nested names, filtering, tracking and edit preservation verified. Review Changes stayed on the old branch and displayed the untracked file. |
| Merge and rebase | `integration_window` and `changes/branches.rs`; create diverged edits to the same file | Both operations enter recovery. Cancelled abort preserves the operation; confirmed abort restores the original HEAD. Two-block merge resolved out of order, staged and committed. |
| Native merge | Open Resolve, show base, choose right then left, undo, choose Both, apply and continue | Continue was blocked with markers present. Final `git rev-list --parents -1 HEAD` had two parents; the resulting file contained `start`, `current`, `incoming`, `end` on separate lines. Worktree clean. |
| History | `revision_actions_window`, `compare_and_reset_matrix`, `ordered_replay_detach_and_recover` | Ordered replay, multi-select revert, comparison, detached checkout, branch recovery, reset modes and cancellation covered. |
| Sync | `sync_window`, `changes/sync.rs`; publish `topic` as `origin/test/topic` from main in the native app | Local bare remote OID matched topic. Main stayed checked out. Non-fast-forward and stale force leases rejected despite prefetch. Failed Commit & Push retained the local commit. |
| Cancellation | `cancel_live_fetch_preserves_refs_and_cleans_up` | Wait for a delayed upload-pack to start, cancel the group, compare refs and status, fetch again and run `git fsck`. |
| Welcome | Earlier native Initialize and Clone into separate paths containing spaces | First tab showed unborn HEAD. Second tab's HEAD matched the source. The nested checkout was exercised separately above. |
| Quick Open | Native `⌘P` with `rl26`, `tpc`, `fle` | Matched tag `release-2026`, branch `topic` and file `file`. Topic history showed two commits without moving HEAD. External editor launch depends on local settings. |

## Private remote acceptance

### HTTPS clone and credential reuse

- Cloned an empty private GitHub repository from Welcome. History showed unborn HEAD and zero commits. Sync → Fetch succeeded before and after restarting the native app (exit 0, 2015 ms and 1850 ms). No new login was required.
- The isolated Git configuration used GitHub CLI as its credential helper. The CLI reported keyring storage. This verifies reuse of an existing login, not first-time storage or standalone `osxkeychain` behavior.
- Git Output showed the fetch command, time, status and duration without arguments or server output. Checks of the application and launcher logs found no GitHub token prefixes, URL userinfo, authorization headers or password/passphrase markers.

### Publish, pull and verify over two transports

1. Initialized `main` with only a README (`b1be2d6`). In Better Git, selected Push & Track over HTTPS for a new topic branch. The confirmation named the local tip and matching destination. The second clone fetched `16df185` and pushed `14de201` back to the topic.
2. Better Git preselected the tracked branch. Pull → Fast-forward only advanced HEAD to `14de201`. Git Output showed push and pull exiting 0 in 3636 ms and 2554 ms, without remote arguments or server output. Both copies of `sync.txt` matched.
3. Port 22 was unavailable. Used SSH on `ssh.github.com:443` with strict verification against GitHub's published ED25519 host key in a temporary known-hosts file. Better Git showed ↑1 before Push and cleared it afterwards. The HTTPS peer fast-forwarded to `01819c6`, matching Better Git's HEAD and upstream. Files matched, both worktrees were clean and both passed `git fsck`.
4. Rechecked both logs after the writes; no credential markers were found. Deleted the topic via CLI with a lease on the verified tip. `git ls-remote` showed only `main` and HEAD at `b1be2d6`.

**Coverage limits.** Existing credentials avoided a fresh login. First-time Keychain storage and cancellation of a protected-key passphrase prompt remain unverified. The desktop automation session disconnected during SSH fetch cancellation; the cancellation criterion relies on the controlled live-fetch regression above, not that UI attempt.

An interrupted push may already have reached the remote: fetch before retrying.

## Scope notes

- Remote rename requires server-side atomic push. Local upstream settings are not rewritten. Choose the new upstream after renaming.
- Merge review is for bounded regular UTF-8 text. Use external tools for binary, delete/modify and unsupported conflicts. Git combines non-conflicting edits before the editor opens. The fully virtualized, block-aligned M5 design is not part of this acceptance.
- A squash stages the result without a merge commit. Resolve any conflicts, then commit normally; Git does not create `MERGE_HEAD` for a squash.
