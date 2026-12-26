# Research: features and experience of mainstream Git clients

> Research date: 2026-12-11. Links were collected by the research tool; verify each one before citing it externally.
> The capability tiers used here (baseline / T1 / T2 / T3) are the basis for the priorities in [Product requirements](../01-product-requirements.md).

## Summary

Better Git's best position combines Fork's drag-and-drop interaction, Sublime Merge's command palette and key binding system, Tower's safety story, and gitui-level performance, while avoiding GitHub Desktop's minimalism and GitKraken's subscription model.

## 1. Clients at a glance

| Client | Positioning | Strengths | Weaknesses | Pricing / technology | Sources |
|---|---|---|---|---|---|
| GitKraken | The visual benchmark; strongest on collaboration | Drag-and-drop commit graph, built-in terminal, integrations with several hosting platforms, Focus View | Controversial subscription, commercial use banned on the free tier, slow on large repositories | Subscription; Electron | [Pricing](https://www.gitkraken.com/pricing), [comparison](https://dev.to/_d7eb1c1703182e3ce1782/best-git-gui-clients-in-2025-gitkraken-sourcetree-fork-and-more-compared-4gjd) |
| Fork | A fast, polished client for Mac and Windows | Visual interactive rebase, drag to merge, rebase, or cherry-pick, worktree tabs | No Linux version | One-time purchase; native Cocoa | [Website](https://git-fork.com), [release notes](https://git-fork.com/releasenotes) |
| Sourcetree | Atlassian's long-standing free all-rounder | Free, interactive rebase, Git Flow | Slow on large repositories, high memory use, dated UI, mandatory account | Free | [Comparison](https://dev.to/_d7eb1c1703182e3ce1782/best-git-gui-clients-in-2025-gitkraken-sourcetree-fork-and-more-compared-4gjd) |
| Tower | Sells itself on safety | Unlimited undo, single-line staging, drag-and-drop rebase, conflict wizard | No free tier, subscription only | Subscription; native | [Website](https://www.git-tower.com), [review](https://commitplus.app/blog/best-git-client-for-mac) |
| Sublime Merge | Keyboard-first | Command palette with fuzzy search, character-level diffs, repository-wide history search, custom commands | Incomplete interactive rebase UI | One-time purchase; custom C++ UI | [Website](https://www.sublimemerge.com), [docs](https://www.sublimemerge.com/docs/getting_started), [Build 1092](https://www.sublimemerge.com/blog/sublime-merge-build-1092), [HN](https://news.ycombinator.com/item?id=40862144) |
| GitHub Desktop | The official beginner client, deliberately limited | Zero-friction onboarding, line-by-line staging, automatic fetch before push | No in-app conflict resolution, a single stash, feature requests unanswered for years | Free; Electron | [Review](https://www.gitoryx.com/blog/github-desktop-review), [Graphite](https://graphite.com/guides/github-desktop), [issue 19714](https://github.com/desktop/desktop/issues/19714) |
| GitButler | Rebuilt around parallel branches | Virtual branches, an operations log with unlimited undo | Interoperability problems with traditional tools | Open-source client; Tauri | [Website](https://gitbutler.com), [recovery docs](https://docs.gitbutler.com/troubleshooting/recovering-stuff), [issue 3048](https://github.com/gitbutlerapp/gitbutler/issues/3048) |
| lazygit | The most popular Git TUI | Hunk and line-level staging, interactive rebase, bisect, shows the underlying git commands | Information density limited by the terminal, weak mouse support | Open source; Go | [GitHub](https://github.com/jesseduffield/lazygit), [five-year retrospective](https://jesseduffield.com/Lazygit-5-Years-On), [review](https://www.bwplotka.dev/2025/lazygit) |
| gitui | A very fast Rust TUI | Fast rendering on large repositories, low memory use, asynchronous and responsive | Weaker than lazygit on rebase, conflicts, and worktrees | Open source; Rust | [GitHub](https://github.com/gitui-org/gitui), [comparison](https://www.heyuan110.com/posts/ai/2026-09-02-gitui-vs-lazygit), [Faun](https://faun.dev/toolbox/gitui-vs-lazygit) |
| Gittyup | The open-source continuation of GitAhead | Free, available on Linux, covers everyday operations | Mediocre performance, small community | Open source; Qt and libgit2 | [GitHub](https://github.com/Murmele/Gittyup), [performance test](https://gitcomet.dev/best-git-gui-for-linux) |
| Zed git integration | Native git in an editor, built on gpui like Better Git | Changes from the external CLI show up immediately, hunk-level staging, inline blame | Line-by-line staging unfinished; mixing staged and unstaged changes has been criticized | Ships with Zed; gpui | [Blog](https://zed.dev/blog/git), [docs](https://zed.dev/docs/git), [Git Together](https://zed.dev/blog/lets-git-together) |

## 2. Baseline features

Mature clients have all of these. They form the mandatory scope for v0.1.

1. **Commit graph**: branches colored and collapsible; commit details with diff and metadata.
2. **Staging**: file, hunk, and line level.
3. **Committing**: commit, amend, reword, plus push, pull, and fetch.
4. **Branches**: create, switch, rename, delete, merge, rebase.
5. **Remotes**: add and remove, fetch with prune, credential management.
6. **Stash**: save, apply, pop, browse.
7. **Tags**: create, delete, push.
8. **Conflict resolution**: side-by-side or three-pane, resolving conflict by conflict, with an option to call an external tool.
9. **History and blame**: file history, line history, a blame view.
10. **Search**: commit messages, authors, files.
11. **Diff**: syntax highlighting, word-level highlighting, whitespace options.
12. **Safety net**: a reflog recovery entry point and confirmation for destructive actions.
13. **Miscellaneous**: editing `.gitignore`, opening a terminal, jumping to the hosting platform.

## 3. Differentiating features

### T1 Strong differentiators

- A visual interactive rebase with drag to reorder, squash, and drop (Fork, Sublime Merge).
- A global drag-and-drop language: dropping a branch onto a branch means merge or rebase; dropping a commit onto a branch means cherry-pick (Fork).
- A reflog and operations log with a UI for recovering lost commits (GitButler; the foundation of Tower's undo).
- Partial staging with word-level highlighting and line-range selection.
- A command palette with fuzzy search (Sublime Merge).
- Millisecond-level rendering on large repositories (gitui).
- Full keyboard operation with customizable key bindings (lazygit).

### T2 Advanced

- bisect (lazygit, Sublime Merge).
- Worktree management (tabs in Fork 2.17).
- Submodules and LFS.
- Splitting commits.
- Hosting platform integration: PR and issue lists.
- AI-generated commit messages.
- Inline blame.

### T3 Nice to have

- A custom command system (lazygit, Sublime Merge).
- Showing the underlying git commands and a built-in terminal (lazygit, GitKraken).
- Collaboration views and onboarding tutorials.
- Customizable graph colors and themes.

## 4. Interaction patterns worth borrowing

1. **Fork's drag-and-drop language**: it turns rebase, merge, and cherry-pick into spatial metaphors.
2. **Sublime Merge's command palette**: "the palette provides discoverability, key bindings provide speed"; key bindings live in a configurable JSON file.
3. **lazygit's philosophy**: the UI follows a state → action → new state feedback loop; it reveals git rather than hiding it; `?` brings up the key binding help at any time; it shows the git command actually executed; every panel behaves consistently.
4. **Tower's safety story**: "any operation can be undone" is the strongest source of confidence.
5. **GitHub Desktop's details**: designs such as "fetch automatically before push" that remove one mental step.
6. **GitKraken's graph-centered layout**: the commit graph is the main screen, not a secondary panel.
7. **Zed's live synchronization**: it watches the file system so that changes from the external CLI appear immediately. As a precedent built on gpui, its feature choices are directly relevant.
8. **Performance as part of the experience**: a Rust client can use measurable benchmarks as a selling point.

## 5. What GitHub Desktop deliberately leaves out

It omits in-app conflict resolution, multiple stashes, multiple accounts, a full interactive rebase, and advanced graph operations. Issue 19714 shows community requests going unanswered for years; this is a positioning choice, not a lack of capability.

The lesson for Better Git: do not choose between "minimal" and "full-featured". Use **progressive disclosure** to serve both. Show frequent operations by default, and tuck advanced ones into panels, context menus, and a `…` menu.
