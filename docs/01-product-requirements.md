# 01 · Product requirements

> Version 0.1 draft · 2026-12-11 · Status: under review
>
> Related documents: [Architecture](02-architecture.md) · [UI design](03-ui-design.md) · [Storage](04-storage-model.md) · [Roadmap](05-roadmap.md)
> Based on: [Pain point research](research/pain-points.md) (codes A–H, W1–W10) and [Competitor research](research/competitors.md) (baseline / T1 / T2 / T3)

## 1. Positioning

**Better Git is a keyboard-first, professional Git client for heavy Git users**: the feature coverage of Fork or Tower, the keyboard efficiency of Sublime Merge or lazygit, IDEA-grade diff and conflict resolution, and native Rust performance.

| Dimension | Positioning |
|---|---|
| Target users | Developers who use git heavily every day (§2) |
| Core value | Fast (native performance and keyboard control), complete (professional features), safe (native git compatibility and a safety net) |
| License | MIT open source ([LICENSE](../LICENSE)) |
| Platform | macOS first; the architecture keeps a path to Linux and Windows |

### 1.1 Problems to solve

| Pain point | Better Git's answer |
|---|---|
| A. Performance: Electron clients stall on large repositories | Native Rust with GPU rendering; the commit graph and diffs are fully virtualized and computed in chunks in the background |
| B. Cluttered UI: elements piled up, layouts hard to follow | A single main layout with progressive disclosure; toolbars hold only the frequent actions of the current view, and everything else goes into context menus and the command palette |
| D. Weak keyboard support | Everything reachable from the keyboard, a consistent focus model, a command palette, a configurable keymap |
| W5 / W6. Operations feel unsafe | A reflog-based recovery center, confirmation for destructive actions, force-with-lease by default, and a log of the git commands actually run |
| C / G. Subscriptions, accounts, telemetry | MIT licensed; no account, no telemetry, works offline |
| E. Poor staging and conflict experience | An IDEA-style diff viewer and three-pane merge view, with hunk-level and line-level staging |

### 1.2 Design principles

1. **Performance is a feature.** Anything that makes the interface wait is treated as a defect.
2. **Keyboard first, mouse friendly.** Every action has a key binding; mouse users get context menus, drag and drop, and tooltips.
3. **Reveal git rather than hide it.** The interface vocabulary matches git's concepts and shows the commands actually executed.
4. **Safe by default.** Reversible operations do not ask for confirmation; irreversible ones must confirm and state the consequences.
5. **Progressive disclosure.** Frequent operations are one glance away; advanced operations live in panels and menus.
6. **Native git, no lock-in.** No private repository formats; the repository stays fully usable from the command line at all times.
7. **Respect privacy.** No network access except for remote operations the user triggers explicitly.

### 1.3 Differentiation

Relative to existing clients, Better Git does all five of the following at once; each existing client does only some of them:

1. Native performance on large repositories.
2. A complete keyboard system plus a command palette.
3. IDEA-style diff and three-pane merge.
4. Reflog-based recovery and a transparent command log.
5. Open source, with no account and no telemetry.

## 2. Target users and scenarios

### 2.1 Personas

| Persona | Description | Core needs | Priority |
|---|---|---|---|
| P1. Keyboard-driven developer | Uses lazygit or the command line every day and tries a GUI for its visual history and diffs | Never leaving the keyboard; fast startup and scrolling; bindings they can change | Primary |
| P2. Professional power user | Maintains repositories with many branches, worktrees, and submodules; rebases and cuts releases often | Interactive rebase, conflict resolution, reflog recovery | Primary |
| P3. IDEA user | Used to the JetBrains diff and merge tools and wants the same in a standalone client | Side-by-side diffs, change navigation, the semantic colors of the three-pane merge | Primary |
| P4. Occasional GUI user | Mostly uses the command line and opens a GUI for complex conflicts or history archaeology | Works on first open, with nothing to learn | Secondary |

### 2.2 Key scenarios

