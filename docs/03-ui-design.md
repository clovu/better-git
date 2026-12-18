# 03 · UI / UX design

> Version 0.3 · 2026-12-14 · macOS / GPUI · M2 workspaces and M3 Sync
>
> [Product requirements](01-product-requirements.md) · [Architecture](02-architecture.md) · [Storage](04-storage-model.md) · [Roadmap](05-roadmap.md) · [M2 acceptance](m2-acceptance.md) · [M3 acceptance](m3-acceptance.md)

Use this document for the current workspace layout, interaction rules and design decisions. **Proposed** sections describe future work, not available commands or registered shortcuts. The roadmap owns milestone scope. The linked Rust and theme files own exact runtime values; change this document alongside user-visible changes.

## 1. From principles to interface

| Design decision | Consequence for the user |
|---|---|
| Organize by task | History lets the user review a commit and its patch together. Changes keeps the next commit beside the patch being prepared. |
| Separate navigation from Git writes | Choosing a branch filters history. It never changes HEAD. Selecting a file previews it; staging is a separate action. |
| Put actions beside their targets | The title bar holds repository and workspace controls. Whole-file actions belong to Files, partial actions to the diff, and submission to the composer. |
| Preserve context | A repository tab owns its selection, draft and Git Output. Hiding a panel does not end the session. |
| Show the effect of a write | Refresh from Git rather than assuming success. Keep failures near the action and leave the command details in Git Output. |
| Keep destructive actions explicit | Name the target and consequences before discard, amend, reword or undo. Never silently turn an empty index into “commit all”. |

## 2. Window and layout

### 2.1 Main window (History workspace)

The diagrams show pane relationships, not literal button text or fixed proportions. Numbers are keyboard focus targets, not extra headings.

```text
┌───────────────────────────────────────────────────────────────────────────────┐
│ Welcome  Repository tabs  Open    [History | Changes]   Sync  Refresh  Panels │
├─────────────────┬─────────────────────────────────────┬───────────────────────┤
│ 1  Branches     │ 2  Commit graph                     │ 3  Inspector          │
│ Filter refs…    │ Scope · count     First Parent      │ Subject · SHA         │
│ All Commits     │ ●  Subject                  10m ago │ Author · time         │
│ Current branch  │ │  Author · SHA · refs              │ Parents · message     │
│ Local Branches  │ ●  Earlier commit                   │ Changed files         │
│ Remotes         ├─────────────────────────────────────┴───────────────────────┤
│ Tags            │ 4  Diff: selected commit or file           Split | Unified  │
│                 │    Original                         Modified                │
├─────────────────┴─────────────────────────────────────────────────────────────┤
│ Branch · focused area                            Git version   Git Output   ? │
└───────────────────────────────────────────────────────────────────────────────┘
```

The branch rail spans the full work area. The diff spans **both** the graph and the inspector so side-by-side review is not restricted to a single column. Git Output replaces the diff in the same space.

The window title identifies the repository and checked-out branch, even while a different ref filters the graph. The toolbar groups Welcome, closable repository tabs and Open on the left; the workspace switch in the middle; Quick Open, Sync, Refresh, panel toggles, command palette and settings on the right. Short tabs shrink before scrolling horizontally. A tab tooltip disambiguates repositories with the same name by path.

### 2.2 Focus areas

| Key | History | Changes | Visibility toggle |
|---|---|---|---|
| `1` | Branches | Optional branch rail | `⌥⌘1` |
| `2` | Commit graph | Files | Always present |
| `3` | Inspector | Commit composer | `⌥⌘3` |
| `4` | Commit diff | Working tree / index diff | `⌥⌘4` toggles the preview slot |
| `5` | Git Output | Git Output | `⌥⌘5` aliases the preview toggle |

- Outside text inputs, `Tab` and `⇧Tab` move through the five logical targets. Focusing a hidden target reveals it. `4` and `5` switch the contents of the shared preview; the visibility toggle hides whichever is visible.
- Hiding the focused panel returns focus to the main list. When a refresh removes a focused child, restore a surviving workspace ancestor. Commands must still work if a commit removes the last diff.
- `RightPane` and `BottomDiff` are historical [focus identifiers](../crates/grove-core/src/model/command.rs), not placement rules. Retain the identifiers for keymap compatibility.

