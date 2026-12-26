# 05 · Roadmap

> Version 0.1 draft · 2026-12-11 · Status: under review
>
> Related documents: [Product requirements](01-product-requirements.md) · [Architecture](02-architecture.md) · [UI design](03-ui-design.md) · [Storage](04-storage-model.md)
> Requirement IDs refer to [Product requirements](01-product-requirements.md) §3. Sizes are relative effort and carry no time estimates.

## 1. Overview

| Milestone | Goal | Main content | Size |
|---|---|---|---|
| M0. Foundation | A window skeleton that follows the system theme | Workspace, theme, key bindings, the command palette shell, settings basics | M |
| M1. Read-only browsing | Open a repository and browse its history and diffs | Commit graph, Inspector, diff viewer, caches | L |
| M2. Staging and committing | The daily commit loop | Changes workspace, hunk-level and line-level staging, commit, file watching | L |
| M3. Branches and sync | Branch operations and remote sync | Branches, merge, rebase, fetch, push, credentials | L |
| M4. History and the safety net | Archaeology and recovery | Stash, tags, blame, search, Recovery Center | L |
| M5. Conflict resolution | IDEA-style three-pane merge | Conflicted file list, merge view, completion flow | XL |
| M6. Tidying history | Rewriting commits and large-repository features | Interactive rebase, worktrees, submodules, LFS | L |
| v0.1 | The complete baseline | Polish, performance review, documentation, packaging | M |

At the end of every milestone, Better Git is usable for daily work; only its functional scope grows step by step.

## 2. Milestone details

### M0. Foundation

**Scope**: FR-SET-04; the theme and focus model; shells of the command palette and the shortcut cheat sheet.

**Deliverables**

- A workspace of six crates; versions unified in `workspace.dependencies`; lint configuration.
- Continuous integration: formatting, lint, the architecture check, tests, the license check, and a compile check on Linux.
- The theme system: tokens, two built-in themes, JSON loading, the contrast test, following the system and manual switching.
- The window skeleton: a transparent title bar, the Dock layout, five focus areas, the status bar.
- The command registry, the command palette shell, and the shortcut cheat sheet.
- Reading and writing preferences, and the "Appearance" page of the settings window.
- Externalized interface strings.

**Technical spikes first**

| ID | Question to answer |
|---|---|
| S0-1 | How gpui and gpui-kit versions are paired, and how gpui is brought in |
| S0-2 | The call order of the theme bridge: whether overriding colors after switching the mode works as expected |
| S0-3 | How the blur looks on the current macOS, and how to fall back when it is unsupported |
| S0-4 | The minimum supported macOS version, and whether `ui` compiles on Linux |

**Acceptance criteria**

- The window shows the skeleton layout; light and dark follow the system and track a change of the system appearance in real time.
- `⌘⇧P` opens the command palette and `?` opens the shortcut cheat sheet.
- Cold start until interactive is under 1s.
- Continuous integration passes in full.

### M1. Read-only browsing

**Scope**: FR-REPO-01, 02, 03; FR-HIST-01, 02, 03, 04, 10; FR-DIFF-01, 02, 03, 04, 05, 10, 11; the basic part of FR-SEARCH-01; FR-KBD-01, 02.

**Deliverables**

- The welcome screen, opening a repository, and repository tabs.
- The commit graph: the layout algorithm, virtualization, incremental loading, cache and snapshot.
- The Inspector.
- The read-only part of the diff viewer: side-by-side and unified, syntax highlighting, word-level highlighting, hunk navigation, collapsing.
- The command palette, excluding commit search.

**Technical spikes first**

| ID | Question to answer |
|---|---|
| S1-1 | Whether sqlx's smol runtime works directly with gpui's executor |
| S1-2 | How long a 100,000-commit repository takes to open, and how long with the cache |
| S1-3 | Whether the marker lane of the `Diff` component can host staging actions, and how to implement the change marker ruler |
| S1-4 | Whether the output of the graph layout algorithm is as expected on complex histories |

**Acceptance criteria**

- A 100,000-commit repository: under 2s from opening to a visible commit graph the first time; under 500ms when reopened.
- The commit graph scrolls at 60fps.
- The first screen of a diff with more than 10,000 lines appears in under 200ms.
- The layout snapshot tests pass, with samples that include octopus merges and many crossings.
- Everything from opening a repository to viewing a commit's diff can be done with the keyboard alone.