| ID | Scenario | Success criterion |
|---|---|---|
| S1. Daily commit | Open the repository → review changes → pick hunks → write a message → commit → push | No mouse needed; no more than five key presses to switch views |
| S2. Tidy up commits | Select a base → interactive rebase → reorder, squash, reword → finish | Every step can be undone; aborting leaves the repository as it was |
| S3. Merge conflicts | A merge produces conflicts → three-pane merge → resolve conflict by conflict → continue | Conflicts are navigated one by one; progress is visible |
| S4. Recover commits | After an accidental reset | The lost commits are found in the recovery center and the branch is rebuilt |
| S5. History archaeology | Search commits → open a file → blame → line history | Every step supports going back and forward |
| S6. Large repository | Open a repository with 100,000 commits | Meets the performance targets in §4 |
| S7. Several repositories in parallel | Several repository tabs, one per worktree | Switching is instant and each tab keeps its state |
| S8. Working with the terminal | Moving between Better Git and the command line | A change on either side shows up on the other within 100ms |

## 3. Functional requirements

### 3.1 Priority levels

| Level | Meaning |
|---|---|
| P0 | Must ship in v0.1. Covers the competitor baseline features, the foundational experience that supports the positioning, and the M6 scope confirmed for v0.1 |
| P1 | Strong differentiators to add right after v0.1 |
| P2 | Mid-term |
| P3 | Long-term or under evaluation |

Milestone numbers (M0–M6) are defined in the [Roadmap](05-roadmap.md).

### 3.2 Repository management

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-REPO-01 | Open a local repository: folder picker, drag into the window, `better-git <path>` on the command line | P0 | M1 |
| FR-REPO-02 | Welcome screen: recent repositories (pin, remove, show in Finder, copy path), open, clone, initialize | P0 | M1 |
| FR-REPO-03 | Multiple repository tabs: switch, close, reorder; restore the previous tabs after a restart | P0 | M1 |
| FR-REPO-04 | Clone: URL, target directory, recursive submodules, progress and cancellation; credentials go through git's credential helper | P0 | M3 |
| FR-REPO-05 | Initialize a new repository | P0 | M3 |
| FR-REPO-06 | Live sync of external changes: watch `.git` and the working tree so that changes from the command line or an editor appear immediately | P0 | M2 |
| FR-REPO-07 | Submodules: list and status, `update --init`, open as a tab | P0 | M6 |
| FR-REPO-08 | Worktrees: list, create, delete, open as a tab | P0 | M6 |
| FR-REPO-09 | LFS: detect the installation, mark pointer files, track and untrack | P0 | M6 |
| FR-REPO-10 | Open the repository in a terminal, an editor, or Finder; copy its path | P0 | M2 |
| FR-REPO-11 | Repository groups and workspaces | P2 | — |

### 3.3 History and the commit graph

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-HIST-01 | Commit graph: colored lanes, curves for merges and forks, ref badges (local branches, remote branches, tags, HEAD), virtualized scrolling | P0 | M1 |
| FR-HIST-02 | Graph scope and filters: current branch or all branches, hide remote branches, filter by branch or tag | P0 | M1 |
| FR-HIST-03 | Commit details: SHA, author, time, parents, the full message (copyable), refs | P0 | M1 |
| FR-HIST-04 | View the diff of any file in a commit | P0 | M1 |
| FR-HIST-05 | Compare any two commits | P0 | M4 |
| FR-HIST-06 | File history (following renames) and line history | P0 | M4 |
| FR-HIST-07 | Blame view: commit, author, and time per line; jump to the commit; option to ignore whitespace | P0 | M4 |
| FR-HIST-08 | Branch comparison: the list of commits ahead and behind | P0 | M3 |
| FR-HIST-09 | Commit search: message, author, SHA, path, time range | P0 | M4 |
| FR-HIST-10 | Incremental loading and caching: the first screen appears first and the rest loads in the background; reopening hits the cache | P0 | M1 |
| FR-HIST-11 | Content search (`git log -S` and `-G`) | P1 | — |

### 3.4 Diff viewer (IDEA-style)

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-DIFF-01 | Unified and side-by-side layouts, switchable | P0 | M1 |
| FR-DIFF-02 | Syntax highlighting; word-level or character-level highlighting inside hunks | P0 | M1 |
| FR-DIFF-03 | Whitespace handling: none, ignore whitespace changes, ignore all whitespace, ignore blank lines | P0 | M1 |
| FR-DIFF-04 | Hunk navigation (previous and next) and a change marker ruler | P0 | M1 |
| FR-DIFF-05 | Collapsing of unchanged regions, expandable | P0 | M1 |
| FR-DIFF-06 | Stage, unstage, and discard hunks or selected lines directly in the diff | P0 | M2 |
| FR-DIFF-07 | Three comparison scopes: all (HEAD against the working tree), unstaged (index against the working tree), staged (HEAD against the index) | P0 | M2 |
| FR-DIFF-08 | Edit the working tree file directly in the side-by-side view | P1 | — |
| FR-DIFF-09 | Image comparison | P1 | — |
| FR-DIFF-10 | Hints for binary files, very large files, and submodule pointer changes | P0 | M1 |
| FR-DIFF-11 | Display options: line numbers, tab width, word wrap, font and font size | P0 | M1 |

