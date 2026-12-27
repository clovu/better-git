# M4 · History and the safety net

[Scope and thresholds](05-roadmap.md#m4-history-and-the-safety-net) · [Requirements](01-product-requirements.md)

Pending → In Progress → GUI Verification → Fixing → GUI Verification → Accepted. Only native interaction with an independent Git check counts for acceptance. Use isolated HOME, fixtures and local remotes. Performance evidence is additional, not a substitute for interaction.

| Requirement | Status | User outcome and native check |
| --- | --- | --- |
| HIST-05 | Accepted | Compare two graph selections, swap sides and check changed content against git diff. No checkout or edits. |
| HIST-09 | Accepted | Find commits by message, author, SHA, date and path. Open results in History, test no matches and time first results on 100k commits (<1s). |
| SEARCH-02 | Accepted | Quick Open jumps to commits and repositories as well as refs and files; check switching tabs preserves drafts. |
| HIST-06 file | Accepted | From a changed file follow renames and inspect earlier versions without checkout. |
| HIST-06 line | Accepted | Select a line and trace edits across revisions, compare with git log -L. |
| HIST-07 | Accepted | Blame 5k lines (<1s), reopen cached, ignore whitespace, navigate to originating commit. |
| SAFE-02 | Accepted | Find a discarded tip in a ref log after reset, preview and recover on a new branch. Cancel then confirm current branch restore. |
| STASH-01/02 save | Accepted | Save all or selected paths in Changes including optional untracked; verify unrelated work and index. |
| STASH-01/02 manage | GUI Verification | Inspect saved changes; apply, pop, cancel drop, drop. Check conflicts retain stash. |
| STASH-03 | Pending | Branch from saved work at its original base and verify restored files. |
| TAG-01 | Pending | List, create lightweight/annotated tags, detach, cancel deletion, delete; verify ref types. |
| TAG-02 | Pending | Publish tags via Sync and compare local and bare remote refs. |
| SYNC-06 | Pending | Open hosted commit, branch and comparison from History; check URL encoding and unsupported remotes. |
| SET-01/03 | Pending | Review five settings sections; change repository author, email and pull policy, reopen and verify next commit and config scope. |
| Independent product run | Pending | Fresh launch and data: open, switch, diff, stage/unstage, commit, history, search, inspect, branch, stash, tag, sync, recover and close. Check resize, keyboard, errors and state across tabs. |

## Native evidence

Baseline dc59bb9 (macOS debug, Better Git 0.1.0): Command-clicking a second commit changed Actions to Actions (2); its dialog offered cherry-pick and revert only.

### HIST-05 · Compare commits

In the isolated demo repository, selected two non-adjacent rows with Command-click → Actions (2) → Compare commits. Split showed 644f3af → e96fe5a (+2). Swap → Unified showed the reverse (−2), matching git diff --numstat. Escape preserved both selections. Comparing 4ef0b77 to e96fe5a showed identical contents (both trees c3bfb88). Fixed the singular file count and excess space below short patches, restarted and rechecked the window. HEAD stayed at e96fe5a, the index was clean and both local changes remained. The revision_actions_window regression also compares two non-HEAD commits before replay operations.

### HIST-09 · Commit search

Native macOS debug build, isolated demo and large repositories. Fixed initial focus, duplicate dialogs, duplicate empty and error messages and SHA scope labels. After restarting, the graph search accepted typing immediately; a missing title and since:2025-02-29 produced distinct feedback. Escape cleared then dismissed. Combined author, path, date and message matched 0e7016f. From main, Independent → Return selected b45808b on review-side and survived refresh without checkout. All Commits → 644f3af → Return showed the root and +alpha. Git confirmed main and both local changes unchanged. Added a regression for hexadecimal ref names shadowing SHA prefixes.

On a packed linear history (git rev-list --count HEAD = 100000), opening showed 60 rows in 118 ms. Searching Change number 0 returned one row in 415 ms. These are app debug timings from filter change through the next frame after rendering, including 100 ms debounce, not a CLI benchmark. Return scrolled to the last graph row and showed f9ea3db35089 and +abc, matching git log and git show. The large worktree remained clean.

### SEARCH-02 · Quick Open

On the isolated demo, Command-P → scln → Return selected 0e7016f (+beta). vtst selected tag v-test and showed two commits. b45808b then showed the commit outside that scope. Git confirmed HEAD stayed at e96fe5a, on main with both local changes intact. In Changes, Command-K → Preserve draft M4 → Quick Open lrg → dmo preserved the demo draft, untracked selection and diff without copying the draft to large.

Fast Return on dmo while opening Quick Open on 100k commits initially failed. Split worktree and repository results from background commit matching, restarted, then repeated Command-P → 160 ms → dmo → 100 ms → Return. This time demo opened on the first attempt.

After restoring desktop access, tested smptxt → sample.txt → Escape twice, main → four commits, vtst → two, and thln → 4ef0b77 (+gamma) outside the tag scope. Closed the large tab with Command-W and reopened via lrg. This exposed a misleading unborn HEAD during loading. Fixed the label, rebuilt and verified the title changed from Reading HEAD… to main. Repeated the rapid Return sequence from large with a blank composer back to demo, preserving Draft retained and sample.txt (+delta). Inspected both zoomed and normal windows. Both worktrees matched independent Git checks. File matching and cancellation were checked without launching an external editor.

### HIST-06 · File history

From the inspector clock and Changes → right-click → File History, followed five versions of doc space/笔记.txt, including 66156b5 with both names, to doc space/old [a].txt at 8d8d070. Confirmed the historical text with git show and the order with git log --follow. Fixed the narrow selection area and excessive space below short files, rebuilt and checked the one-commit and five-commit views at both window sizes. Escape dismissed the preview. From Changes, selecting bf90af2 → Show in History opened the correct graph row, inspector and beta → beta revised diff. HEAD stayed at b2d07c3, the index stayed clean and the local-only sixth line was untouched. An adapter regression covers a tab, brackets, deletion and missing paths.

### HIST-06 · Line history

Native debug build: clicked the second line of 笔记.txt at b2d07c3 and checked the four edits (including the indent, excluding the pure rename) against git log -L. Back to File → first line showed only +alpha. Repeated on the second line at bf90af2: two edits under old [a].txt. Checked compact and zoomed layouts. Clicking 8d8d070 opened Original notes with all five added lines. Git confirmed main, clean index and the same local-only addition. Adapter tests also check shifted lines, a colon in the path and invalid line numbers.

### HIST-07 · Blame

From File History, toggled Blame and Ignore whitespace on 笔记.txt. The second line changed from b2d07c3 to 3223b8c, matching git blame -w. Initially Return simply dismissed the dialog. After fixing dialog action routing and toggle visibility, restarted and verified Return selected Final wording. Switching revisions showed bf90af2 under the old path. Opening line history and going back retained the revision and blame mode.

On a separate 5,000-line file, the debug build recorded 14 ms cold, 39 and 40 ms on reopen after process restarts (cached=true), 70 ms cold with whitespace ignored. Measured from the blame request through the next frame after rendering. Confirmed separate SQLite entries per whitespace mode and verified blob validation and expiry in the store test. An earlier five-line run during window zoom logged 1,125 ms; subsequent five-line runs took 8–40 ms. These are individual observations, not a latency guarantee.

Scrolling initially clipped the only attribution of a long block and sometimes left stale hover details. Moved the label to the first fully visible row and added a hover card below the list. Rebuilt and retested scrolling over the gutter (Pat, f78fb98 at line 228), then over code to the end (card cleared). Checked both window sizes. Line 5000 → two edits → Back to File preserved the last page. Selecting the line 4999 attribution and pressing Return opened Original list and +5000. Checked against git blame, git log -L and git status; the worktree stayed clean and the renamed fixture retained its local change.

### SAFE-02 · Recovery Center

In a bundled throwaway fixture, reset main from 1f805a5 to ef86111. Verified only ef86111 remained in git rev-list --all. In the native app, opened History → Recovery Center, switched between HEAD, side and main reflogs, previewed the unreachable commit, and cancelled restore. Initially Cancel dismissed the whole center. Fixed this, redundant titles, the “0m ago” label and ambiguous confirmation text. Rebuilt and verified cancellation preserved the entry and typed name. Return → Create branch produced rescue-m4 at the saved SHA without changing main, the index or the checkout. The graph and sidebar refreshed. A dirty restore failed without changing the untracked draft. After moving the draft aside, confirmed a restore with 0 removed, 1 restored and 1 changed path. Checked main, the file contents, status and reflog against Git.

A separate CLI probe found reset --keep could replace an ignored file even though status was clean. Added a preflight on incoming paths and a second check at execution, also guarding the existing Keep reset. Restarted with an ignored collision at local. The preview named the path, blocked restore and still allowed creating saved-tip. Confirmed the ignored content remained intact. Moved it aside, reopened the center, restored main to 9dae316 and verified the tracked file, saved ignored file and clean status. Tests cover a collision appearing after preview and unrelated ignored output. At this checkpoint all 126 workspace tests, format, architecture, strict Clippy and diff checks passed.

### STASH-01/02 · Save from Changes

Native debug build in shelf.LIy3vV. Fixed a focus leak where typing a space could unstage a file behind the dialog. Relaunched, typed a multi-word message and cancelled with Escape: both versions intact. Tested empty Return, then saved only draft [1].txt via context menu and Return. Verified stash and second parent contain only this path, with edited and indexed contents respectively. Unrelated keep.txt remained MM with its original index and working contents (a temporary index prevents Git from capturing unrelated staged work).

Command-clicked notes and scratch 文, switched scopes, toggled untracked and clicked Stash 2 files. Verified the third parent, tracked diff and success notification. Saved all tracked only, leaving an untracked file. Checked zero-file disabled state, then saved all including untracked. Git stash list, stash show -u -p, diff and status confirmed four entries and a clean worktree matching the empty Changes view.

### STASH-01/02 · Manage saved work (GUI verification in progress)

- Opened Stashes in Changes on clean and dirty fixtures. Checked the empty state, switched entries, inspected the staged and working versions of draft [1].txt, and checked a third-parent scratch 文 diff. Apply restored MM with distinct contents and kept the entry. Cancelled Drop and verified the list. An external push while the browser was open shifted all indices; Apply rejected the stale slot without writing. An untracked collision stopped the restore before the tracked file changed.
- Reproduced a conflicting Apply after a divergent commit. Full Git stdout crowded Resolve out of Files. Kept details in Git Output and limited the inline error. Relaunched and resolved via Both; found stale conflict instructions after completion. Fixed and relaunched again in retry.vNRBFBGW. Verified the concise alert, visible Resolve, Both → Ready to apply → Apply and mark resolved, no stale warning, both lines staged, git ls-files -u empty and the original stash intact. Apply and Pop were disabled during conflicts.
- Escape failed on the empty browser. Added explicit focus and arrow navigation, relaunched and checked Escape on the empty list and Down/Up against actual saved content. Final Pop and Drop confirmations not yet verified in the GUI.
- Added a labeled accessibility group and fixed Escape on the Pop confirmation. After relaunch, Down → Pop → Escape returned to the same selection, with all four Git entries unchanged. The debug build passed 132 workspace tests, strict Clippy, architecture and formatting checks. The adapter tests include Pop, Drop, stale requests and conflict retention; these do not substitute for the pending GUI confirmations.