### M2. Staging and committing

**Status (2026-12-13)**: Implemented. [Automated acceptance and native smoke checklist](m2-acceptance.md).

**Scope**: FR-STAGE-01 to 05; FR-STAGE-07, 08; FR-DIFF-06, 07; FR-SAFE-01, 06; FR-KBD-03, 04; FR-REPO-06, 10; FR-SET-01, 02; FR-SEARCH-01 completed.

**Deliverables**

- The Changes workspace.
- File-level, hunk-level, and line-level stage, unstage, and discard; staging actions inside the diff.
- The commit composer; commit, amend, reword, undo the previous commit; display of hook output.
- Confirmation for destructive actions; the Git output log.
- File watching; opening in a terminal, an editor, or Finder.
- `keymap.json`; the settings window; `.gitignore` editing.

**Acceptance criteria**

- Better Git is used to commit Better Git's own changes.
- The integration tests for line-level staging pass: partial selections, the first and last lines of a hunk, no newline at end of file, CRLF, renames.
- Changes made in a terminal are reflected in the interface within 100ms.
- The Git Output records every command, with credentials redacted.

### M3. Branches and sync

**Scope**: FR-BR-01, 02, 03, 04, 06, 07, 08; FR-SYNC-01 to 05; FR-REPO-04, 05; FR-HIST-08; FR-STAGE-06; FR-SAFE-05; the branch, tag, and file parts of FR-SEARCH-02.

**Deliverables**

- The complete branch sidebar; the branch actions popup.
- Merge, rebase, cherry-pick, revert, and reset; continue, skip, and abort for operations in progress.
- Fetch, pull, and push: progress, cancellation, credentials.
- Clone and initialize.
- Ahead and behind display; automatic fetch before push.

**Technical spikes first**

| ID | Question to answer |
|---|---|
| S3-1 | Whether the askpass bridge handles HTTPS password prompts and SSH passphrase prompts correctly |

**Acceptance criteria**

- Fetch and push work against a private repository; the credentials go into the keychain and never appear in the logs.
- When a merge or rebase hits conflicts, the interface enters the "in progress" state correctly. In this phase, conflicts can be resolved with an external tool.
- Force push uses `--force-with-lease` by default.
- After a fetch is cancelled, the repository state is intact.

### M4. History and the safety net

**Scope**: FR-STASH-01 to 03; FR-TAG-01, 02; FR-HIST-05, 06, 07, 09; FR-SAFE-02; FR-SYNC-06; FR-SET-03; FR-SEARCH-02 completed; FR-SET-01 completed.

**Deliverables**

- Stash and tags.
- File history, line history, and blame.
- Commit search; comparing two commits.
- The Recovery Center.
- Hosting platform links; editing git configuration.

**Acceptance criteria**

- Blame of a 5,000-line file completes within 1s; reopening hits the cache.
- Searching 100,000 commits returns the first results within 1s.
- The Recovery Center can find commits discarded by a reset and rebuild a branch from them.

### M5. Conflict resolution

**Scope**: FR-CONF-01 to 10.

**Deliverables**

- The conflicted file list with progress.
- The three-pane merge view: alignment, synchronized scrolling, per-conflict actions, editing the result, applying non-conflicting changes.
- The completion flow; external merge tools; non-text conflicts.

**Technical spikes first**

| ID | Question to answer |
|---|---|
| S5-1 | The performance of alignment and synchronized scrolling across the three editors; the cost of decorations on large files |

**Acceptance criteria**

- Conflicts from merge, rebase, and cherry-pick all go through the whole flow.
- A file with 5,000 lines and 50 conflicts scrolls smoothly.
- During a rebase, the pane titles and the explanation correctly distinguish the target branch from the user's own commits.
- The external merge tool is always available.

### M6. Tidying history

**Scope**: FR-BR-05; FR-REPO-07, 08, 09.

**Deliverables**

- The interactive rebase editor.
- Basic management of worktrees, submodules, and LFS.

**Technical spikes first**

| ID | Question to answer |
|---|---|
| S6-1 | Whether bridging through `GIT_SEQUENCE_EDITOR` and `GIT_EDITOR` drives `git rebase -i` reliably, including message editing on reword and squash |