### 2.3 The two workspaces

```text
Changes — default layout
┌───────────────────────────────┬───────────────────────────────────────────────┐
│ 2  Files    Tree   Stage File │ 4  All | Unstaged | Staged      Hunk action   │
│ Staged                      1 │    Path · +/− · hunk count    Split | Unified │
│   M  routes.txt               ├───────────────────────────────────────────────┤
│ Unstaged                    1 │    Original             │ Modified            │
│   D  obsolete.txt             │                         │                     │
├───────────────────────────────┤                         │                     │
│ 3  Commit | Amend | Reword    │                         │                     │
│ Summary                       │                         │                     │
│ Description (optional)        │                         │                     │
│ □ Add Signed-off-by trailer   │                         │                     │
│ [         Commit (1)        ] │                         │                     │
│       Undo Last Commit        │                         │                     │
└───────────────────────────────┴─────────────────────────┴─────────────────────┘
```

Use the title-bar switch for either workspace. `⌘L` opens History; `⌘K` goes directly to the Changes composer. The Changes switch starts in Files. Switching tasks does not change the checked-out branch.

**Sizing rules** ([window](../crates/grove-ui/src/shell/mod.rs) · [splits](../crates/grove-ui/src/shell/workspace.rs)):

- Open at 1280 × 820 logical pixels; minimum 960 × 600. Drag dividers to resize. Do not depend on saved per-repository pane sizes.
- History shows Branches by default at widths of 1120 or more. Below that, collapse Branches first, not the inspector. Changes starts without the rail. Explicit rail choices are separate for the two tasks.
- History initially gives about 27% of window width to the inspector (300–420) and 40% of window height to the preview. The graph and inspector have independent scrolling.
- In Changes, the left stack starts at 30% of window width (342–450). The composer starts at 44% of window height (306–360), leaving room for feedback and Undo at minimum size. The preview takes the remaining width and full height. Hiding it lets the left stack expand.

### 2.4 Welcome screen

With no repository open, show Open Repository and recent repositories. The Home button or `⌘⇧O` also opens Welcome without closing existing tabs. Select a recent path to reopen it; pin it, reveal it in Finder or remove it from the recent list. Removal does not delete the repository. Show open errors here. A folder dropped into the window can open a repository.

## 3. View specifications

### 3.1 Sidebar

Place **Filter refs…** above All Commits, the current branch and collapsible Local Branches, Remotes and Tags. Keep the checked-out branch marker distinct from the selected history scope. `/` reveals and focuses the filter. Clicking a ref or pressing Return on it changes the graph scope, **not** the checkout. A branch switch made outside Grove refreshes the session through the watcher. Use the branch actions menu for checkout and the Sync dialog (§3.16) for transfers.

### 3.2 Commit graph

The header gives the active scope and commit count, plus First Parent and the remote visibility toggle. Render a virtualized two-line list: subject and relative time first; author, short SHA and ref badges second. Draw the colored lanes and merge connections alongside the rows. Keep selection legible independently of lane color. Selecting a commit updates the inspector and patch. Distinguish loading, no commits and failure; never invent an initial commit for an unborn branch.

### 3.3 Inspector

Show the short SHA and Copy SHA action, subject, author, time, parents, message and changed files. A long message scrolls with the inspector rather than growing the workspace. For a merge, label the parents P1, P2, etc. Choosing a parent changes the comparison base and therefore the files and patch. Selecting a file narrows the diff; All Files restores the commit-wide comparison.

### 3.4 Changes workspace

**Files.** Group rows by Conflicted, Staged, Unstaged and Untracked. Keep Staged and Unstaged as drop targets when empty. A partially staged file can appear in both; the group is part of the identity. Show a status letter, filename and path context. Offer Tree / Flat, folder disclosure, whole-file staging and discard. Conflict rows explain the limitation rather than offering ordinary patch operations.