### 3.5 Staging and committing

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-STAGE-01 | Changes panel: staged, unstaged, untracked, and conflicted groups; tree and flat views | P0 | M2 |
| FR-STAGE-02 | File-level stage, unstage, and discard; multi-select supported | P0 | M2 |
| FR-STAGE-03 | Hunk-level and line-level stage, unstage, and discard | P0 | M2 |
| FR-STAGE-04 | Commit composer: summary and description, commit template, recent commit messages, sign-off | P0 | M2 |
| FR-STAGE-05 | Commit, amend the previous commit, reword the previous commit message | P0 | M2 |
| FR-STAGE-06 | Commit and push | P0 | M3 |
| FR-STAGE-07 | Undo the previous commit while keeping the changes | P0 | M2 |
| FR-STAGE-08 | Honor the commit signing configured in git; run git hooks and show their output | P0 | M2 |
| FR-STAGE-09 | AI-generated commit messages | P2 | — |

### 3.6 Branches

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-BR-01 | Branch list: local and remote trees, grouped by folder, with upstream and ahead/behind counts | P0 | M3 |
| FR-BR-02 | Create, check out, rename, and delete branches (including remote ones); set the upstream; options for handling uncommitted changes in the working tree | P0 | M3 |
| FR-BR-03 | Merge (fast-forward, non-fast-forward, squash) and rebase | P0 | M3 |
| FR-BR-04 | Control of operations in progress: continue, skip, abort, with progress | P0 | M3 |
| FR-BR-05 | Interactive rebase editor: reorder, pick, reword, edit, squash, fixup, drop | P0 | M6 |
| FR-BR-06 | Cherry-pick and revert, with multi-select | P0 | M3 |
| FR-BR-07 | Reset (soft, mixed, hard, keep) with an impact preview and confirmation | P0 | M3 |
| FR-BR-08 | Check out any commit (detached HEAD hint and a "create branch" prompt); check out a remote branch with automatic tracking | P0 | M3 |
| FR-BR-09 | Drag-and-drop language: branch onto branch means merge or rebase; commit onto branch means cherry-pick | P1 | — |
| FR-BR-10 | bisect | P1 | — |

### 3.7 Remotes and sync

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-SYNC-01 | Fetch (one or all, with prune), pull (merge or rebase strategy), push (the current branch, a specific branch, tags) | P0 | M3 |
| FR-SYNC-02 | Sync status: ahead and behind counts, automatic fetch before push | P0 | M3 |
| FR-SYNC-03 | Remote management: add, remove, change the URL | P0 | M3 |
| FR-SYNC-04 | Credentials: reuse git's credential helper; password and passphrase prompts for HTTPS and SSH | P0 | M3 |
| FR-SYNC-05 | Progress and cancellation for long-running tasks | P0 | M3 |
| FR-SYNC-06 | Hosting platform links: open the commit, branch, or compare page in the browser | P0 | M4 |
| FR-SYNC-07 | PR / MR list and checkout | P1 | — |
| FR-SYNC-08 | PR comments, approvals, and CI status | P2 | — |

### 3.8 Stash and tags

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-STASH-01 | Stash: save, apply, pop, drop | P0 | M4 |
| FR-STASH-02 | Browse the contents of a stash; stash only selected files; include untracked files | P0 | M4 |
| FR-STASH-03 | Create a branch from a stash | P0 | M4 |
| FR-TAG-01 | Tags: list, create (lightweight or annotated), delete, check out | P0 | M4 |
| FR-TAG-02 | Push tags to a remote | P0 | M4 |

