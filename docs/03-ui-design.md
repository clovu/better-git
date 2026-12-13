# 03 · UI / UX design

> Version 0.1 draft · 2026-12-11 · Status: under review
>
> Related documents: [Product requirements](01-product-requirements.md) · [Architecture](02-architecture.md) · [Storage](04-storage-model.md) · [Roadmap](05-roadmap.md)
> The wireframes show structure and emphasis only, not the final visual design. Colors and sizes are initial values and will be adjusted in the visual review in M0.

## 1. From principles to interface

| Principle | What it means for the interface | What to avoid |
|---|---|---|
| Content first | Each view has a single visual focus; toolbars hold no more than seven actions | A row of dozens of icon buttons |
| Clear hierarchy | Three surface layers: material base, content cards, overlays. They are distinguished by background and border | Heavy shadows used to separate layers |
| A consistent focus model | Five focus areas; the same keys move the selection and trigger actions in every view | A different set of shortcuts for each panel |
| State → action → new state | After every operation: a status bar hint, the affected area updates, and the Git Output records the command | No visible change after an operation |
| Progressive disclosure | Advanced options live in the `…` menu, context menus, and the command palette | Dialogs crammed with options |
| Reversible first | Reversible operations run immediately and offer undo; only irreversible ones ask for confirmation | A confirmation dialog for every operation |
| Native feel | Follows macOS conventions: `⌘,` for settings, `⌘W` to close, `⌘T` for a new tab, `Esc` to cancel, `⏎` to confirm | Invented shortcuts that clash with the system |

Examples of state → action → new state:

| Operation | Immediate feedback | When it completes |
|---|---|---|
| Stage a file | The checkbox and the group count update immediately | The matching hunk in the diff is marked as staged |
| Commit | The commit button shows progress | A new commit appears at the top of the graph; the status bar updates; the composer is cleared |
| Check out a branch | The current-branch marker in the sidebar moves | The branch name in the status bar updates; the Git Output records `git switch` |
| fetch | The status bar shows progress | The status bar shows "Last fetched: just now"; new commits appear in the graph |

## 2. Window and layout