**Composer.** Keep the summary, optional description, sign-off and submit action together. Template and Recent Messages fill an empty new-commit draft without overwriting work. Sign-off adds a `Signed-off-by` trailer; it does not enable cryptographic signing.

| Mode | What the action changes | Safeguard |
|---|---|---|
| Commit | Create a commit from the reviewed index | Require a summary and staged changes. The count is staged files, not selected rows. |
| Amend | Replace HEAD using the index and edited message | Confirm the rewrite. |
| Reword | Replace the last message while preserving the previous tree | Confirm the rewrite; leave unrelated staged changes in the index. |
| Undo Last Commit | Move a local branch back one commit without changing the index or working files | Confirm the target. Requires an available single parent and no conflicting operation. Not an undo for Discard. |

During a write, prevent duplicate submission. On success refresh Changes and History. On failure preserve the draft and show the Git error below Submit so a rejected hook can be corrected and retried. The output log keeps failed and successful attempts separate.

### 3.5 Diff viewer (IDEA-style)

The shared viewer shows path or file count, additions, deletions and hunk count. Split places the original on the left and modified content on the right. Unified shows both in one column. Keep layout, whitespace and previous/next hunk controls together. Clicking a ruler mark scrolls to the change in History. In Changes it also sets the current hunk. **2/7** means the second of seven hunks, not a line count.

History is read-only. Changes adds a scope strip and contextual actions above the viewer:

| Preview | `Space` in the diff | `⌫` in the diff |
|---|---|---|
| All | Read-only combined preview | Unavailable |
| Unstaged | Stage the selected lines or current hunk | Confirm discard of the selected lines or current hunk |
| Staged | Unstage the selected lines or current hunk | Unavailable |
| Whitespace filtered, unsupported or forced large preview | No partial writes | Unavailable |

Drag line numbers to select lines. Split selects one side; use Unified to select both sides of a replacement. Without a line selection, the indicated hunk is the target. Reject a stale preview rather than applying a patch to a different file or index.

Keep no selection, no difference for the current scope, loading and read failure distinct. For binary content show size information. For oversized content show the limit and an explicit load action. For a submodule pointer show the old and new revisions.

### 3.6 Merge view (IDEA-style) — proposed for M5

```
┌──────────────────────────────────────────────────────────────────────────────────────────────────┐
│ Resolve conflicts · src/graph/mod.rs        Conflicts 2 / 5   ↑ ↓   [Apply all non-conflicting ▾]│
├────────────────────────────┬──────────────────────────────────────┬──────────────────────────────┤
│ Current branch · main      │ Merge result                         │ Incoming branch · feature/x  │
│ (read-only)                │ (editable)                           │ (read-only)                  │
│                            │                                      │                              │
│   let a = 1;              »│   let a = 1;                         │   let a = 2;                «│
│ ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓     »│ ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓     ×│ ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓     «│
│                            │                                      │                              │
├────────────────────────────┴──────────────────────────────────────┴──────────────────────────────┤
│ ▸ Base version (read-only)                                                                       │
├──────────────────────────────────────────────────────────────────────────────────────────────────┤
│                  [Open in merge tool]  [Save ⌘S]  [Apply and mark resolved ⌘⏎]                   │
└──────────────────────────────────────────────────────────────────────────────────────────────────┘
```

**Semantic colors**, the same as in IDEA:

| Meaning | Color |
|---|---|
| Changed only in the current branch | Green (`conflict.ours.bg`) |
| Changed only in the incoming branch | Blue (`conflict.theirs.bg`) |
| Changed in both: a conflict | Red (`conflict.both.bg`) |
| Resolved | Gray (`conflict.resolved.bg`) |

**Actions**

| Location | Actions |
|---|---|
| Right edge of a block in the left pane | `»` accept left; `×` reject |
| Left edge of a block in the right pane | `«` accept right; `×` reject |
| An accepted block in the center pane | `×` undo this acceptance |
| Center pane | Edit directly |