### 3.9 Conflict resolution (IDEA-style)

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-CONF-01 | Conflicted file list with resolution progress; shows where the conflict comes from (merge, rebase, cherry-pick, stash) | P0 | M5 |
| FR-CONF-02 | Three-pane merge view: current branch (read-only), merge result (editable), incoming branch (read-only) | P0 | M5 |
| FR-CONF-03 | Per-conflict actions: accept left, accept right, accept both (in either order), ignore | P0 | M5 |
| FR-CONF-04 | The merge result is directly editable, with syntax highlighting | P0 | M5 |
| FR-CONF-05 | Conflict navigation and a resolved counter; applying marks the file resolved and moves to the next file | P0 | M5 |
| FR-CONF-06 | A read-only view of the base version | P0 | M5 |
| FR-CONF-07 | Call an external merge tool or open the file in an editor | P0 | M5 |
| FR-CONF-08 | Non-text conflicts (binary, deleted on one side): choose which side to keep | P0 | M5 |
| FR-CONF-09 | Apply all non-conflicting changes in one step (left, right, or both) | P0 | M5 |
| FR-CONF-10 | Word-level highlighting inside conflicts | P0 | M5 |

### 3.10 Commands and keyboard

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-SEARCH-01 | Command palette: fuzzy search over every command, shows shortcuts, ranked by usage | P0 | From M1, completed across milestones |
| FR-SEARCH-02 | Quick Open: fuzzy search and jump to branches, tags, files, commits, and repositories | P0 | From M3, completed in M4 |
| FR-KBD-01 | Fully keyboard accessible: five focus areas, consistent selection and action keys, view-specific bindings | P0 | An acceptance item for every milestone |
| FR-KBD-02 | Shortcut cheat sheet (`?`) | P0 | M1 |
| FR-KBD-03 | Configurable keymap: a JSON file, context conditions, multi-key sequences | P0 | M2 |
| FR-KBD-04 | Mouse interaction: context menus, multi-select, range selection, file drag and drop | P0 | M2 |
| FR-KBD-05 | Custom commands and scripts | P2 | — |

### 3.11 Safety net

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-SAFE-01 | Confirmation for destructive actions: discarding changes, hard reset, force push, deleting an unmerged branch; states the consequences | P0 | M2 |
| FR-SAFE-02 | Recovery center: browse the reflog, restore a branch to any recorded point, or create a branch from one | P0 | M4 |
| FR-SAFE-03 | One-step undo: undo the most recent operation that changed a ref | P1 | — |
| FR-SAFE-04 | Automatic backup of uncommitted changes before destructive operations | P1 | — |
| FR-SAFE-05 | Force push uses `--force-with-lease` by default | P0 | M3 |
| FR-SAFE-06 | Git output log: the git commands Better Git actually ran, with exit codes and output | P0 | M2 |

### 3.12 Settings and miscellaneous

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FR-SET-01 | Settings: appearance, Git, diff, key bindings, advanced | P0 | From M2, completed in M4 |
| FR-SET-02 | Edit `.gitignore`; add a file to the ignore list | P0 | M2 |
| FR-SET-03 | Edit common git configuration: user name, email, default pull strategy | P0 | M4 |
| FR-SET-04 | Interface language: strings externalized from M0 onward | P0 | M0 |

## 4. Non-functional requirements

### 4.1 Performance

Measured on an Apple Silicon Mac with a medium-sized monorepo of 100,000 commits. The measurement methods are in the [Roadmap](05-roadmap.md) §4.

| ID | Metric | Target |
|---|---|---|
| NFR-PERF-01 | Cold start until the window is interactive | < 1s |
| NFR-PERF-02 | Opening a repository until the commit graph is visible: first time; with cache | < 2s; < 500ms |
| NFR-PERF-03 | Scrolling the commit graph and file lists | 60fps with no dropped frames |
| NFR-PERF-04 | A diff of more than 10,000 lines: first screen visible; the rest computed in chunks in the background | < 200ms |
| NFR-PERF-05 | External change to interface update | < 100ms (after debouncing) |
| NFR-PERF-06 | Resident memory with a 100,000-commit repository | < 300MB |
| NFR-PERF-07 | Main thread blocking | No more than 8ms at a time |

### 4.2 Reliability

| ID | Requirement |
|---|---|
| NFR-REL-01 | No private repository formats. Whenever Better Git is closed, the repository remains fully usable from the git command line |
| NFR-REL-02 | Better Git never writes files inside `.git` directly; every write is performed by git |
| NFR-REL-03 | Better Git detects the git version at startup; when a capability is missing it degrades gracefully and tells the user instead of failing |

### 4.3 Privacy

