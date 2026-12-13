# Research: Git client pain points and needs

> Research date: 2026-12-11. Sources are public community discussions (Hacker News, Reddit, GitHub and Jira issues, official blogs).
> Links were collected by the research tool and serve as internal evidence; verify each one before citing it externally.
>
> This is a condensed version of the original research. The section codes (A–H) and the capability ranking (W1–W10) are referenced by the traceability matrix in [Product requirements](../01-product-requirements.md).

## Summary

1. **Performance** is the most frequent complaint: Electron-based clients stall on large repositories and large diffs.
2. **Cluttered UI** comes next: features piled up and layouts that are hard to follow. A "simple Git GUI" is itself an unsolved problem.
3. **Subscriptions and mandatory accounts** trigger strong backlash. One-time purchases (Fork, Sublime Merge) are received best.
4. **Keyboard support** is a common weakness of GUI clients and a main reason terminal users stay where they are.
5. Unmet needs cluster around four topics: global undo and safety nets, smooth conflict resolution, PR and CI integration, and getting keyboard control and graphics in one tool.

## 1. Pain points by category

Severity reflects how often the complaint comes up and how strongly people feel about it.

### A. Performance and footprint — high

- Electron apps lagging on large repositories and large diffs is the top complaint. GitKraken is described as slow on account of Electron ([HN](https://news.ycombinator.com/item?id=18030725)). GitHub Desktop users report freezes even on small repositories ([Reddit](https://www.reddit.com/r/github/comments/1vg57x7/), [desktop#20059](https://github.com/desktop/desktop/issues/20059)). A comparison review finds Electron-based clients (GitKraken, Sourcetree, GitHub Desktop) struggling with monorepos ([comparison](https://dev.to/_d7eb1c1703182e3ce1782/best-git-gui-clients-in-2025-gitkraken-sourcetree-fork-and-more-compared-4gjd)).
- Sourcetree has memory leaks that lock up the UI ([SRCTREEWIN-1691](https://jira.atlassian.com/browse/SRCTREEWIN-1691)), crashes after updates ([Reddit](https://www.reddit.com/r/atlassian/comments/1gedd07/), [SRCTREE-5769](https://jira.atlassian.com/browse/SRCTREE-5769)), and stalls every few seconds on Windows ([Reddit](https://www.reddit.com/r/sourcetree/comments/gdden2/)).
- One developer has already rewritten a client in Rust because large repositories and large diffs hurt too much (GitComet, [HN](https://news.ycombinator.com/item?id=47426506)).

### B. Cluttered and anti-minimal UI — high

- Having tried Sourcetree, GitKraken, VS Code, and GitHub Desktop, users describe thousands of UI elements, text everywhere, and random layouts. Sourcetree gets uninstalled out of pure frustration ([HN](https://news.ycombinator.com/item?id=33740619)).
- "SourceTree is a god awful nightmare of a UI": every action is preceded by double-checking checkboxes ([HN](https://news.ycombinator.com/item?id=11208372)).

### C. Pricing and subscriptions — high

- GitKraken drew a fierce reaction for rising renewal prices, paywalling operations on private repositories, and requiring an account ([Reddit](https://www.reddit.com/r/git/comments/dteg1c/), [Reddit](https://www.reddit.com/r/git/comments/d6u2q4/)).
- Tower's annual subscription annoys individual users ([HN](https://news.ycombinator.com/item?id=33740619)).
- Users move to one-time-purchase products such as Fork and Sublime Merge.

### D. Insufficient keyboard support — medium

- "A GUI should be fully drivable from the keyboard" ([HN](https://news.ycombinator.com/item?id=49479837)).
- gitui and lazygit users treat Vim-style, keyboard-only, fast and intuitive operation as the core selling point ([HN](https://news.ycombinator.com/item?id=38905019)). GUI clients generally lack a consistent shortcut system.

### E. Diff and staging experience — medium

- JetBrains products and Sublime Merge are praised for hunk and line-level staging, which suggests most clients do it poorly ([HN](https://news.ycombinator.com/item?id=33740619)).
- Sublime Merge has no convenient way back to the conflict window after a conflict is resolved ([sublime_merge#1869](https://github.com/sublimehq/sublime_merge/issues/1869)), and the working directory does not refresh after a conflict resolution is saved ([forum](https://forum.sublimetext.com/t/bug-working-directory-doesnt-update-after-saving-conflict-resolution/39396)).

### F. Breaking updates and stalled maintenance — medium

- Sourcetree crashes on update and Atlassian shows little investment, so users leave in numbers ([Reddit](https://www.reddit.com/r/git/comments/1iuntqb/)).
- GitX has been unmaintained since 2014 ([HN](https://news.ycombinator.com/item?id=33740619)).

### G. Telemetry and privacy — medium

- GitKraken's privacy policy has been called "pretty scary", with concerns about code privacy and account permissions ([Reddit](https://www.reddit.com/r/git/comments/4irsti/), [Stack Overflow](https://stackoverflow.com/questions/49051227/)).
- Telemetry and AI toggles are locked to paid tiers ([GitKraken help](https://help.gitkraken.com/gk-dev/gk-dev-security-controls)).

### H. Platform coverage gaps — medium

- GitHub Desktop has no official Linux build ([Reddit](https://www.reddit.com/r/linux/comments/1f6fipv/)).
- Fork only supports Mac and Windows; GitButler had no Windows version early on ([HN](https://news.ycombinator.com/item?id=39357068)).

## 2. Why users stay in the terminal

1. **Transparency.** lazygit runs real git commands and hides nothing, so there are no surprises from an abstraction ([lazygit.dev](https://lazygit.dev/vs/git-cli), [HN](https://news.ycombinator.com/item?id=33740619)).
2. **Workflow fit.** It works over SSH and in remote sessions, and fits into tmux and vim ([Reddit](https://www.reddit.com/r/linux/comments/1i7yhka/)).
3. **Speed.** Keyboard-driven, with sub-second startup.
4. **Trust.** Some say GUIs go hand in hand with broken repositories; others reply that a good GUI actually exposes the data model ([HN](https://news.ycombinator.com/item?id=27580353), [HN](https://news.ycombinator.com/item?id=27579701)).
5. **Terminal users have gaps too.** They miss PR and GitHub integration and history rewriting ([lazygit#4950](https://github.com/jesseduffield/lazygit/issues/4950), [lazygit#900](https://github.com/jesseduffield/lazygit/issues/900), [discussion](https://github.com/jesseduffield/lazygit/discussions/3590)). That is the opening for a graphical keyboard-driven tool.

## 3. The hardest Git concepts

| Concept | What users struggle with | How existing tools respond |
|---|---|---|
| Overloaded `reset`, `revert`, `checkout`; layered state (index, working tree, and so on) | "The data model is fine, the porcelain is bad." Translating intent into commands feels like black magic ([HN](https://news.ycombinator.com/item?id=27579701)) | The UI presents the state layers directly |
| Rebase versus merge | Rebase rewrites history; even maintainers call it the most-feared command ([article](https://medium.com/@ujjawalr/git-rebase-explained-like-youve-been-confused-by-it-before-98fa0aed804d)) | lazygit replaces `rebase -i` with drag and drop ([HN](https://news.ycombinator.com/item?id=39357068)) |
| Detached HEAD and reflog recovery | Users do not know where commits went or how to get them back ([CloudBees](https://www.cloudbees.com/blog/git-detached-head), [Stack Overflow](https://stackoverflow.com/questions/7124486/)) | — |
| `checkout --` and `reset --hard` | They destroy uncommitted work without warning ([HN](https://news.ycombinator.com/item?id=27579701)) | GitUp has global Cmd-Z ([HN](https://news.ycombinator.com/item?id=33740619)); jj backs up uncommitted changes after every command |
| Force push | `--force` should behave like `--force-with-lease` by default ([HN](https://news.ycombinator.com/item?id=27579701)) | — |
| Conflict resolution | Universally dreaded ([Reddit](https://www.reddit.com/r/git/comments/1oumpuq/)) | A dedicated merge view |

## 4. Team and platform integration

- GitHub Desktop can only preview and check out PRs; it cannot comment or approve ([desktop#13262](https://github.com/desktop/desktop/issues/13262), [desktop#20614](https://github.com/desktop/desktop/issues/20614), [review](https://pyor.review/blog/github-desktop-review-pull-requests)).
- Users look everywhere for a "PR management GUI" ([Reddit](https://www.reddit.com/r/github/comments/13fu101/)); Sublime Merge scores lowest on integration ([review](https://www.faun.dev/toolbox/sublime-merge/review)).
- GitHub's own review experience is called "legacy" ([HN](https://news.ycombinator.com/item?id=40949034)).
- Conclusion: high demand, low satisfaction.

## 5. Unmet needs

1. A "simple Git GUI" in itself ([HN](https://news.ycombinator.com/item?id=33740619)).
2. Working on several branches in parallel. GitButler's virtual branches address the stash-pull-pop loop ([blog](https://blog.gitbutler.com/building-virtual-branches)), but the community insists on full compatibility with native git ([HN](https://news.ycombinator.com/item?id=39357068)).
3. System-level undo and automatic backups ([HN](https://news.ycombinator.com/item?id=27579701)).
4. Keyboard-driven and graphical at the same time: TUIs lack PR integration, GUIs lack keyboard control.
5. Monorepo-grade performance ([HN](https://news.ycombinator.com/item?id=47426506)).
6. A Fork-grade experience on Linux.

## 6. Top 10 most-wanted capabilities

| Rank | Capability | Evidence |
|---|---|---|
| W1 | Large repositories open instantly; large diffs stay smooth | GitComet, desktop#20059, SRCTREEWIN-1691 |
| W2 | A minimal UI where frequent tasks are one glance away | HN 33740619, 11208372 |
| W3 | Full keyboard control with Vim-style bindings | HN 49479837, 38905019 |
| W4 | Hunk and line-level staging, and splitting commits | HN 33740619 |
| W5 | Global undo and automatic backups | HN 27579701, GitUp |
| W6 | A smooth conflict resolution interface | sublime_merge#1869 |
| W7 | Full compatibility with native git, no private abstractions | The pushback in GitButler's HN discussion |
| W8 | PR and CI platform integration | lazygit#4950, desktop#13262 |
| W9 | One-time purchase or free; no mandatory account; no telemetry | The GitKraken paywall threads on r/git |
| W10 | Working on several branches and tasks in parallel | GitButler's motivation, worktree discussions |