**Avoiding the ours and theirs confusion**

The pane titles show branch names, never "ours" or "theirs". During a rebase, a line above the center pane explains: "Rebasing. The left side is the target branch; the right side is your commits."

**Keyboard**

In IDEA's merge dialog, "accept left", "accept right", and "apply non-conflicting changes" have no default shortcuts and have to be bound by the user (see the [JetBrains community discussion](https://intellij-support.jetbrains.com/hc/en-us/community/posts/115000265290-Keyboard-shortcuts-for-merging-conflicts)). Grove proposes default bindings for these frequent actions; see §6.7.

**Completion flow**

1. `⌘⏎` saves the result, marks the file resolved, and opens the next conflicted file automatically.
2. After the last file is resolved, a prompt says "All conflicts resolved" and offers to continue the merge or rebase.

**Non-text conflicts**: a single page shows information about both sides and offers "Keep the current branch's version" and "Keep the incoming branch's version".

**Fallbacks**: "Open in merge tool" and "Open in editor" are always available.

### 3.7 Blame — proposed for M4

- The file content is on the right; a narrow column on the left shows the commit summary, author, and relative time for each line.
- Consecutive lines from the same commit are merged into one block, colored by the commit's age.
- Hovering shows the full commit card; `⏎` locates the commit in the commit graph.
- Toolbar: revision picker, ignore whitespace, view the file at that revision, and file history.

### 3.8 Interactive rebase editor — proposed for M6

- Top to bottom is git's application order (oldest first), with a line at the top that says so.
- Each row: an action label, the SHA, and the commit summary. Action labels are colored: pick gray, reword yellow, edit blue, squash purple, fixup light purple, drop red.
- Rows are reordered by dragging, or with `⌥↑` and `⌥↓`.
- Single keys set the action: `p`, `r`, `e`, `s`, `f`, `d`.
- `⌘⏎` starts and `Esc` cancels. Once started, the status bar shows progress and offers continue, skip, and abort.

### 3.9 Recovery Center — proposed for M4

- The left side picks a ref, HEAD by default; the right side shows that ref's reflog as a timeline.
- Each entry: relative time, a description of the action (commit, checkout, reset, rebase…), the SHA, and the commit summary.
- Selecting an entry shows a preview: a summary of how it differs from the current state.
- Actions: "Create branch here" (safe, and the primary button) and "Restore the current branch to here" (requires confirmation; the dialog names the branch that will move and how many commits are affected).

### 3.10 Command palette and Quick Open

`⌘⇧P` opens a 640px command dialog. With an empty query, group registered commands by category. Rank query matches using fuzzy matching and command usage. Repository tools include Open in Terminal, Open in Editor, Reveal in Finder and Copy Repository Path. `⌘P` opens Quick Open for local and remote branches, tags and tracked files. Selecting a ref changes the graph scope without switching branches.

### 3.11 Shortcut cheat sheet

`?` opens a grouped reference for default shortcuts outside text inputs. `Esc` dismisses it. Keep the default hints aligned with the registered bindings. The sheet is not a live preview of user overrides; edit those from Settings → Key Bindings.

### 3.12 Settings

Open a separate settings window with `⌘,`. Use a category rail and a scrollable content area. `⌘W` in Settings closes that window, not a repository tab.

| Category | Controls |
|---|---|
| Appearance | Follow System, Light or Dark; Comfortable or Compact; code font size; translucent sidebar and title bar |
| Git | Terminal, editor, fetch on open, prune on fetch and default pull strategy. |
| Diff | Initial layout, whitespace handling and context lines for new tabs |
| Key Bindings | Keymap errors, file location, Open keymap.json, example and action names |
| Advanced | Log level, restore tabs on startup, show data directory |

### 3.13 Git Output

Open with `5` or the footer button. Show recorded Git writes for the active repository, not all reads or non-Git file edits. Display the redacted command, time, exit status and duration. Click to expand or collapse stdout and stderr, use Failures Only to narrow the list, and right-click to copy the command. Use `4` to resume patch review.

### 3.14 Status bar, notifications, and progress

