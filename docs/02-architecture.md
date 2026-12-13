# 02 · Architecture

> Version 0.1 draft · 2026-12-11 · Status: under review
>
> Related documents: [Product requirements](01-product-requirements.md) · [UI design](03-ui-design.md) · [Storage](04-storage-model.md) · [Roadmap](05-roadmap.md)
> The code snippets in this document are interface sketches. They illustrate boundaries and data flow and are not the final implementation.

## 1. Goals and constraints

| ID | Goal | Source |
|---|---|---|
| G1 | UI and logic are separated. Switching GUI frameworks only requires rewriting the two interface crates | NFR-PLAT-02 |
| G2 | Modules have clear responsibilities and support secondary development | NFR-MAINT-04 |
| G3 | The main thread does no IO and no heavy computation | NFR-PERF-07 |
| G4 | Writes follow git's behavior exactly (hooks, signing, credentials, LFS) | NFR-REL-01, 02 |
| G5 | Dependency licenses are compatible with MIT | §9 |
| G6 | macOS first, without blocking other platforms | NFR-PLAT-01, 02 |

## 2. Technology choices

The evidence is in [Technical feasibility research](research/tech-feasibility.md).

| Area | Choice | Version | License | Rationale |
|---|---|---|---|---|
| UI framework | gpui | 0.3.x | Apache-2.0 | Requested by the user; GPU rendering, native Rust |
| Component library | gpui-kit | 0.13.x | Apache-2.0 | Provides Dock, Editor, Diff, Command, Tree, and more |
| Git reading | git2 | 0.21 | MIT OR Apache-2.0 | Complete and mature read APIs |
| Git writing | The system git command line | To be determined | — | The only implementation that guarantees hooks, signing, credentials, and LFS behave identically |
| Diff algorithm | imara-diff | 0.2 | Apache-2.0 | Myers and Histogram; used by gitoxide |
| Syntax highlighting | Bundled with gpui-kit | — | — | Reuse the component library instead of adding another |
| Storage writes and migrations | sqlx | 0.9 | MIT OR Apache-2.0 | Migrations and asynchronous queries |
| Storage synchronous reads | rusqlite | 0.44 | MIT | Synchronous reads on the startup path |
| Fuzzy matching | nucleo | 0.5 | MPL-2.0 | gpui-kit's Command only does substring matching |
| File watching | notify | 9 | CC0-1.0 | Cross-platform; uses FSEvents on macOS |
| Standard directories | directories | 6 | MIT OR Apache-2.0 | Configuration, data, and log directories |
| Serialization | serde, serde_json, toml, toml_edit | — | — | Themes, key bindings, settings |
| Errors | thiserror, anyhow | — | — | thiserror in libraries, anyhow in the application |
| Logging | tracing | 0.1 | — | — |
| Testing | insta, tempfile, criterion | — | — | Snapshots, temporary repositories, benchmarks |

Additional conventions:

- **Only one instance of gpui may exist.** Its version is declared once in `workspace.dependencies`, and every crate refers to it with `gpui = { workspace = true }`. How gpui and gpui-kit are paired is settled in M0.
- **All dependency versions are declared in the workspace root.** A crate's `Cargo.toml` only says `workspace = true`.
- **sqlx runs with default features off**, enabling only `sqlite`, `migrate`, and one runtime feature. The default is `runtime-smol`, which shares its lineage with gpui's executor; `runtime-tokio` is the fallback. Whether sqlx can work directly with gpui's executor is verified in M1.
- **The minimum git version** is settled in M3. It should be no lower than 2.38 so that `git merge-tree --write-tree` can be used for conflict previews. The version is detected at runtime; when it is too old, Grove degrades and explains.

## 3. Overall structure

### 3.1 Crates

