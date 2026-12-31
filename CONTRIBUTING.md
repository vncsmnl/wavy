# Contributing

1. Read [the architecture](docs/ARCHITECTURE.md). Rules go in `crates/core`, state in `crates/engine`, system code in `src-tauri`, and drawing in `src`.
2. Keep each pull request to one change. Write code, comments and commits in English.
3. Put every text the user sees in `locales/`, in both languages. Write humour natively in each one, and follow the [copy rules](docs/NOTIFICATION_ENGINE.md#copy-rules).
4. Run the [checks](#build-and-check).

Changes to goals, limits or health screening need a published source and a change to [the science document](docs/SCIENTIFIC_REFERENCES.md) in the same pull request.

Wavy accepts no telemetry or accounts. The only network request allowed is the optional GitHub release check in Rust.

Useful help right now: tests on Apple Silicon, on KDE and GNOME, and a review of the health rules by a professional.

## Build and check

You need Rust 1.94 or newer, Node.js, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system.

```sh
npm ci
npm run tauri dev
```

Checks:

```sh
npm run build
npm test
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Release

Every push to `main` runs the checks on Windows, macOS and Linux, on x64 and ARM64. To release, set the version in `Cargo.toml` and give it a section in `CHANGELOG.md`. A tag with that version runs the checks again, builds the installers and opens a draft release with that section as its notes. A person publishes it.

```sh
git tag v0.1.0 && git push origin v0.1.0
```

To build every installer without a release, run the Release workflow by hand on a branch.

## Documentation

[Product](docs/PRD.md) · [Architecture](docs/ARCHITECTURE.md) · [Database](docs/DATABASE.md) · [Reminders](docs/NOTIFICATION_ENGINE.md) · [Science](docs/SCIENTIFIC_REFERENCES.md) · [Plan](docs/DEVELOPMENT_PLAN.md) · [Acceptance](docs/ACCEPTANCE_CRITERIA.md) · [Manual tests](docs/MANUAL_TESTS.md)
