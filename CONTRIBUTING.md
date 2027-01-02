# Contributing

1. Read [the architecture](docs/ARCHITECTURE.md). Rules go in `crates/core`, state in `crates/engine`, system code in `src-tauri`, and drawing in `src`.
2. Keep each pull request to one change. Write code, comments and commits in English.
3. Put every text the user sees in `locales/`, in both languages. Write humour natively in each one, and follow the [copy rules](docs/NOTIFICATION_ENGINE.md#copy-rules).
4. Run the [checks](#build-and-check).

Changes to goals, limits or health screening need a published source and a change to [the science document](docs/SCIENTIFIC_REFERENCES.md) in the same pull request.

Wavy accepts no telemetry or accounts. The only network request allowed is the optional GitHub release check in Rust.

Useful help right now: tests on Apple Silicon, on KDE and GNOME, and a review of the health rules by a professional.

## Build and check

You need Rust 1.94 or newer, Node.js (CI uses version 24), and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system.

```sh
npm ci
npm run tauri dev
```

A development build opens the same data folder as an installed Wavy. Set `WAVY_DATA_DIR` to an empty folder first, and quit the installed app: only one Wavy runs at a time. **Open with the system** and **Erase all data** change the real autostart entry, even in development.

Checks:

```sh
npm run build
npm test
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI also checks licences and advisories with `cargo deny check`.

## Release

Every pull request and every push to `main` runs the checks on Windows, macOS and Linux, on x64 and ARM64. To release, set the version in `Cargo.toml` and `package.json`, update both lock files, and give the version a section in `CHANGELOG.md`. A tag with that version runs the checks again, builds the installers and opens a draft release with that section as its notes. A person publishes it.

```sh
git tag vX.Y.Z && git push origin vX.Y.Z
```

To build every installer without a release, run the Release workflow by hand on a branch.

## Site

`site/` is the public page, <https://vncsmnl.github.io/wavy/>. It has no build step: open `site/` with any static server, such as `npx vite site`. English is in `index.html` and Portuguese in `lang/pt-BR.json`. The reminder lines are copies of the ones in `locales/`, and a test keeps them equal. Each push to `main` that changes `site/` publishes it.

## Documentation

[Install](docs/INSTALL.md) · [Product](docs/PRD.md) · [Architecture](docs/ARCHITECTURE.md) · [Database](docs/DATABASE.md) · [Reminders](docs/NOTIFICATION_ENGINE.md) · [Science](docs/SCIENTIFIC_REFERENCES.md) · [Plan](docs/DEVELOPMENT_PLAN.md) · [Acceptance](docs/ACCEPTANCE_CRITERIA.md) · [Manual tests](docs/MANUAL_TESTS.md) · [Coding agents](AGENTS.md)