```
┌─────────────────────────────────────────────────────────────┐
│                          grove-app                          │
│        Composition root: startup, wiring, menus, CLI        │
└───────┬──────────────────────┬──────────────────────┬───────┘
        │                      │                      │        
        ▼                      ▼                      ▼        
┌───────────────┐   ┌──────────────────────┐   ┌──────────────┐
│   grove-git   │   │       grove-ui       │   │ grove-store  │
│  Git adapter  │   │ Views, widgets,      │   │   Storage    │
│               │   │ theme bridge         │   │   adapter    │
└───────┬───────┘   └──────────┬───────────┘   └──────┬───────┘
        │                      │                      │        
        │             ┌────────┴────────┐             │        
        │             ▼                 │             │        
        │      ┌──────────────┐         │             │        
        │      │ grove-theme  │         │             │        
        │      │ Theme tokens │         │             │        
        │      └──────────────┘         │             │        
        ▼                               ▼             ▼        
┌─────────────────────────────────────────────────────────────┐
│                          grove-core                         │
│          Domain model · use cases · ports (traits)          │
└─────────────────────────────────────────────────────────────┘```

| Crate | Responsibility | Depends on |
|---|---|---|
| `grove-core` | Domain model, use cases, port definitions, commit graph layout algorithm | No internal dependencies |
| `grove-git` | Implements the git ports: git2 reads, command-line writes, file watching | core |
| `grove-store` | Implements the storage ports: SQLite, the preferences file, paths | core |
| `grove-theme` | Theme token types, built-in themes, JSON loading and validation | No internal dependencies |
| `grove-ui` | The entire interface: window skeleton, views, widgets, theme bridge, key bindings | core, theme, gpui, gpui-kit |
| `grove-app` | Composition root: initialization, wiring the adapters, the macOS menu, command-line arguments | All |

### 3.2 Dependency rules

| Dependent ↓ · Dependency → | core | git | store | theme | ui | gpui |
|---|---|---|---|---|---|---|
| app | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| ui | ✓ | ✗ | ✗ | ✓ | — | ✓ |
| git | ✓ | — | ✗ | ✗ | ✗ | ✗ |
| store | ✓ | ✗ | — | ✗ | ✗ | ✗ |
| theme | ✗ | ✗ | ✗ | — | ✗ | ✗ |
| core | — | ✗ | ✗ | ✗ | ✗ | ✗ |

- `grove-ui` uses git and storage only through the ports in `grove-core`; the concrete adapters are injected by `grove-app`.
- Tests of `grove-ui` may additionally depend on `grove-git` and `grove-store` as dev-dependencies.
- The rules are checked by `cargo xtask check-arch`. It reads `cargo metadata`, compares it with the table above, and fails on any violation. The check is part of continuous integration.

## 4. Crate designs

### 4.1 grove-core

Depends on no UI, git, or storage library. It can be used from a command-line tool, a server, or a test.

**Modules**

```
grove-core/src/
├── model/        Domain model: Commit, Ref, Branch, Diff, Hunk, Status, Conflict, RepoState
├── graph/        Commit graph layout algorithm (pure functions, independently testable)
├── op/           Operation: every git operation described as a value
├── port/         Ports: GitReader, GitWriter, RepoWatcher, RepoRegistry, CommitCache, Preferences
├── service/      Use cases: RepoService, HistoryService, CommitService, BranchService, SyncService …
├── event.rs      RepoEvent and EventSink
├── cancel.rs     CancellationToken
└── error.rs
```

**Ports** (sketch)

```rust
pub trait GitReader: Send + Sync {
    fn refs(&self, repo: &RepoHandle) -> Result<Vec<Ref>>;
    fn walk(&self, repo: &RepoHandle, spec: &WalkSpec,
            on_batch: &mut dyn FnMut(Vec<CommitSummary>)) -> Result<()>;
    fn commit(&self, repo: &RepoHandle, id: &CommitId) -> Result<Commit>;
    fn diff(&self, repo: &RepoHandle, spec: &DiffSpec) -> Result<Diff>;
    fn status(&self, repo: &RepoHandle) -> Result<Status>;
    fn blame(&self, repo: &RepoHandle, spec: &BlameSpec) -> Result<Blame>;
}

pub trait GitWriter: Send + Sync {
    /// Blocks until the operation completes. Implementations must serialize
    /// writes to the same repository.
    fn execute(&self, repo: &RepoHandle, op: &Operation,
               ctx: &OpContext<'_>) -> Result<OpOutcome>;
}

pub trait RepoWatcher: Send + Sync {
    fn watch(&self, repo: &RepoHandle, sink: Arc<dyn EventSink>) -> Result<WatchGuard>;
}
```