The left side identifies the checked-out branch, watcher or write state and focused area. The right side includes non-default zoom, Git availability/version, Git Output and shortcut help. Surface invalid keymaps with a pointer to Settings. Show actionable errors near Files or Submit, not only in a transient notification.

### 3.15 Dialogs

Use a native confirmation prompt for destructive writes. Name the operation and path, selection or commit. Explain what is lost and what remains. A failed write must not look like cancellation. Cancelling a prompt must not change the worktree, index or branch.

- **Discard:** restore tracked content from the index or delete untracked content. A partial discard reverses only the reviewed lines or hunk. Staged content stays in the index. Undo Last Commit cannot recover discarded edits.
- **Batch discard:** preflight all files. Restoring tracked files and cleaning untracked files are separate steps, not one atomic transaction. Inspect Git Output on failure.
- **Amend / Reword / Undo:** show the rewrite target. A changed HEAD invalidates the old target; do not reuse a stale confirmation.

### 3.16 Sync

The cloud icon between Quick Open and Refresh opens **Fetch** without starting a transfer. **Commit & Push** opens **Push** after the local commit succeeds. If there are no remotes, both paths show **Add Remote** instead. The header identifies the repository; the remote picker lists configured names rather than asking the user to type one.

| Page | Review | Primary action |
|---|---|---|
| Fetch | Choose a remote or check all remotes. Pruning is independent and starts from the Git preference. | Fetch or Fetch All |
| Pull | Remote branch → read-only current branch. Select Merge, Rebase or Fast-forward only. | Pull… |
| Push | Local branch → editable remote branch. Show local and last known remote tips; optionally set upstream. | Push… or Push & Track… |
| Remotes | Choose an existing remote and enter a replacement URL, or open Add Remote for a separate name and URL. | Change URL… or Add Remote |

Keep **Push → More** separate from ordinary submission. Push All Tags acts on the selected remote. Force Push with Lease and Delete Remote Branch require a known tracking tip from the displayed snapshot. Do not substitute a new tip after prefetch. Keep Remove Remote separate from Change URL. Confirm destructive operations and name their targets. Cancelling a push never rolls back a local commit.

## 4. Interaction patterns

| User intent | Interaction | Boundary |
|---|---|---|
| Inspect a file | Click a row to load its patch; Return focuses the preview | Merely reviewing a file never stages it. |
| Select several files | `⌘`-click toggles a row; `⇧`-click selects a range of visible rows | Do not combine staging and unstaging in one write. |
| Move files between groups | Drag rows to Staged / Unstaged, use `Space`, or use the Files action | The focused list acts on whole files, not the visible hunk. |
| Act on a patch | Choose the scope and select lines or navigate to a hunk | Keep the reviewed scope, path and selection together; see §3.5. |
| Ignore untracked paths | Right-click → Add to .gitignore…; File → Edit .gitignore… also works without selection | Preview literal root-relative rules. Do not overwrite a concurrent edit. |
| Recover from a rejected commit | Read the inline failure, inspect Git Output, correct the cause, retry | Keep the draft and sign-off choice; never retry automatically. |
| Follow an external edit | Refresh the affected session and preview; `⌘R` is the fallback | Do not lose drafts or reset unaffected tabs. |

## 5. Visual design

### 5.1 Theme tokens

Use semantic tokens rather than encoding hex values in views. The [token definitions](../crates/grove-theme/src/tokens.rs) define the vocabulary. [Grove Light](../themes/grove-light.json) and [Grove Dark](../themes/grove-dark.json) define the palettes. The [GPUI adapter](../crates/grove-ui/src/theme/mod.rs) maps them to framework controls, including the distinct primary button states.

