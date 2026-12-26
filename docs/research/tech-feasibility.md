# Research: technical feasibility of the stack

> Research date: 2026-12-11.
> Entries marked ✅ were verified a second time while this document was written (through `cargo info`, docs.rs, and the official gpui-kit documentation). Unmarked entries come from the research tool's findings; verify them before citing externally.
> Version numbers are the latest stable releases at the time of writing. The versions pinned in `workspace.dependencies` take precedence during implementation.

## Summary

- By late 2026 gpui is ready for new desktop applications: it has its own repository, is published on crates.io under Apache-2.0, and has a companion component library, gpui-kit.
- "Read through a library, write through the CLI" is a pattern proven by both Zed and GitButler.
- rusqlite and sqlx can coexist, but connection ownership has to be settled up front; otherwise `SQLITE_BUSY` follows.
- The main residual risks are gpui's version lines and API changes, the capability limits of the component library, and thin gpui documentation.

## 1. gpui

### 1.1 Release and license ✅

| Item | Finding | How it was verified |
|---|---|---|
| `gpui` | 0.3.0, Apache-2.0 | `cargo info gpui` |
| `gpui_platform` | 0.3.0; selects the platform backend | `cargo search` |
| `gpui-component` | 0.13.0, Apache-2.0 | `cargo info gpui-component` |
| `gpui-kit` | 0.13.0, Apache-2.0; an umbrella crate that brings in gpui, gpui-base, gpui-component, and default assets in one dependency | `cargo info gpui-kit` |