**Operations as data** (sketch)

```rust
pub enum Operation {
    Stage(StageSpec),            // files, hunks, or lines
    Unstage(StageSpec),
    Discard(StageSpec),
    Commit { message: String, amend: bool },
    Checkout { target: RefTarget, on_dirty: DirtyPolicy },
    CreateBranch { name: String, from: RefTarget, checkout: bool },
    Merge { source: RefTarget, options: MergeOptions },
    Rebase { onto: RefTarget },
    RebaseControl(RebaseControl), // continue, skip, abort
    CherryPick { commits: Vec<CommitId> },
    Reset { target: CommitId, mode: ResetMode },
    Push { remote: String, refspecs: Vec<String>, force_with_lease: bool },
    // …
}
```

Describing operations as values has four benefits: they can be written verbatim to the Git output log; tests can target "operation → git arguments"; they are the basis for undo; and the UI layer never assembles commands.

**Use case layer**

Use cases are the only entry point for the UI. They validate parameters, check preconditions (for example, whether the working tree is clean), and assess how destructive an operation is before calling a port. A use case does not care which thread its caller runs on.

| Use case | Responsibility |
|---|---|
| RepoService | Open, clone, initialize, recent repositories, worktrees, submodules |
| HistoryService | Commit graph paging and layout, commit details, file history, blame, comparison |
| StatusService | Working tree and index status; the three diff scopes |
| CommitService | Staging (including line-level patch generation), commit, amend, undo commit |
| BranchService | Branches, merge, rebase, cherry-pick, reset |
| SyncService | fetch, pull, push, remotes, progress |
| ConflictService | Conflicted files, the three-pane merge model, applying results |
| SafetyService | Browsing and restoring from the reflog; assessing destructiveness |

**Commit graph layout**

The layout algorithm is a pure function. Its input is the commits in display order together with their parents; its output is, for each row, the lane index, the color index, and the line segments. The algorithm computes page by page, and state is carried between pages. Correctness is guaranteed by snapshot tests and property tests, using samples taken from the history of real open-source repositories.

**Errors and cancellation**

- `grove_core::Error` is an enum. Common variants: `Git { command, exit_code, stderr }`, `RepoBusy`, `Cancelled`, `Conflict { files }`, `DirtyWorktree`, `Unsupported { .. }`.
- Long-running operations take a `CancellationToken`. It is triggered when the UI drops the task.

### 4.2 grove-git

```
grove-git/src/
├── reader/       Git2Reader: implements GitReader
├── cli/
│   ├── executor.rs   GitExecutor: serialized execution, timeouts, cancellation, output capture
│   ├── writer.rs     CliWriter: Operation → git arguments
│   ├── progress.rs   Parses the progress output of fetch, push, and clone
│   └── askpass.rs    Bridge for credential and passphrase prompts
├── watcher.rs    RepoWatcher implemented with notify
└── mapping.rs    git2 objects and git output → core model
```

**Why read with git2 and write with the command line**

Reading needs structured data and speed, and libgit2 provides both. Writing must behave exactly like the command line: hooks, commit signing, credential helpers, includeIf configuration, LFS filters, submodules. The command line is the only authoritative implementation of these behaviors; libgit2 does not support hooks and has no interactive rebase.

**GitExecutor contract**

1. Writes to the same repository (identified by its common dir) are serialized. Different repositories do not affect each other.
2. Read-only git commands pass `--no-optional-locks` so that `git status` does not rewrite the index as a side effect.
3. When `index.lock` already exists, back off and retry for up to 3 seconds, then return `RepoBusy` with the message that another process is operating on the repository.
4. Non-interactive commands start with `GIT_TERMINAL_PROMPT=0` so that they never hang on a terminal prompt.
5. Every command produces a `CommandRecord`: the redacted arguments, working directory, duration, exit code, stdout, and stderr. The record goes to the UI through `EventSink` and becomes the Git output log.
6. Cancellation terminates the child process and returns `Cancelled`.

**Credentials**