**Acceptance criteria**

- The results of reordering, squash, reword, and drop in an interactive rebase match the command line; aborting leaves the repository as it was.
- Worktrees open as tabs and each keeps its own state.
- `update --init` works for submodules.
- LFS pointer files are marked; track and untrack work.

### v0.1 wrap-up

- Acceptance of every P0 requirement.
- A review of the performance targets.
- The third-party licenses page.
- User documentation and contributor documentation.
- Packaging as an `.app`. Whether to sign and notarize depends on [open question Q1](01-product-requirements.md#6-open-questions).

## 3. Cut order

If an earlier release is needed, move content out of v0.1 in this order:

1. LFS (FR-REPO-09)
2. Submodules (FR-REPO-07)
3. The interactive rebase editor (FR-BR-05). Non-interactive rebase stays

After being moved out, the corresponding requirements become P1; other milestones are unaffected.

Four things must not be cut: commit graph performance, staging and committing, conflict resolution, and the Recovery Center. They are the core of the positioning.

## 4. Performance measurement methods

| Metric | Sample | Method |
|---|---|---|
| NFR-PERF-01 | — | The timestamp from process start to the first frame; the median of 5 consecutive runs |
| NFR-PERF-02 | A synthetic repository of 100,000 commits, plus one real large repository | Instrumented time from "open repository" to "first screen of the commit graph rendered"; 5 runs each with a cold cache and a warm cache |
| NFR-PERF-03 | Same as above | Fast scrolling through 10 screens; the P95 frame time must not exceed 16.7ms |
| NFR-PERF-04 | A single-file diff of 50,000 lines | Time until the first screen is visible; time until the background finishes |
| NFR-PERF-05 | Modifying one file | Time from saving the file to the status bar update |
| NFR-PERF-06 | The 100,000-commit repository | Resident memory after opening and scrolling for 1 minute |

The synthetic repository is generated by a script that is committed together with the M1 benchmarks. Benchmarks are written with criterion and included in continuous integration. Until the end of M1 they only record trends; after that they become a hard gate.

## 5. Risk list

| Risk | Impact | Likelihood | Mitigation | Phase |
|---|---|---|---|---|
| The version lines of gpui and gpui-kit are unclear, or their APIs change | High | Medium | Pin exact versions; upgrade separately; the component library's types do not leave `ui` | M0 |
| The component library falls short: the Diff marker lane, three-pane alignment with Editor | High | Medium | Verify at the start of M1 and M5; keep a fallback for each | M1, M5 |
| Commit graph performance misses the target | High | Medium | A staged pipeline, cache, and snapshot; benchmarks; bring in gix if necessary | M1 |
| Correctness of the graph layout algorithm on complex histories | Medium | Medium | Snapshot and property tests; samples from real repositories | M1 |
| sqlx's runtime does not cooperate with gpui's executor | Medium | Low | Verify in M1; fall back to the tokio runtime | M1 |
| Edge cases in line-level staging | Medium | Medium | An integration test matrix | M2 |
| `index.lock` contention | Medium | Medium | Serialized writes, `--no-optional-locks`, retries | M2 |
| Credential prompts: SSH passphrase and HTTPS password | Medium | Medium | Verify the askpass bridge first | M3 |
| Difficulty of the three-pane merge view | High | Medium | Spike first; the inline conflict mode as a fallback | M5 |
| The editor bridge for interactive rebase | High | Medium | Spike first; keep the cut option | M6 |
| The scope is too large and v0.1 never ships | High | High | Every milestone is usable for daily work; an explicit cut order | Throughout |
| Thin gpui documentation | Medium | High | Rely on gpui-kit's examples and source; record conclusions in `docs/notes/` | Throughout |
| Accidentally copying GPL code | High | Low | Compliance rules, a review checklist, cargo-deny | Throughout |

## 6. What comes next

1. Review the five documents. Four areas deserve the most attention: the crate boundaries ([Architecture](02-architecture.md) §3), the key binding tables ([UI design](03-ui-design.md) §6), the theme tokens ([UI design](03-ui-design.md) §5), and the schema ([Storage](04-storage-model.md) §3).
2. Answer the [open questions](01-product-requirements.md#6-open-questions).
3. Move on to M0.