- gpui has moved out of the Zed repository into [zed-industries/gpui](https://github.com/zed-industries/gpui) ([blog post](https://zed.dev/blog/gpui-own-repository)); the website is [gpui.rs](https://gpui.rs).
- To confirm in M0: the dependencies of gpui-component 0.13.0 include `gpui-pre-macros =0.3.16`, its default feature is `gpui-pre`, and there is a separate `gpui-fast` feature. How these relate to `gpui 0.3.0` on crates.io is unclear and must be settled in the M0 scaffolding spike. The rule is that a workspace may contain only one instance of gpui.

### 1.2 Standalone applications and templates

- Applications showcased by the gpui team: Zed, Delta, Cap, OpenLogi, DBDelve, and GitComet (a Git client). Curated list: [awesome-gpui](https://github.com/zed-industries/awesome-gpui).
- Scaffolding and templates: [create-gpui-app](https://github.com/zed-industries/create-gpui-app), [gpui-starter-template](https://github.com/Vanuan/gpui-starter-template), [gpui-starter](https://github.com/lassejlv/gpui-starter) (which has a `crates/ui` layering).

### 1.3 API model

- The entry point is `application().run(|cx| ...)`; `cx.open_window(...)` opens a window. A view is an entity that implements `Render`.
- There is no virtual DOM. After `cx.notify()` the element tree is rebuilt and drawn by the GPU.
- Events: `.on_click(cx.listener(...))`. Global commands use `actions!` and `KeyBinding`.
- Concurrency: `cx.spawn` (foreground), `cx.background_spawn` (background thread pool), and `Task`, which can be stored and cancelled.

### 1.4 Windows and system appearance ✅

The following signatures come from gpui 0.3.0 on docs.rs.

```rust
// Window
pub fn appearance(&self) -> WindowAppearance;
pub fn observe_window_appearance(
    &self,
    callback: impl FnMut(&mut Window, &mut App) + 'static,
) -> Subscription;
pub fn on_window_should_close(&self, cx: &App, f: impl Fn(&mut Window, &mut App) -> bool + 'static);
pub fn set_rem_size(&mut self, rem_size: impl Into<Pixels>); // interface zoom
```

Relevant fields of `WindowOptions`:

| Field | Type | Purpose |
|---|---|---|
| `titlebar` | `Option<TitlebarOptions>` | `title`, `appears_transparent`, `traffic_light_position` |
| `app_owns_titlebar_drag` | `bool` | macOS: the application takes over title bar dragging |
| `window_background` | `WindowBackgroundAppearance` | `Opaque`, `Transparent`, `Blurred`, `MicaBackdrop`, `MicaAltBackdrop` |
| `tabbing_identifier` | `Option<String>` | macOS native tab groups |
| `use_display_p3` | `bool` | Display P3 color space |

`Blurred` is documented as "not always supported". The blur effect needs to be tested, with a fallback in place.

### 1.5 The gpui-kit component library ✅

The following comes from the [gpui-kit documentation](https://gpui-kit.com/component) (v0.13.0).

**Components** (those relevant to Better Git):

- Basic: Button, Icon, Kbd, Tooltip, Badge, Tag, Skeleton, Spinner, Progress, Alert.
- Form: Input, Textarea, Editor, Select, Combobox, Checkbox, Switch, Form.
- Layout: Root, Dialog, Notification, Popover, Resizable, Scrollable, Sheet, Sidebar, StatusBar, Toolbar, Settings.
- Advanced: Diff, Command, List, Menu, DataTable, Dock, Tabs, Tree, VirtualList.

**Capabilities that matter to Better Git:**

| Component | Verified capabilities | Limits |
|---|---|---|
| Theme | `Theme::change(mode, ..)`, `Theme::sync_system_appearance(..)`, `Theme::update(..)`, `apply_config`, `ThemeRegistry::watch_dir`; fonts, radii, spacing, and motion are all part of the theme | Switching the mode reloads the registered theme for that mode and replaces the colors, so custom overrides must be applied after the switch |
| TitleBar | `TitleBar::window_options()` serves as the base of `WindowOptions`; on macOS it takes over the traffic light position and dragging | — |
| Dock | `DockLayout::h_split / v_split / tabs`, `DockArea::dump / load` (serializable), `register_panel`, `DockEvent::LayoutChanged` | Panel-level keyboard operations require reading the example source |
| Command | Entries bind directly to gpui `Action`s; shortcut hints are derived from the key bindings automatically; supports custom row rendering and `on_query` | **Substring matching only, no fuzzy matching**, and no recent-items ranking |
| Diff | Read-only and virtualized; unified and split modes; syntax highlighting; word-level or character-level highlighting; collapsing of unchanged regions; `next_change / previous_change`; `render_gutter_marker` for a custom marker lane; `DiffFile::parse_conflicts` with built-in accept current, accept incoming, and accept both | **Does not compute diffs**; it needs patch text as input. Not editable. Staging actions have to be built separately |
| Editor | An editable source-code control; tree-sitter or syntect highlighting; line numbers, folding, search; line, range, gutter, and overview ruler decorations; `set_spacer_provider` | The documentation does not describe virtualization for large files |

### 1.6 macOS visual style

- The research found no documented macOS 26 Liquid Glass adaptation in gpui. See the Zed community discussion [zed#38233](https://github.com/zed-industries/zed/discussions/38233).
- Conclusion: Better Git aims for a modern macOS feel (a transparent title bar, materials, rounded cards) rather than a pixel-exact copy of any system version. Every visual parameter is a theme token and can follow the system as it evolves.

### 1.7 Build requirements

- macOS requires Xcode (Metal shader compilation).
- Linux requires the `wayland` or `x11` feature and the corresponding native development packages.

## 2. Git engine

| | `git2` (libgit2 bindings) | `gix` (gitoxide) |
|---|---|---|
| Version ✅ | Stable 0.21.0; 0.22 is a release candidate | 0.91.0 |
| License ✅ | MIT OR Apache-2.0 | MIT OR Apache-2.0 |
| Strengths | Complete APIs for blame, diff, status, branches, worktrees, and submodules | Object database, transport, diff, status; good performance |
| Weaknesses | A C dependency | Submodule support is its largest gap; no interactive rebase (neither library has one) |

- **GitButler** started with git2 plus fork and exec of the git CLI ([discussion](https://github.com/gitbutlerapp/gitbutler/discussions/2565)) and later migrated toward gitoxide ([blog post](https://blog.gitbutler.com/true-grit)).
- **Zed** uses git2 for repository reading and blame, and calls the git CLI for diffs and other operations. Running both concurrently has caused lock conflicts ([zed#52265](https://github.com/zed-industries/zed/issues/52265)).
- Maturity details: [gitoxide crate status](https://github.com/GitoxideLabs/gitoxide/blob/main/crate-status.md).

Conclusion: git2 handles structured reads and the git CLI handles writes, with reads and writes serialized to avoid lock conflicts. gix is a candidate for optimizing read paths later.

## 3. Local storage

- The community consensus is that an embedded SQLite desktop application needs only one library. Mixing two has three pitfalls: two sets of connections to the same file make `SQLITE_BUSY` likely; only one migration tool can be used; synchronous calls have to run on blocking threads.
- Preferences path: [directories](https://docs.rs/directories) (6.0.0 ✅). The research notes that v4.0.0 once had a macOS path problem; the current major version needs a test to confirm the path.
- Credentials: reuse git's own credential helper (osxkeychain on macOS). [keyring](https://docs.rs/keyring) has had reports of returning success without storing anything on macOS 15.

## 4. Licensing ✅

- From the Zed repository's README: "Zed source code is licensed primarily under GPL-3.0-or-later, with Apache-2.0 components where marked."
- Consequence: Better Git is MIT licensed and **must not copy code from the GPL parts of the Zed repository**. It may only borrow design ideas. gpui (Apache-2.0) and gpui-kit (Apache-2.0) can be used normally as dependencies.

## 5. Layered architecture references

- Zed organizes its code as one crate per domain, with gpui at the bottom and a top-level crate that wires everything together.
- A community recommendation: keep domain logic in a standalone crate that does not depend on gpui; the UI layer wraps it in a background task and writes the result back into an entity ([Reddit discussion](https://www.reddit.com/r/rust/comments/1tbxbfq/a_rather_nice_gpui_pattern)).
- Further reading: [gpui async documentation](https://gpui.rs/docs/concepts/async), [Zed's notes on async](https://zed.dev/blog/zed-decoded-async-rust).

## Sources

- gpui: [gpui.rs](https://gpui.rs), [crates.io](https://crates.io/crates/gpui), [docs.rs](https://docs.rs/gpui)
- gpui-kit: [website](https://gpui-kit.com), [theme](https://gpui-kit.com/component/theme), [title bar](https://gpui-kit.com/component/title-bar), [dock](https://gpui-kit.com/component/dock), [command](https://gpui-kit.com/component/command), [diff](https://gpui-kit.com/component/diff), [editor](https://gpui-kit.com/component/editor)
- Storage: [Rust ORM comparison](https://www.rustfinity.com/blog/rust-orms), [rusqlite_migration](https://docs.rs/rusqlite_migration/latest/rusqlite_migration/struct.Migrations.html), [keyring-rs](https://github.com/open-source-cooperative/keyring-rs)
- Git: [docs.rs/git2](https://docs.rs/git2/latest/git2), [zed#17155](https://github.com/zed-industries/zed/issues/17155)
