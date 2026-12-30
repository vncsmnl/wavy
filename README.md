# Wavy

A small tray app that reminds you to drink water, with attitude. For Windows, macOS and Linux.

![The Wavy widget: halfway, goal met, and expanded](docs/images/widget.png)

**Status: 0.1, feature complete, not released yet.** Tested on Windows 11 and, in a container, on Debian 12. Nobody has run it on macOS yet. See [what was checked](docs/ACCEPTANCE_CRITERIA.md) and [how to install](docs/INSTALL.md).

- Works offline. No account, no telemetry, no server.
- Your data stays on your computer. On Windows, the interface uses Microsoft Edge WebView2, a system component with Microsoft's own privacy policy.
- English and Brazilian Portuguese, following your system language.

## Health notice

Wavy gives a general estimate based on [published references](docs/SCIENTIFIC_REFERENCES.md). It was not reviewed by a health professional and does not replace one.

## Release

Every push to `main` runs the checks on Windows, macOS and Linux. A tag that matches the version in `Cargo.toml` runs them again, builds the installers and opens a draft release:

```sh
git tag v0.1.0 && git push origin v0.1.0
```

## Build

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

## Documentation

[Product](docs/PRD.md) · [Architecture](docs/ARCHITECTURE.md) · [Database](docs/DATABASE.md) · [Reminders](docs/NOTIFICATION_ENGINE.md) · [Science](docs/SCIENTIFIC_REFERENCES.md) · [Plan](docs/DEVELOPMENT_PLAN.md) · [Acceptance](docs/ACCEPTANCE_CRITERIA.md) · [Manual tests](docs/MANUAL_TESTS.md)

## License

[MIT](LICENSE)