Grove does not implement credential storage of its own. HTTPS goes through git's credential helper (osxkeychain on macOS); SSH goes through the system ssh and ssh-agent. When user input is needed, `GIT_ASKPASS` and `SSH_ASKPASS` point to Grove's own helper entry point, and Grove shows a dialog. The design is elaborated in M3.

**Interactive rebase**

It is driven by `git rebase -i`; commits are never replayed by Grove.

- `GIT_SEQUENCE_EDITOR` points to a script that copies Grove's prepared todo list to the location git specifies.
- `GIT_EDITOR` points to Grove's own helper entry point. On reword or squash, git calls it, Grove opens a commit message editor in the interface, and the result is written back before returning.

### 4.3 grove-store

```
grove-store/src/
├── db.rs             Opens the database and sets PRAGMAs
├── migrate.rs        Runs migrations
├── repo_registry.rs  repos table
├── commit_cache.rs   commit_cache table
├── ref_cache.rs      ref_cache table
├── blame_cache.rs    blame_cache table
├── ui_state.rs       repo_state, app_state, and command_usage tables
├── prefs.rs          Reads and writes settings.toml
└── paths.rs          Standard directories
```

The connection rules and the schema are in [Storage model](04-storage-model.md). Key points:

- All writes go through sqlx's single-connection pool. rusqlite is opened read-only and serves only synchronous reads on the startup path.
- Migrations use `sqlx::migrate!` only.
- Cache tables can be cleared at any time without affecting functionality.

### 4.4 grove-theme

Depends only on serde. It defines its own color type and does not reference gpui.

```
grove-theme/src/
├── tokens.rs     Colors, Metrics, Typography
├── theme.rs      Theme, Appearance, ThemeSet
├── resolve.rs    Picks the current theme from the configured mode and the system appearance
├── load.rs       JSON parsing, validation, inheritance (extends)
├── builtin.rs    The two built-in default themes, embedded with include_str!
└── contrast.rs   Contrast computation, used by tests
```

The built-in theme files live in `themes/` at the repository root. User themes live under `themes/` in the configuration directory.

### 4.5 grove-ui

The only crate that depends on gpui. Internally it has six layers:

```
grove-ui/src/
├── app/          Application state and command registration
│   ├── state.rs      AppState: the set of use cases, preferences, the current theme
│   ├── session.rs    RepoSession: all state of a single repository tab
│   └── commands.rs   CommandRegistry: command IDs, titles, availability conditions
├── shell/        Window skeleton: title bar, Dock layout, tabs, status bar, overlay host
├── views/        Feature views: welcome, sidebar, graph, changes, inspector, diff, merge, blame, rebase, settings
├── widgets/      Grove's own shared widgets: commit row, ref badge, file tree, key hint, empty state
├── theme/        Palette → gpui-kit theme bridge
├── keymap/       Action declarations, default keymap loading, context conditions
├── platform/     Platform differences; platforms other than macOS get empty implementations
└── util/
```

**State ownership**

```
AppState (global)
 ├─ services       Arc<…>: the set of use cases from core
 ├─ prefs          In-memory copy of the preferences
 ├─ palette        Current theme
 └─ sessions       One RepoSession per repository tab

RepoSession (entity)
 ├─ repo           RepoHandle
 ├─ refs, head     Updated by RefsChanged and HeadChanged
 ├─ status         Updated by StatusChanged
 ├─ graph          Graph rows and layout state
 ├─ selection      Currently selected commit, file, and hunk
 ├─ running        Operation in progress, progress, task handle
 └─ tasks          Other background task handles

View (entity, lightweight)
 └─ Reads the session and renders; turns user input into Intents and hands them to the session
```

Views contain no business rules. For example, "can this branch be checked out while the working tree is dirty" is answered by a use case in core; the view only displays the result or offers the options.

**Theme bridge**

```
System appearance changes (window.observe_window_appearance)
 → Select the Grove theme from the settings (grove-theme::resolve)
 → Theme::change(mode) loads gpui-kit's registered theme for that mode
 → Override gpui-kit's colors, fonts, and radii with Grove's Palette
 → Refresh the window
```

gpui-kit replaces the whole set of colors when the mode changes, so the overrides must come after the switch. Colors that Grove does not override keep gpui-kit's presets.

