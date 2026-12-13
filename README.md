# Grove

A keyboard-first, professional Git client for heavy Git users. Built with Rust and gpui, MIT licensed.

> **Status: M0 foundation implemented.** The 6-crate workspace, architecture checker (`cargo xtask check-arch`), theme engine (`Grove Light` / `Grove Dark` with WCAG AA checks), comment-preserving preferences store, and GPUI window shell (transparent macOS title bar, 5-area Dock layout, Command Palette, `?` shortcut cheat sheet, and Appearance settings) compile and pass tests. Repository browsing and Git operations begin in M1.

## Quick start

```sh
cargo xtask check-arch
cargo test --workspace
cargo run -p grove-app
```

## Why Grove

Every existing client has a visible gap. We surveyed community discussions and mainstream products; the findings are in [docs/research](docs/research/pain-points.md).

| Gap | Grove's answer |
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
| [03 · UI / UX design](docs/03-ui-design.md) | Layout, view specifications, interaction, theme, key bindings |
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