| Purpose | Token families and use |
|---|---|
| Surfaces | `bg.app`, `bg.sidebar`, `bg.card`, `bg.muted`, `bg.control`, `bg.elevated`, `bg.overlay` |
| Hierarchy | `fg.primary` for the task, `fg.secondary` for context, `fg.tertiary` for metadata, `fg.disabled` for unavailable controls |
| Selection and interaction | `bg.hover`, `bg.active`, `accent.subtle`, `focus.ring`, `border.default`, `border.strong` |
| Primary action | `accent.default`, `accent.hover`, `accent.active` paired with `fg.on-accent` |
| Git and feedback | `git.*` for file status, `status.*` for operation feedback, `lane.1`–`lane.8` for graph relationships |
| Patch semantics | `diff.add.*`, `diff.del.*`, `diff.hunk.*`; `conflict.*` reserved for the proposed merge view |

### 5.2 Material and layering

Keep the branch rail visually secondary. The title bar can share its material; the footer uses a quieter surface. Use continuous content panes with thin separators, not a rounded card per section. `bg.card` names the content surface, not a requirement to draw cards. Reserve elevation for overlays or the selected item in a segmented control. When translucency is unavailable or disabled, use opaque surfaces.

### 5.3 Typography

| Role | Default logical size | Use |
|---|---|---|
| Dialog / view title | 17 / 15 | Dialog headings, inspector subject and important state titles |
| Body / commit input token | 13 | File names, summaries, primary content; use semibold for headings |
| Secondary / caption | 12 / 11.5 | Controls, paths, counts, time and other supporting details |
| Code | 12, user adjustable | Monospaced code and patch text |

Use the system UI font (`.SystemUIFont`) and Menlo for monospace. Keep the filename prominent when space is tight; move parent directories to secondary text and make full paths discoverable. Do not let a long SHA, path or subject move essential actions out of reach.

### 5.4 Dimensions

Values below are GPUI logical pixels, not Retina backing pixels. Shared geometry lives in [widgets](../crates/grove-ui/src/widgets/mod.rs) and the theme metrics.

| Element | Baseline |
|---|---|
| Spacing | 4 base unit; 8 between related controls, 12 panel inset, 16 between main toolbar groups |
| Main title bar / panel toolbar / footer | 48 / 42 minimum / 30 |
| Standard button / icon button | 26 high / 26 × 26; 9 horizontal padding on text buttons |
| Segments | 24 high inside a 2 inset group; selected state uses a raised fill and stronger text |
| Sidebar and file rows | 32 Comfortable / 26 Compact |
| Two-line graph rows | 50 Comfortable / 44 Compact (base row + 18) |
| Status badge / primary submit | 18 square / 30 high |
| Control radius / divider | 6 / 1 |

Density changes list rhythm, not the standard hit area of toolbar buttons. Use the shared `button`, `icon_button`, `segments`, `segment`, `toolbar`, `heading`, `metadata` and `file_badge` helpers before adding view-specific geometry.

### 5.5 Icons

Use the GPUI Kit asset set loaded by the [application](../crates/grove-app/src/main.rs). Shared glyphs are 15px. Give icon-only actions an accessible name and a tooltip, including the shortcut where applicable. Retain status letters and addition/removal signs; color alone is not a label.

### 5.6 Motion

Panel changes should not delay focus or obscure a Git operation. Prefer direct state changes. If adding animations, respect Reduce Motion; M2 does not prescribe custom animation timings.

## 6. Keyboard

### 6.1 Design rules

These are macOS defaults from [the keymap](../crates/grove-ui/src/keymap/mod.rs), not every proposed product shortcut. Text entry takes precedence over unmodified shell shortcuts. Scope `Space` and `⌫` to the focused Changes surface. A discard shortcut opens a prompt; it never means immediate deletion. Keep menu actions, tooltips and shortcut help consistent with these defaults.

### 6.2 Global

| Key | Action |
|---|---|
| `⌘O` / `⌘⇧O` | Open a repository / toggle Welcome |
| `⌘W` / `⌘Q` | Close the active repository tab or Settings window / quit |
| `⌃Tab` or `⌘⇧]` | Next repository tab |
| `⌃⇧Tab` or `⌘⇧[` | Previous repository tab |
| `⌘⇧P` or `:` | Command palette |
| `⌘,` / `?` | Settings / shortcut reference |
| `⌘R` / `⌥⌘R` | Refresh repository / reveal in Finder |
| `⌘L` / `⌘K` | History graph / Changes composer |
| `⌥⌘1` / `⌥⌘3` / `⌥⌘4` | Toggle Branches / Inspector or Composer / preview (`⌥⌘5` also toggles preview) |
| `⌘+` or `⌘=` / `⌘−` / `⌘0` | Zoom in / out / reset |