**The fixed pattern**

There is exactly one way to call a core use case and write the result back (sketch; the exact signatures follow gpui 0.3):

```rust
self.tasks.commit = Some(cx.spawn(async move |this, cx| {
    let result = cx
        .background_spawn(async move { commit_service.commit(&repo, request) })
        .await;
    this.update(cx, |view, cx| view.on_committed(result, cx)).ok();
}));
```

Rules:

1. The main thread only renders and dispatches events. Anything expected to take more than 1ms goes to the background.
2. Core is always called through `background_spawn`, and the result is written back through `update`.
3. Task handles are stored in a field of the entity that started them. Replacing the field cancels the old task.
4. There are only two channels from the background to the foreground: task write-back (request and response) and the event channel (`EventSink` push).
5. The interface layer holds no locks. Shared mutable state exists only inside core.

### 4.6 grove-app

```
grove-app/src/
├── main.rs
├── bootstrap.rs   Initializes logging, preferences, storage, and adapters
├── menu.rs        The macOS menu bar
├── cli.rs         Command-line arguments: grove <path>, the askpass helper entry point
└── logging.rs     Log file and level
```

The composition root wires concrete adapters to ports. It contains no business logic.

## 5. Data flow

### 5.1 Opening a repository

```
The user picks a directory
 → grove-ui starts RepoSession::open
 → core RepoService::open
    → GitReader obtains a RepoHandle, reads the real refs, and computes a fingerprint
    → grove-store registers the repository and reads the commit graph snapshot
 → If the fingerprint matches the snapshot, render from the snapshot directly.
   Otherwise render the old snapshot first and mark it "Updating…"
 → In the background: walk the commits, write commit_cache in batches, publish each batch
 → The interface appends graph rows batch by batch; the new snapshot is saved when the walk ends
 → File watching starts; later ref changes push RefsChanged
```

On reopening, cached commits hit by OID and only the new part is processed incrementally.

### 5.2 Committing

```
The user presses ⌘⏎
 → grove-ui emits Intent::Commit
 → core CommitService validates: something is staged, the message is not empty, no operation is in progress
 → GitWriter::execute(Operation::Commit)
    → GitExecutor runs git commit, serialized
    → Hook output and exit code go to the Git output log
 → The result is written back: on success the composer is cleared and HEAD is selected;
   on failure stderr is shown
 → File watching pushes HeadChanged and IndexChanged; status and the commit graph refresh
```

### 5.3 External changes

```
git checkout runs in a terminal
 → notify receives events for .git/HEAD, .git/index, and the working tree
 → grove-git's Watcher classifies and debounces them (50ms)
 → RepoEvent enters the UI task through EventSink
 → RepoSession merges the events, re-reads refs and status, and marks the graph for re-layout
 → Re-render
```

### 5.4 A long-running task with progress

```
Intent::Fetch
 → core registers the operation and assigns an OperationId
 → GitWriter::execute(Operation::Fetch, ctx { progress, cancel })
    → git fetch --progress; the parsed stderr progress is pushed to the interface
 → The user cancels: cancel fires, the child process is terminated, Cancelled is returned
```

## 6. Cross-cutting concerns

### 6.1 Logging

- Uses `tracing`. The log file is `~/Library/Logs/Grove/grove.log`; the level is controlled by the environment variable `GROVE_LOG`.
- Credentials and file contents are never logged.

### 6.2 Interface text