| ID | Requirement |
|---|---|
| NFR-PRIV-01 | No telemetry, no account. Fully usable offline except for fetch, pull, push, clone, and network operations the user triggers explicitly |
| NFR-PRIV-02 | Any network activity, including update checks, must be possible to turn off and must be explained in the settings |

### 4.4 Accessibility

| ID | Requirement |
|---|---|
| NFR-A11Y-01 | Every function can be completed with the keyboard alone; the focus location is always visible |
| NFR-A11Y-02 | Text contrast meets WCAG AA (4.5:1 for body text) |
| NFR-A11Y-03 | Honors the system's "reduce motion" and "reduce transparency" settings; the whole interface can be zoomed |

### 4.5 Platform and maintainability

| ID | Requirement |
|---|---|
| NFR-PLAT-01 | macOS first. The minimum supported version is determined after measurements in M0 |
| NFR-PLAT-02 | The domain, git, storage, and theme crates contain no platform-specific code and no UI dependencies |
| NFR-MAINT-01 | Crate dependencies run in one direction, enforced by an automated check |
| NFR-MAINT-02 | The domain and git adapter layers can be tested without the interface |
| NFR-MAINT-03 | Formatting, lint, tests, and license checks are part of continuous integration |
| NFR-MAINT-04 | Extension points and a guide for adding a git operation make secondary development practical |

## 5. Out of scope for v0.1

- Virtual branches (GitButler style).
- PR comments and approvals; CI status display.
- AI features.
- Git Flow.
- A built-in terminal. Only "open in terminal" is provided.
- Cloud sync of settings.
- Official Linux and Windows builds. We only make sure no dependency blocks them.

## 6. Open questions

The following decisions are yours to make. I have given a recommendation for each, and the rest of the documents follow the recommendations.

| ID | Question | Recommendation |
|---|---|---|
| Q1 | Distribution and business model under MIT | Not addressed in v0.1; only license compliance and complete third-party notices are guaranteed |
| Q2 | Interface languages in v0.1 | English is the source language of the interface; which other locales to ship is undecided |
| Q3 | In-app automatic updates | Not in v0.1; distribute through GitHub Releases and Homebrew |
| Q4 | Crash reports | v0.1 writes local logs only and uploads nothing |
| Q5 | Bring the drag-and-drop language (FR-BR-09) forward into v0.1 | No; keep it at P1 |
| Q6 | Minimum macOS version | Determined by measurements in M0 and recorded here |
| Q7 | Default key binding scheme | See the key binding tables in [UI design](03-ui-design.md) §6 |

## 7. Traceability matrix

### 7.1 Pain points and capabilities → requirements

| Source | Topic | Requirements |
|---|---|---|
| A, W1 | Performance | NFR-PERF-01 … 07, FR-HIST-10, FR-DIFF-10 |
| B, W2 | Cluttered UI | FR-KBD-01, FR-SEARCH-01; see [UI design](03-ui-design.md) §1 |
| C, G, W9 | Subscriptions, accounts, telemetry | NFR-PRIV-01, 02; Q1 |
| D, W3 | Keyboard | FR-KBD-01 … 04, FR-SEARCH-01, 02 |
| E, W4, W6 | Staging and conflicts | FR-STAGE-01 … 08, FR-DIFF-06, 07, FR-CONF-01 … 10 |
| W5 | Global undo | FR-SAFE-01 … 06 |
| W7 | Native git compatibility | NFR-REL-01 … 03 |
| W8 | PR and CI | FR-SYNC-06, 07, 08 |
| W10 | Parallel tasks | FR-REPO-03, 07, 08, FR-STASH-01 … 03 |
| §2 (why users stay in the terminal) | Transparency, showing real commands | FR-SAFE-06, NFR-REL-01 |
| §3 (hard concepts) | Rebase, detached HEAD, reset, and others | FR-BR-04, 05, 07, 08, FR-SAFE-01, 02 |
| §4 (team and platform integration) | Pull requests | FR-SYNC-06, 07, 08 |

### 7.2 Competitor tiers → priorities

| Tier | Treatment |
|---|---|
| Baseline | All P0 |
| T1 | The command palette, key bindings, line-level staging, the recovery entry point, and the Git output log are P0 because they support the positioning; the visual rebase editor and worktrees are P0 (M6); drag and drop, one-step undo, and automatic backups are P1 |
| T2 | Submodules and LFS are P0 (M6, basic capabilities only); the rest are P1 or P2 |
| T3 | P2 and later |