### 2.1 Main window (History workspace)

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ ●●●   acme-api ×   web ×   +              ⌘P Quick Open…           ↑2 ↓1   ⟳ │
├─────────────┬────────────────────────────────────────┬───────────────────────┤
│ 1 Sidebar   │ 2 Commit graph                         │ 3 Inspector           │
│ ⌕ Filter…   │                                        │                       │
│             │                                        │                       │
│ ● Changes 12│    ●  a1b2c3d  feat: add graph view  2h│ feat: add graph view  │
│ ○ History   │    │                                   │ a1b2c3d · 2 hours ago │
│             │    ●  9f8e7d6  fix: crash on open    1d│ [main] [origin/main]  │
│             │    ├─╮                                 │ ───────────────────── │
│ ▾ Local     │    ● │  Merge branch 'feature/graph'   │ Message body…         │
│   main   ✓  │    │ ●                                 │ ───────────────────── │
│   feature/x │    ●─╯                                 │ Changed files (4)     │
│ ▾ Remotes   │                                        │   M  src/graph/mod.rs │
│   ▾ origin  │                                        │   A  src/graph/lane.rs│
│ ▾ Tags      │                                        │                       │
│ ▾ Stash (2) │                                        │                       │
│             │                                        │                       │
├─────────────┴────────────────────────────────────────┴───────────────────────┤
│ 4 Diff  [Side by side | Unified]  [All | Unstaged | Staged]  Hunk 2/7  ↑↓ … ⤢│
│  12  12   fn layout(&mut self) -> Layout {                                   │
│  13      -     let lanes = self.lanes.clone();                               │
│      13  +     let lanes = self.take_lanes();                                │
├──────────────────────────────────────────────────────────────────────────────┤
│ ⎇ main ↑2 ↓1  ·  Clean  ·  Fetched 3 seconds ago              Git Output 5 ⌃ │
└──────────────────────────────────────────────────────────────────────────────┘```

- The title bar is transparent and shares its material with the sidebar. The traffic lights are positioned by gpui-kit's `TitleBar`.
- Repository tabs live in the title bar, in place of the window title.
- The commit graph is the main screen and always occupies the largest central area.
- The diff is docked at the bottom by default. The divider can be dragged, and the panel can be maximized.

### 2.2 Focus areas

| Number | Area | Contents | Initial size |
|---|---|---|---|
| 1 | Sidebar | Workspace entries, branches, remotes, tags, stashes, submodules, worktrees | 240px wide |
| 2 | Main list | The commit graph in the History workspace; the file list in the Changes workspace | Fills the remaining width |
| 3 | Right pane | The Inspector in the History workspace; the commit composer in the Changes workspace | 320px wide |
| 4 | Bottom | The diff viewer or the merge view | 40% of the height |
| 5 | Git Output | The git commands actually executed | Collapsed by default |

- `1` to `5` focus the corresponding area; `⌥⌘1` to `⌥⌘5` collapse or expand it.
- The minimum window size is 960 × 600. When the window is too narrow, the right pane collapses first.
- Panels are resized by dragging their dividers; double-clicking a divider restores the default size. The layout is saved per repository.

### 2.3 The two workspaces

| Workspace | Purpose | How to enter |
|---|---|---|
| History | Browse the commit graph and inspect commits and diffs | `⌘L`, or click "History" in the sidebar |
| Changes | Stage, commit, and resolve conflicts | `⌘K`, or click "Changes" in the sidebar |

Layout of the Changes workspace:

```
┌─────────────┬────────────────┬─────────────────────────────────┬───────────────────┐
│ 1 Sidebar   │ 2 Files        │ 4 Diff                          │ 3 Commit          │
│ ● Changes 12│ Conflicts (1)  │ src/graph/mod.rs     Hunk 2/7   │ ┌───────────────┐ │
│ ○ History   │   !  src/a.rs  │                                 │ │ Summary       │ │
│             │ Staged (2)     │  13    -  old                   │ └───────────────┘ │
│ …           │   M  layout.rs │         +  new    [Stage] [Drop]│ ┌───────────────┐ │
│             │   A  lane.rs   │                                 │ │ Description   │ │
│             │ Changes (9)    │                                 │ └───────────────┘ │
│             │   ?  tmp.log   │                                 │ ☐ Amend previous  │
│             │                │                                 │[Commit 3 files ⌘⏎]│
└─────────────┴────────────────┴─────────────────────────────────┴───────────────────┘```

### 2.4 Welcome screen

Shown when no repository is open.

```
┌──────────────────────────────────────────────────────────────────┐
│ ●●●                                                              │
│                                                                  │
│                              Grove                               │
│                                                                  │
│   Recent                                   Start                 │
│   ┌──────────────────────────────┐        [ Open…         ⌘O ]   │
│   │ acme-api         2 hours ago │        [ Clone…           ]   │
│   │ ~/code/acme-api              │        [ Initialize…      ]   │
│   ├──────────────────────────────┤                               │
│   │ web                yesterday │        Drop a folder here     │
│   │ grove             3 days ago │                               │
│   └──────────────────────────────┘                               │
│                                                                  │
│   ⌘1–9 recent repos   ⌘⇧P command palette   ? all shortcuts      │
└──────────────────────────────────────────────────────────────────┘```

## 3. View specifications

### 3.1 Sidebar

- At the top are the two workspace entries: "Changes" (with the number of uncommitted files) and "History".
- Below them are collapsible groups: local branches, remotes, tags, stashes, submodules, worktrees.
- Local branches are grouped into folders by their `/` prefix. The current branch has a ✓ and shows its ahead and behind counts.
- A filter box at the top (`⌘F`) narrows the tree to matching refs as you type.
- Keyboard: the arrow keys move through the tree; `⏎` checks out the selected branch. The other bindings are the same as in the commit graph.

### 3.2 Commit graph

| Item | Specification |
|---|---|
| Row | Ref badges, the commit summary, the author, and a relative time; hovering shows the full summary |
| Lanes | Eight colors used in rotation, assigned as lanes are allocated and released; merges and forks use smooth curves |
| Ref badges | The current branch is solid in the accent color; local branches are outlined; remote branches and tags have a muted fill; a detached HEAD gets its own hint |
| Scope | A toolbar dropdown: all branches, the current branch, or a specific branch |
| Top | When there are uncommitted changes, a row "Uncommitted changes (12)" sits above the graph; `⏎` opens the Changes workspace |
| Loading | The first screen appears first and more rows load as you scroll down; a background update shows "Updating…" in the top right corner |
| Empty state | The repository has no commits yet: a prompt to make the first commit |

### 3.3 Inspector

- Upper part: the commit summary, the SHA (click to copy), the author with an avatar placeholder, the absolute time, the parents, and the ref badges.
- Middle part: the full commit message, selectable and copyable.
- Lower part: the list of changed files (tree or flat) with status letters and added and removed line counts.
- Selecting a file shows it in the diff at the bottom.
- When two commits are selected, the Inspector switches to "Compare" mode and shows the commits and files between them.

### 3.4 Changes workspace

- The file list has four groups: Conflicted, Staged, Changes, and Untracked. Each group has a count.
- Tree and flat views can be switched. Each row has a checkbox, a status letter, and a path.
- Dragging a file onto the "Staged" group stages it.
- The commit composer is in the right pane: a summary field and a description field, an "Amend previous commit" toggle, and a commit button that states how many files will be committed.
- When nothing is staged, the button reads "Commit all changes" and asks for confirmation when clicked.
- When a commit fails (for example, a hook rejects it), git's output is shown in place below the composer instead of in a dialog.

### 3.5 Diff viewer (IDEA-style)

**Toolbar**, from left to right: the file path with "Hunk n / m"; previous and next hunk; the layout switch (side by side, unified); the comparison scope (all, unstaged, staged, shown only in the Changes workspace); whitespace handling; a `…` menu; and maximize.

**Side-by-side layout**

```
  12  12 │ fn layout(&mut self) -> Layout {       │ fn layout(&mut self) -> Layout {
  13     │ -    let lanes = self.lanes.clone();   │ 
      13 │                                        │ +    let lanes = self.take_lanes();    [Stage] [Drop]
  14  14 │      Lane::assign(&commits)            │      Lane::assign(&commits)
  15  15 │          .with(self.opts)              │          .with(self.opts)```

- The old version is on the left and the new version on the right.
- Between the two line number columns is the action lane. Hovering a hunk shows `»` (stage this hunk) and `×` (discard this hunk).
- In the "all" scope, staged hunks are drawn in muted colors with a check mark.

**Unified layout**: a single column with `-` and `+` lines; the same two actions appear at the top right corner of each hunk.

**Change marker ruler**: a vertical strip next to the scrollbar that marks every hunk by color. Clicking a mark jumps to it; the current viewport is highlighted.

**Colors**

| Meaning | Background | Emphasis |
|---|---|---|
| Added | `diff.add.bg` | `diff.add.bg.strong` |
| Removed | `diff.del.bg` | `diff.del.bg.strong` |
| Hunk header | `diff.hunk.bg` | — |

**Special states**

| Situation | Display |
|---|---|
| Binary file | "Binary file, contents not shown", with the file size and "Show in Finder" |
| Very large file | A notice of the file size, with "Show anyway" |
| Whitespace-only differences | A notice, with "Show whitespace differences" |
| Added or removed file | Only one side is shown |
| Submodule pointer change | The old and new commits |

### 3.6 Merge view (IDEA-style)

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
└──────────────────────────────────────────────────────────────────────────────────────────────────┘```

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

In IDEA's merge dialog, "accept left", "accept right", and "apply non-conflicting changes" have no default shortcuts and have to be bound by the user (see the [JetBrains community discussion](https://intellij-support.jetbrains.com/hc/en-us/community/posts/115000265290-Keyboard-shortcuts-for-merging-conflicts)). Grove provides default bindings for these frequent actions; see §6.7.

**Completion flow**

1. `⌘⏎` saves the result, marks the file resolved, and opens the next conflicted file automatically.
2. After the last file is resolved, a prompt says "All conflicts resolved" and offers to continue the merge or rebase.

**Non-text conflicts**: a single page shows information about both sides and offers "Keep the current branch's version" and "Keep the incoming branch's version".

**Fallbacks**: "Open in merge tool" and "Open in editor" are always available.

### 3.7 Blame

- The file content is on the right; a narrow column on the left shows the commit summary, author, and relative time for each line.
- Consecutive lines from the same commit are merged into one block, colored by the commit's age.
- Hovering shows the full commit card; `⏎` locates the commit in the commit graph.
- Toolbar: revision picker, ignore whitespace, view the file at that revision, and file history.

### 3.8 Interactive rebase editor

- Top to bottom is git's application order (oldest first), with a line at the top that says so.
- Each row: an action label, the SHA, and the commit summary. Action labels are colored: pick gray, reword yellow, edit blue, squash purple, fixup light purple, drop red.
- Rows are reordered by dragging, or with `⌥↑` and `⌥↓`.
- Single keys set the action: `p`, `r`, `e`, `s`, `f`, `d`.
- `⌘⏎` starts and `Esc` cancels. Once started, the status bar shows progress and offers continue, skip, and abort.

### 3.9 Recovery Center

- The left side picks a ref, HEAD by default; the right side shows that ref's reflog as a timeline.
- Each entry: relative time, a description of the action (commit, checkout, reset, rebase…), the SHA, and the commit summary.
- Selecting an entry shows a preview: a summary of how it differs from the current state.
- Actions: "Create branch here" (safe, and the primary button) and "Restore the current branch to here" (requires confirmation; the dialog names the branch that will move and how many commits are affected).

### 3.10 Command palette and Quick Open

- A centered overlay, 640px wide.
- At the top are the input field and scope tabs: All, Commands, Branches, Files, Commits, Repositories. `Tab` cycles the scope.
- An empty query shows recent commands and suggestions based on the current state, such as "Stage all" next to "3 files are not staged".
- Each row: an icon, a title, its group, and a shortcut hint.
- Fuzzy matching highlights the matched characters; recency and frequency contribute to the ranking.
- Unavailable commands are still listed, but grayed out with the reason on the right, such as "No staged changes".

### 3.11 Shortcut cheat sheet

Opened with `?`. It lists the bindings available in the current focus area, grouped by area, with "Open the keymap file" at the bottom.

### 3.12 Settings

A separate window (`⌘,`) with categories on the left:

| Category | Contents |
|---|---|
| Appearance | Follow system, light, dark; theme; density; font size; translucency |
| Git | User name and email; default pull strategy; when to fetch; remote management; credentials |
| Diff | Default layout; whitespace handling; context lines; tab width; syntax highlighting |
| Key bindings | Presets; search bindings; open the keymap file |
| Advanced | Log level; cache usage and "Clear cache"; show the data directory in Finder |

### 3.13 Git Output

- One line per command: time, command text (monospace), duration, exit code.
- Expanding a line shows stdout and stderr.
- A filter shows failures only. The context menu copies the command.
- Credentials are redacted.

### 3.14 Status bar, notifications, and progress

- Left side of the status bar: the current branch, its upstream, the ahead and behind counts, and a summary of the working tree.
- Center of the status bar: the operation in progress with its progress bar and a cancel button.
- Right side of the status bar: the time of the last fetch and the Git Output toggle.
- Notifications appear in the bottom right corner. Success notices disappear after 4 seconds and offer "Undo" where applicable. Error notices stay until dismissed and offer "Show output".

### 3.15 Dialogs

A confirmation for a destructive action:

```
┌────────────────────────────────────────────────────┐
│ Discard changes in 3 files?                        │
│                                                    │
│ This cannot be undone. Uncommitted changes in      │
│ these files will be deleted:                       │
│   src/graph/mod.rs                                 │
│   src/graph/lane.rs                                │
│   README.md                                        │
│                                                    │
│                      [ Cancel Esc ]  [ Discard ⏎ ] │
└────────────────────────────────────────────────────┘```

- The title is "action + target". The body states the consequences, and details use a monospace font.
- The confirm button uses the danger color and names the action. `⏎` confirms and `Esc` cancels.
- Failed operations do not use dialogs; they are shown in place.

## 4. Interaction patterns

| Pattern | Specification |
|---|---|
| Selection | Click selects one; `⌘`-click adds to the selection; `⇧`-click selects a range; on the keyboard, the arrow keys combine with `⇧` |
| Drag and drop (v0.1) | Files dragged onto the "Staged" group; a folder dragged into the window opens the repository |
| Drag and drop (P1) | Branch onto branch means merge or rebase; commit onto branch means cherry-pick |
| Context menus | Available for commits, branches, tags, stashes, files, hunks, and remotes; items show their shortcuts; the first item matches `⏎` |
| Hover | Commit rows show the full message; ref badges show upstream information; hunks show the original lines |
| Empty state | An icon, one sentence, one primary action, and its shortcut |
| Loading | Skeleton screens for lists; operation progress in the status bar; input is never blocked |

## 5. Visual design

### 5.1 Theme tokens

The token types and loading are described in [Architecture](02-architecture.md) §4.4. The tables below give the initial values of the two built-in themes.

**Core tokens**

| Token | Light | Dark | Purpose |
|---|---|---|---|
| `bg.app` | `#ECECEE` | `#1C1D20` | Window base |
| `bg.sidebar` | `#F4F5F7B8` | `#26272BB3` | Material tint of the sidebar and title bar |
| `bg.card` | `#FFFFFF` | `#232428` | Content cards |
| `bg.muted` | `#F6F7F9` | `#2A2B30` | Table headers, line number gutters, label backgrounds |
| `bg.control` | `#EFEFF2` | `#33343A` | Input fields, secondary buttons |
| `bg.hover` | `#0000000A` | `#FFFFFF0D` | Hover |
| `bg.active` | `#00000014` | `#FFFFFF1A` | Pressed |
| `bg.elevated` | `#FFFFFF` | `#2F3036` | Overlays, menus, dialogs |
| `bg.overlay` | `#00000033` | `#00000066` | Modal scrim |
| `fg.primary` | `#1D1D1F` | `#F2F2F4` | Body text |
| `fg.secondary` | `#6E6E73` | `#A1A1A8` | Secondary text |
| `fg.tertiary` | `#9B9BA1` | `#6F6F76` | Captions |
| `fg.disabled` | `#C0C0C6` | `#55555C` | Disabled |
| `fg.on-accent` | `#FFFFFF` | `#FFFFFF` | Text on the accent color |
| `border.default` | `#E2E3E7` | `#383940` | Borders and dividers |
| `border.strong` | `#CDCED3` | `#4A4B53` | Control borders |
| `focus.ring` | `#007AFF8C` | `#0A84FF8C` | Focus ring |
| `accent.default` | `#007AFF` | `#0A84FF` | Primary buttons, the current branch, selection |
| `accent.hover` | `#0A6FE3` | `#3D96FF` | |
| `accent.active` | `#075FC4` | `#5CA8FF` | |
| `accent.subtle` | `#007AFF1A` | `#0A84FF26` | Background of selected rows |
| `status.success` | `#34C759` | `#32D74B` | |
| `status.warning` | `#FF9500` | `#FF9F0A` | |
| `status.danger` | `#FF3B30` | `#FF453A` | |

**Git semantics**

| Token | Light | Dark |
|---|---|---|
| `git.added` | `#1A7F37` | `#3FB950` |
| `git.deleted` | `#CF222E` | `#F85149` |
| `git.modified` | `#9A6700` | `#D29922` |
| `git.renamed` | `#0969DA` | `#58A6FF` |
| `git.untracked` | `#6E7781` | `#8B949E` |
| `git.conflict` | `#CF222E` | `#F85149` |

**Diff**

| Token | Light | Dark |
|---|---|---|
| `diff.add.bg` | `#E3F5E8` | `#2EA04326` |
| `diff.add.bg.strong` | `#A9E8B8` | `#2EA04366` |
| `diff.add.fg` | `#167732` | `#3FB950` |
| `diff.del.bg` | `#FDEBE9` | `#F8514921` |
| `diff.del.bg.strong` | `#FFC4C0` | `#F8514966` |
| `diff.del.fg` | `#CF222E` | `#FF7B72` |
| `diff.hunk.bg` | `#EEF3FA` | `#1E2530` |
| `diff.hunk.fg` | `#5A6B82` | `#8B98AC` |

**Merge**

| Token | Light | Dark |
|---|---|---|
| `conflict.ours.bg` | `#E3F5E8` | `#2EA04326` |
| `conflict.theirs.bg` | `#E3EDFD` | `#388BFD26` |
| `conflict.both.bg` | `#FDEAE8` | `#F8514933` |
| `conflict.resolved.bg` | `#F1F2F4` | `#2A2B30` |

**Commit graph lanes**

| Token | Light | Dark |
|---|---|---|
| `lane.1` | `#0969DA` | `#58A6FF` |
| `lane.2` | `#1A7F37` | `#3FB950` |
| `lane.3` | `#9A6700` | `#D29922` |
| `lane.4` | `#8250DF` | `#A371F7` |
| `lane.5` | `#BF3989` | `#F778BA` |
| `lane.6` | `#0E7C86` | `#39C5CF` |
| `lane.7` | `#BC4C00` | `#F0883E` |
| `lane.8` | `#CF222E` | `#FF7B72` |

Colors are written as `#RRGGBB` or `#RRGGBBAA`. Every foreground and background combination has to pass the contrast test in `grove-theme`.

### 5.2 Material and layering

- The sidebar and title bar use a translucent material that lets what is behind the window show through.
- The commit graph, the Inspector, and the diff are each a rounded card floating above the material, with 8px between cards.
- The material falls back to opaque in these cases: the system has "reduce transparency" turned on; the platform does not support blur; the user turned translucency off in the settings.
- Dark and light are designed as separate sets rather than a simple color inversion. In dark mode, large areas of saturated color are avoided.

### 5.3 Typography

| Use | Font | Size | Line height |
|---|---|---|---|
| Interface body text | System UI font | 13px | 18px |
| Secondary text | System UI font | 12px | 16px |
| Captions | System UI font | 11px | 14px |
| View titles | System UI font, Medium | 15px | 20px |
| Dialog titles | System UI font, Semibold | 17px | 22px |
| Code and SHAs | SF Mono, falling back to JetBrains Mono and Menlo | 12px | 18px |
| Commit message input | SF Mono, with the same fallbacks | 13px | 19px |

gpui-kit's default font size is 16px. The theme bridge changes the interface font size to 13px, and the components scale accordingly.

### 5.4 Dimensions

| Item | Value |
|---|---|
| Spacing base unit | 4px; commonly 4, 8, 12, 16, 24 |
| Control corner radius | 6px |
| Card corner radius | 10px |
| Overlay corner radius | 12px |
| Primary buttons and segmented controls | Capsule shaped |
| Title bar height | 34px |
| Toolbar height | 36px |
| List row height | 28px comfortable; 24px compact |
| Border width | 1px |
| Overlay shadow | 0 8px 28px rgba(0, 0, 0, 0.14) |

Density has two levels: comfortable and compact. The compact level reduces row heights and spacing but keeps the font size.

### 5.5 Icons

- Icons come from the set bundled with gpui-kit; no second icon set is introduced.
- Toolbar icons are 16px and inline icons are 14px.
- Every icon button must have a tooltip that includes its shortcut.

### 5.6 Motion

| Situation | Duration |
|---|---|
| Hover and press | 120ms |
| Panel collapse and expand | 180ms |
| Overlay appear and disappear | 220ms |

All transitions use ease-out. When the system has "reduce motion" turned on, every transition duration becomes 0.

## 6. Keyboard

### 6.1 Design rules

1. Keys without modifiers only take effect when the focus is not in a text input.
2. Destructive actions always require confirmation and are never placed on a single key that is easy to press by accident.
3. A key keeps the same kind of meaning across views. For example, `Space` always toggles and `⏎` is always the primary action.
4. IDEA's bindings are borrowed where they do not clash with macOS: `F7` and `⇧F7` to move between hunks, `⌘K` to commit, `⌘⇧K` to push, `⌘D` to view the diff.
5. Every binding can be changed in the keymap file.

### 6.2 Global

| Key | Action |
|---|---|
| `⌘⇧P`, `:` | Command palette |
| `⌘P` | Quick Open |
| `⌘⇧F` | Search commits |
| `⌘E` | Switch repository |
| `⌘T` | New repository tab |
| `⌘W` | Close tab |
| `⌘⇧[`, `⌘⇧]` | Previous and next tab |
| `⌘1` … `⌘9` | Switch to the nth tab |
| `⌘K` | Switch to Changes and focus the commit composer |
| `⌘L` | Switch to History and focus the commit graph |
| `⌘D` | Focus the diff panel |
| `⌘B` | Branch actions popup |
| `⌘N` | New branch |
| `⌘⇧K` | Push |
| `⌘R`, `F5` | Refresh |
| `⌘Z`, `⌘⇧Z` | Undo, redo |
| `⌘,` | Settings |
| `⌘F`, `/` | Find in the current view |
| `⌘[`, `⌘]` | Navigate back and forward |
| `⌘+`, `⌘-`, `⌘0` | Zoom the interface |
| `⌘⇧'` | Maximize the current panel |
| `⌘⇧F12` | Focus mode |
| `⌥⌘1` … `⌥⌘5` | Collapse or expand the nth area |
| `?` | Shortcut cheat sheet |

In v0.1, `⌘Z` only covers staging-type interface operations. Undoing operations that change refs is [FR-SAFE-03](01-product-requirements.md#311-safety-net), which is P1.

### 6.3 General (focus not in an input field)

| Key | Action |
|---|---|
| `1` … `5` | Focus the nth area |
| `Tab`, `⇧Tab` | Cycle through the focus areas |
| `↑`, `↓` or `k`, `j` | Move the selection |
| `←`, `→` or `h`, `l` | Collapse and expand; in the side-by-side view, switch sides |
| `⇧↑`, `⇧↓` | Extend the selection |
| `⏎` | Primary action |
| `Space` | Toggle |
| `⌫` | Delete or discard (requires confirmation) |
| `Esc` | Return to the previous focus, close an overlay, clear a filter |
| `Home`, `End` | Jump to the beginning or the end |

### 6.4 Commit graph and sidebar

| Key | Action |
|---|---|
| `⏎` | Check out the selected branch; for a commit, enter detached HEAD with a prompt |
| `Space` | Mark or unmark "compare selected" |
| `n` | Create a branch at the selection |
| `t` | Create a tag at the selection |
| `m` | Merge the selected branch into the current branch |
| `r` | Rebase the current branch onto the selection |
| `c` | Cherry-pick the selected commits |
| `v` | Revert the selected commits |
| `e` | Reword the selected commit's message |
| `⇧R` | Reset the current branch to the selection |
| `⌫` | Delete the selected branch or tag |
| `⌘C` | Copy the SHA |

### 6.5 Changes workspace

| Key | Action |
|---|---|
| `Space` | Stage or unstage |
| `a` | Stage all; when everything is staged, unstage all |
| `⌫` | Discard (requires confirmation) |
| `i` | Add to `.gitignore` |
| `⏎` | Open the diff and focus it |
| `e` | Open in an editor |
| `c`, `⌘K` | Focus the commit composer |
| `⌘⏎` | Commit |
| `⌘⇧A` | Toggle "Amend previous commit" |

### 6.6 Diff viewer

| Key | Action |
|---|---|
| `]`, `F7` | Next hunk |
| `[`, `⇧F7` | Previous hunk |
| `Space` | Stage or unstage the current hunk; with a line selection, the selected lines |
| `v` | Start or end a line selection |
| `⌫` | Discard the current hunk (requires confirmation) |
| `m` | Toggle side-by-side and unified |
| `w` | Cycle whitespace handling |
| `z` | Collapse or expand unchanged regions |
| `-`, `=` | Decrease and increase context lines |
| `⌘C` | Copy the selected lines |

### 6.7 Merge view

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

### 6.8 Interactive rebase editor

| Key | Action |
|---|---|
| `p`, `r`, `e`, `s`, `f`, `d` | Set to pick, reword, edit, squash, fixup, drop |
| `⌥↑`, `⌥↓` | Move up, move down |
| `⌫` | Set to drop |
| `⌘⏎` | Start the rebase |
| `Esc` | Cancel |

### 6.9 The keymap file

Located at `~/Library/Application Support/Grove/keymap.json`. Later entries override earlier ones, and the user's entries override the defaults.

```json
{
  "bindings": [
    { "key": "cmd-shift-p", "action": "grove::ShowCommandPalette" },
    { "key": "space", "action": "grove::ToggleStage",
      "context": "ChangesList || DiffViewer" },
    { "key": "cmd-k", "action": null }
  ]
}
```

- An `action` of `null` removes a binding.
- `context` is a condition expression. Available conditions: `ChangesList`, `Graph`, `Sidebar`, `DiffViewer`, `MergeView`, `MergeEditing`, `TextInput`, `Palette`, `Dialog`, and their `!` negations.
- Keys are written in gpui's notation; multi-key sequences are separated by spaces.
- The shortcuts shown in the command palette are resolved directly from the bindings in effect and never need to be maintained by hand.

## 7. Component mapping

Grove's own widgets are built on gpui-kit 0.13.0. The component library's types do not leave `grove-ui`.

| Grove needs | gpui-kit component | What Grove builds itself |
|---|---|---|
| Window skeleton | `Root`, `TitleBar`, `Dock`, `Sidebar`, `StatusBar`, `Toolbar` | Saving and restoring the layout |
| Repository tabs | `Tabs` | Styling inside the title bar |
| Commit graph list | `VirtualList` | Drawing lanes and connections |
| File tree and file list | `Tree`, `List` | The checkbox column and grouping |
| Buttons, inputs, selection | `Button`, `Input`, `Select`, `Checkbox`, `Switch` | — |
| Commit message input | `Editor` | Width hints for the summary and description |
| Diff viewer | `Diff` | The stage, unstage, and discard actions; the change marker ruler |
| Merge view | `Editor`, `Resizable` | Three-pane alignment, synchronized scrolling, accept actions |
| Command palette | `Command`, `Dialog` | Fuzzy matching, ranking, scope switching |
| Menus | `Menu` | — |
| Dialogs and notifications | `Dialog`, `Notification`, `Progress` | Wording templates for destructive actions |
| Settings | `Settings`, `Form` | The contents of each category |
| Key hints | `Kbd` | — |

The component library's limits create two main risks, each with a fallback:

| Risk | Fallback |
|---|---|
| Alignment and synchronized scrolling of three `Editor`s cannot be achieved, or perform poorly | Ship the inline conflict mode first. `DiffFile::parse_conflicts` has built-in accept current, accept incoming, and accept both |
| The marker lane of the `Diff` component is not sufficient | Draw an action lane inside `grove-ui` and overlay it on the component |

Both are verified with a technical spike at the start of M1 and M5 respectively.

## 8. Accessibility and internationalization

| Item | Specification |
|---|---|
| Focus ring | 2px in `focus.ring`, always visible |
| Contrast | The built-in themes pass an automated contrast test; third-party themes produce a warning but are not blocked |
| Reduce motion | Read from the system settings; transition durations become 0 |
| Reduce transparency | Read from the system settings; materials fall back to opaque |
| Zoom | `⌘+`, `⌘-`, `⌘0`, from 80% to 200% |
| Interface language | All strings go through the translation function; layouts tolerate changes in text length |

## 9. Implementation notes

| Topic | Notes |
|---|---|
| Commit graph | The list is virtualized and only visible rows are rendered; lanes and connections are drawn per row in a custom element |
| Diff | The patch text is produced by grove-git and handed to the `Diff` component; highlighting runs on a background thread |
| Merge | The two side `Editor`s are read-only; conflicts are marked with range decorations; accept actions are gutter buttons; the ruler uses the overview ruler decorations |
| Command palette | Fuzzy matching runs on a background thread; input is debounced by 30ms |
| State refresh | File events are debounced by 50ms; multiple updates within one frame are merged into a single render |
| Large lists | Row heights are fixed; selection and hover state do not trigger a re-layout of row content |