### 6.3 General (focus not in an input field)

| Key | Action |
|---|---|
| `1`–`5` | Reveal and focus the area in §2.2 |
| `Tab` / `⇧Tab` | Cycle focus forward / backward |
| `j` or `↓` / `k` or `↑` | Next / previous selection in a list |
| `g` or Home / `⇧G` or End | First / last selection |
| `⏎` | Open a recent repository, apply a ref scope or focus the selected item's diff |

### 6.4 Commit graph and sidebar

| Key | Action |
|---|---|
| `/` | Reveal the branch rail and focus Filter refs… |
| `⌥⌘F` / `⌥⌘B` | Toggle First Parent / remote visibility |
| `⌘⇧C` | Copy selected commit SHA |
| `⏎` | In Branches, apply the scope. In the graph or inspector, focus Diff. No checkout. |

### 6.5 Changes workspace

| Key | Action |
|---|---|
| `Space` / `⌫` in Files | Stage or unstage selected files / request discard |
| `⏎` in Files | Focus the preview |
| `c` or `⌘K` | Focus the commit composer |
| `⌘⇧A` | Toggle Amend |
| `⌘⏎` | Submit the current mode, including confirmation where required |

### 6.6 Diff viewer

| Key | Action |
|---|---|
| `4` / `5` | Focus Diff / Git Output |
| `⌘D` / `⌥⌘W` | Toggle Split / Unified layout; toggle whitespace filtering, respectively |
| `F7` or `⌥↓` / `⇧F7` or `⌥↑` | Next / previous hunk; reveal the diff if needed |
| `Space` / `⌫` in Changes Diff | Stage or unstage / request discard for the eligible selection or hunk (§3.5) |

### 6.7 Merge view — proposed for M5

| Key | While editing | Action |
|---|---|---|
| `]`, `F7` | Same | Next conflict |
| `[`, `⇧F7` | Same | Previous conflict |
| `o` | `⌥O` | Accept left |
| `t` | `⌥T` | Accept right |
| `b` | `⌥B` | Accept both, left first |
| `⇧B` | `⌥⇧B` | Accept both, right first |
| `x` | `⌥X` | Ignore both |
| `a` | `⌥A` | Apply all non-conflicting changes |
| `⌘S` | Same | Save the result |
| `⌘⏎` | Same | Apply and mark resolved |
| `Esc` | — | Return to the conflicted file list |

"While editing" means the focus is in the text editor of the merge result.

### 6.8 Interactive rebase editor — proposed for M6

| Key | Action |
|---|---|
| `p`, `r`, `e`, `s`, `f`, `d` | Set to pick, reword, edit, squash, fixup, drop |
| `⌥↑`, `⌥↓` | Move up, move down |
| `⌫` | Set to drop |
| `⌘⏎` | Start the rebase |
| `Esc` | Cancel |

### 6.9 The keymap file

Open `~/Library/Application Support/Grove/keymap.json` from Settings → Key Bindings. Restart Grove after editing. Later entries in the same context take precedence. `null` unbinds a key. If validation fails, Grove keeps the default bindings and reports the error.

```json
{
  "bindings": [
    { "key": "ctrl-g t", "action": "grove::ToggleFileTree", "context": "ChangesList && !Input" },
    { "key": "cmd-k", "action": null }
  ]
}
```

Use GPUI notation with spaces between strokes. Check the active key contexts in [the shell](../crates/grove-ui/src/shell/mod.rs): for example `GroveShell`, `Graph`, `Sidebar`, `ChangesWorkspace`, `ChangesList`, `ChangesDiff` and `DiffViewer`. An action name is not a translated menu label.

