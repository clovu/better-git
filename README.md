# Better Git

A keyboard-first, professional Git client for heavy Git users. Built with Rust and gpui, MIT licensed.

> **Status: M3 — roadmap acceptance passed on macOS.** Private HTTPS and SSH sync were verified with existing credentials. See the [workflow map](docs/m3-workflow-map.md) and [acceptance record](docs/m3-acceptance.md).

**History** places the commit graph beside the inspector, with the diff below both. Select a reference to filter history without checking out a branch. **Changes** keeps files and the commit composer together on the left, with a full-height preview on the right. Drag a separator to resize a pane. The branch sidebar starts collapsed in Changes and in narrow History windows.

Press `1`–`5` to focus branches, list, inspector/composer, diff or Git Output. Use `⌥⌘1`, `⌥⌘3` and `⌥⌘4` to toggle branches, details or preview. Git Output shares the preview area; press `4` to return to the diff.

Press **⌘K** to open the commit composer and **⌘Enter** to submit. **Amend** (⌘⇧A) includes staged changes; **Reword** changes only the previous commit message. Both require confirmation. Sign-off adds a `Signed-off-by` trailer, independent of Git signing. Better Git uses your Git hooks and signing configuration and shows failures below the editor.

Open a repository with `⌘O`, click Changes and press `2` to focus the file list. Use `↑` / `↓` to select a file, `Space` to stage or unstage the whole file, and `⌘R` to force a refresh. A partially staged file appears in both groups.

For partial staging, press `Enter` from the file list to focus the diff. Choose **Unstaged** to stage or **Staged** to unstage. Use `F7` / `⇧F7` or the right-hand ruler to navigate hunks. Drag line numbers to select lines, then press `Space` or use the labeled toolbar button. With no lines selected, this acts on the indicated hunk. Split view selects just one side; use Unified view to include both sides of a replacement. All and whitespace-filtered previews are read-only. Git Output records index writes.

### Working with several files

- Switch between **Tree** and **Flat**. Click a directory to collapse it. `⌘`-click toggles individual files; `Shift`-click selects a range of visible rows. `Space` or the toolbar stages or unstages the selection. Do not mix staged and unstaged rows in one action. Drag files onto the **Staged** or **Unstaged** heading to move them.
- Right-click untracked files and choose **Add to .gitignore…** to preview literal, root-relative rules. **File → Edit .gitignore…** also works without a selection. Better Git checks for external edits before replacing the file and rejects symlinks.
- **Commit Template** reads Git's `commit.template`. **Recent Messages** offers the last ten first-parent commits. Both insert into an empty new-commit draft without replacing your work.
- In **Git Output**, click an entry to expand or collapse output, right-click to copy the redacted command, or choose **Failures Only**. The log records repository Git writes, not libgit2 reads or non-Git file edits.

### Settings and repository tools

Use the File menu or `⌘⇧P` for **Open in Terminal**, **Open in Editor**, **Reveal in Finder** and **Copy Repository Path**. `⌘,` opens Appearance, Git, Diff, Key Bindings and Advanced settings. The macOS application names can also be edited as `git.terminal` and `git.editor` in `settings.toml`.

**Settings → Git → GitHub avatars in History** is off by default. When enabled for GitHub repositories or repositories without a remote, Better Git looks up visible authors, co-authors and committers using their commit email or GitHub noreply ID. The list and inspector share an in-memory cache, including failed lookups, until Better Git quits.