Interface strings are never hard-coded; they are always fetched through the translation function. The locale scope is open question Q2 in [Product requirements](01-product-requirements.md#6-open-questions).

### 6.3 Testing

| Crate | Strategy |
|---|---|
| core | Unit tests; insta snapshots and property tests for the graph layout |
| git | Integration tests: build real repositories in temporary directories with the git command line; assert on "operation → git arguments" and on the repository state after execution |
| store | Migration tests; assert that the rusqlite connection cannot write; paging boundaries |
| theme | Theme file parsing; the built-in themes meet WCAG AA contrast |
| ui | Unit tests of session state (no rendering involved); a few rendering smoke tests |

Tests never access the network.

### 6.4 Continuous integration

| Step | Content |
|---|---|
| Format | `cargo fmt --check` |
| Lint | `cargo clippy -- -D warnings` |
| Architecture | `cargo xtask check-arch` |
| Tests | `cargo test` |
| Licenses | `cargo deny check` |
| Cross-platform | Build core, git, store, and theme on Linux; run `cargo check` on ui |

The primary platform is macOS. The Linux check exists to uphold G6.

## 7. Switching GUI frameworks

| Crate | When the GUI changes |
|---|---|
| grove-core | Reused as is |
| grove-git | Reused as is |
| grove-store | Reused as is; if the new framework ships its own runtime, switch sqlx's runtime feature |
| grove-theme | Reused as is |
| grove-ui | Rewritten |
| grove-app | Rewritten |

The new interface layer has four things to do:

1. Call core's use cases off the main thread.
2. Turn events received from `EventSink` into messages for the interface event loop.
3. Map `grove-theme`'s tokens onto the new framework's style system.
4. Expose `Operation`s as menu items or commands.

## 8. Secondary development guide: adding a git operation

Using "create an annotated tag" as the example:

1. `grove-core/src/op/`: add `CreateTag { name, target, message }` to `Operation`.
2. `grove-core/src/service/`: add a use case method to `TagService` for parameter validation and destructiveness assessment.
3. `grove-git/src/cli/writer.rs`: translate the operation into `git tag -a …` and add an integration test.
4. `grove-ui/src/app/commands.rs`: register the command (ID, title, availability condition).
5. `grove-ui/src/keymap/`: add a binding to the default keymap.
6. The command palette and the menus pick it up automatically; no extra code is needed.
7. Add core unit tests and a UI session test.

Extension points:

| Extension point | Location | Notes |
|---|---|---|
| Git engine | `GitReader`, `GitWriter` | Can be replaced by gix or another implementation |
| Storage | Ports such as `CommitCache` | Can be replaced by another database |
| Theme | `themes/*.json` | Users can add their own |
| Key bindings | `keymap.json` | Users can override the default bindings |
| Commands | `CommandRegistry` | Every command enters the command palette automatically |

## 9. License compliance

Grove is released under MIT ([LICENSE](../LICENSE)).

| Rule | Description |
|---|---|
| Dependency licenses | Allowed: MIT, Apache-2.0, BSD, ISC, Zlib, CC0, Unicode, MPL-2.0. `deny.toml` is authoritative and is enforced by `cargo deny` |
| MPL-2.0 | Only allowed as an unmodified dependency (for example nucleo). Its source is not modified |
| Code that must not be copied | No GPL, LGPL, or AGPL code. **The main body of the Zed repository is GPL-3.0-or-later; its git implementation may be studied but not copied** |
| Code that may be copied | When copying Apache-2.0 or MIT code, keep the copyright and license notices and record them in `THIRD_PARTY.md` |
| Distribution | Generate third-party notices with cargo-about and provide a "Third-party licenses" page in the application |
| Crate declarations | Every crate's `Cargo.toml` inherits `license = "MIT"` from the workspace |

## 10. Decision records

| ID | Decision | Rationale | Cost |
|---|---|---|---|
| ADR-01 | Six crates with one-way dependencies | Satisfies G1 and G2 | Cross-crate changes touch more files |
| ADR-02 | core exposes a synchronous API and depends on no async runtime | git calls are inherently blocking; a synchronous API is simplest for callers and cheapest to carry over to another GUI | A query occupies a background thread until it returns. If contention appears, the storage ports can be made asynchronous without changing the shape of the use cases |
| ADR-03 | git2 reads; the git command line writes | See §4.2 | Requires git to be installed on the system |
| ADR-04 | Operations as data | See §4.1 | A new operation has to be added in both core and git |
| ADR-05 | sqlx handles writes and migrations; rusqlite is read-only | Delivers the two-library setup the user asked for; the single writer is guaranteed by how connections are opened, not by convention | Read code for the small tables exists twice |
| ADR-06 | Theme tokens form their own crate | Reusable across GUIs and independently testable | One extra type conversion |
| ADR-07 | No GPL code is copied | MIT compliance | Zed's implementation can be studied but not reused verbatim |