## 7. Component mapping

| Surface | Implementation | Responsibility |
|---|---|---|
| Window and panels | [Shell](../crates/grove-ui/src/shell/mod.rs), [workspace](../crates/grove-ui/src/shell/workspace.rs) | GPUI Kit Root, TitleBar, horizontal and vertical resizable groups, tab strip and footer. The shell owns focus and action dispatch. |
| Repository context | [Session](../crates/grove-ui/src/shell/session.rs), [Welcome](../crates/grove-ui/src/shell/welcome.rs) | Per-tab data, navigation, recent repositories and open errors |
| History | [Graph](../crates/grove-ui/src/shell/graph_canvas.rs), [inspector](../crates/grove-ui/src/shell/inspector.rs) | Virtual rows, painted lanes and badges, parent and file selection |
| Changes | [Files and Output](../crates/grove-ui/src/shell/changes.rs), [composer](../crates/grove-ui/src/shell/composer.rs) | Grouped rows, drag targets, input and textarea drafts, confirmation and result feedback |
| Patch review | [Diff pane](../crates/grove-ui/src/shell/diff_pane.rs), [partial actions](../crates/grove-ui/src/shell/partial.rs) | Shared GPUI Diff, marker ruler, scope checks and selection mapping |
| Sync | [Dialog](../crates/grove-ui/src/shell/sync/dialog.rs), [view](../crates/grove-ui/src/shell/sync/dialog/view.rs), [transfer](../crates/grove-ui/src/shell/sync.rs) | Review snapshot, task-specific controls, confirmation and cancellable transfers |
| App-level surfaces | [Menu](../crates/grove-app/src/menu.rs), [palette](../crates/grove-ui/src/views/palette.rs), [shortcuts](../crates/grove-ui/src/views/shortcuts.rs), [settings](../crates/grove-ui/src/views/settings.rs) | Native menu, Command and Dialog overlays, separate preferences window |

Keep Git semantics in the existing services and adapters. Use the same action for equivalent menu, keyboard and toolbar paths. Do not add another dock, status strip or panel heading solely to duplicate a control already in context.

## 8. Accessibility and internationalization

- Keep focus distinguishable from selection: the panel has a focused top edge, controls have their own focus treatment, and selected rows have a separate fill. Provide roles, names and selected states for custom controls.
- The [contrast tests](../crates/grove-theme/src/contrast.rs) check designated foreground/background pairs in both built-in themes. They are not a full accessibility audit. Verify VoiceOver, larger text and keyboard-only operation separately.
- Respect Reduce Transparency when deciding whether to use translucent surfaces. Zoom is bounded to 80–200% and changes the window rem size; fixed pixel dimensions do not all scale with it.
- Prefer [locale entries](../locales/en-US.json) for user-facing text. Some controls still use English literals. Test longer labels before claiming complete localization.

## 9. Implementation notes

The [watcher bridge](../crates/grove-ui/src/shell/watch.rs) refreshes the affected repository after external changes. Preserve drafts and avoid reloading history for ordinary working-tree edits. A watcher warning must leave manual refresh usable.

When changing this baseline, check the following in a disposable repository:

1. Inspect History and Changes at 960 × 600 and 1280 × 820, in light and dark appearances. Check three tabs, both densities, long paths and scrollable commit messages.
2. Select a merge and change its comparison parent. Confirm that file counts and patch content agree with Git. Filtering refs must not change HEAD.
3. Stage only one of two hunks. Verify the index and working tree separately. Cancel a discard and confirm that nothing changed.
4. Reject a commit with a hook, inspect Git Output, retry the same draft, then check History and the resulting tree. Verify keyboard dispatch after the last diff disappears.
5. Hide panels, restore them with `1`–`5`, and close Settings with `⌘W` without closing the active tab. Check the log for late window events.

See the [GPUI acceptance test](../crates/grove-ui/src/shell/acceptance.rs) and [M2 acceptance notes](m2-acceptance.md) for automated coverage and reproduction. Keep future workflows in the proposed sections until their actions and safeguards exist.