Open `keymap.json` from Key Bindings. On macOS, new installations store it in `~/Library/Application Support/Better Git/`. Existing Grove installations can continue using their [application data directory](docs/04-storage-model.md#2-file-locations). Restart Better Git after editing. Later entries take precedence in the same context, `null` unbinds a key, and an invalid file leaves defaults in place. For example:

```json
{
  "bindings": [
    { "key": "ctrl-g t", "action": "better_git::ToggleFileTree", "context": "ChangesList && !Input" },
    { "key": "cmd-k", "action": null }
  ]
}
```

### Branches, merge and sync

- Welcome offers **Initialize** and **Clone**, including recursive submodules. Use `⌘P` to find branches, tags or tracked files. Choosing a ref changes the history filter, not the checkout.
- Use the branch **…** menu to switch, track, compare, merge or rebase. Use **Actions…** in History for reset, detached checkout, branch creation, cherry-pick and revert. `⌘`-click selects multiple commits.
- While detached, use **Create Branch…** in the status bar to keep the current tip. This works in either workspace, even when a different commit is selected in History.
- During a conflict, click **Review** to reveal the first unresolved file and focus the file list. This also works with a collapsed Changes tree and leaves the commit draft intact.
- In Changes, **Resolve…** opens read-only sides and an editable center. Inspect the base, navigate with `F7` / `⇧F7`, choose a side or combine in either order, then **Apply and mark resolved**. Continue the operation when all conflicts are staged. During a rebase the target branch is on the left.
- Click the **Sync** cloud icon between Quick Open and Refresh. **Fetch** updates one or all remotes, optionally pruning stale tracking refs. **Pull** brings the named branch into the current branch using the selected strategy. Use **Remotes** to add a remote, change its URL or remove it. If none exists, Sync opens Add Remote first.
- **Push** lets you choose a local branch, edit its remote destination and optionally set the upstream. **More** contains Push All Tags, Force Push with Lease and Delete Remote Branch. Push fetches first, but force and delete use the remote tip from review, not the value after that fetch. **Commit & Push** commits locally first, then opens Push. Cancelling or failing the push does not undo the commit.
- Settings → Git controls fetch on open, pruning and preferred pull strategy. Git's configured credential helper and SSH agent handle authentication. Never embed passwords or tokens in URLs.

### Live refresh

Each open tab watches its own working tree and Git metadata. Changes and the selected diff refresh after saves or external staging. Branch switches, commits and ref updates also refresh History. Linked worktrees share ref updates but keep their own HEAD and index. Better Git reacts to the first edit immediately and groups follow-up notifications after 50 ms of quiet, preserving drafts and unchanged diff selections. If watching is unavailable, the status bar shows a warning and `⌘R` still works.

### Discard and undo

- **Discard** (`⌫`) requires confirmation. In the file list it restores the selected unstaged file from the index, or permanently deletes one untracked file. In the unfiltered **Unstaged** diff it reverses only the selected lines or indicated hunk. Removing all lines of an untracked file deletes it. Staged changes are kept. Symlinks, oversized working files and conflicts are excluded.
- **Batch discard** checks all selected files before writing. For a mixed selection, Better Git runs `git restore` first and `git clean` second. These commands are not one atomic transaction. Check Git Output if either fails.
- **Undo Last Commit** in the commit composer moves the current local branch to its parent after confirmation. It leaves the index and working files intact, so the difference between the parent and the index is staged. Existing drafts are preserved; an empty draft receives the undone message. Remote branches do not move. Undo requires a single available parent and is disabled on detached HEAD, root commits, merges and during Git operations.
- **Undo Last Commit cannot recover discarded edits.** Review the path and scope before confirming. Refresh with `⌘R` if an external change invalidates a preview.

## Quick start

```sh
cargo xtask check-arch
cargo test --workspace
cargo run -p app
```

See the [M2 acceptance notes](docs/m2-acceptance.md) for the isolated commit and live-refresh checks.

### Package for macOS

On macOS with the Rust toolchain and Xcode command line tools installed, run

```sh
cargo xtask bundle-mac              # Release app and compressed disk image
cargo xtask bundle-mac --app-only   # Skip disk image creation
```

The default output directory is `target/release/bundle/`. Open `Better Git.app` directly or mount `Better-Git-<version>-<arch>.dmg` and drag the app to Applications. The build targets the host architecture by default and uses the workspace version.

The app uses an ad hoc signature for local testing. Public distribution still requires Developer ID signing and notarization. Better Git uses the host's Git installation.

### Project resources

- `assets/themes/` and `assets/locales/` contain the built-in palettes and translation catalogs. Rust embeds them at compile time.
- `crates/app/resources/` contains the 1024 × 1024 `app-icon.png` and the `macos/Info.plist` template. The macOS packaging task generates a multi-resolution ICNS from the PNG.
- `design/` holds the editable artwork. After editing `app-icon.pxd`, export the PNG to `crates/app/resources/app-icon.png` and rerun the packaging task.

## Why Better Git

Every existing client has a visible gap. We surveyed community discussions and mainstream products; the findings are in [docs/research](docs/research/pain-points.md).

| Gap | Better Git's answer |
|---|---|
| Electron clients stall on large repositories | Native Rust and GPU rendering; the commit graph and diffs are fully virtualized |
| Cluttered interfaces | One main layout with progressive disclosure |
| Weak keyboard support | Everything reachable from the keyboard, a command palette, configurable key bindings |
| Operations that feel unsafe | A reflog-based recovery center and a log of the git commands actually run |
| Subscriptions, accounts, telemetry | MIT licensed; no account, no telemetry |

## Documentation

| Document | Contents |
|---|---|
| [01 · Product requirements](docs/01-product-requirements.md) | Positioning, users, functional and non-functional requirements, open questions |
| [02 · Architecture](docs/02-architecture.md) | Crate layout, dependency rules, data flow, license compliance, decision records |
| [03 · UI / UX design](docs/03-ui-design.md) | Workspaces, Sync, theme, shortcuts and proposed workflows |
| [04 · Storage model](docs/04-storage-model.md) | SQLite connection rules, schema, preferences file, credentials |
| [05 · Roadmap](docs/05-roadmap.md) | Milestones, acceptance criteria, cut order, risks |
| [Research: pain points](docs/research/pain-points.md) | Pain point categories and the capability ranking |
| [Research: competitors](docs/research/competitors.md) | Features and interaction patterns of mainstream clients |
| [Research: technical feasibility](docs/research/tech-feasibility.md) | Evidence behind the choices of gpui, the Git engine, and storage |

Suggested reading order: 01 → 03 → 02 → 04 → 05.

## Tech stack

| Layer | Choice |
|---|---|
| Interface | gpui, gpui-kit |
| Domain logic | Plain Rust, independent of any UI framework |
| Git | git2 for reading, the git command line for writing |
| Storage | SQLite through rusqlite and sqlx |
| Theme | JSON theme files, light and dark, following the system by default |

Everything outside the interface layer is independent of gpui. Switching to another GUI framework later only requires rewriting the two interface crates.

## License

[MIT](LICENSE), Copyright © 2026 Clover You.

Dependency licenses and compliance rules are described in [02 · Architecture §9](docs/02-architecture.md#9-license-compliance).

## Contributing

During the design phase, feedback on the documents is welcome. Contribution guidelines will follow after M0.
