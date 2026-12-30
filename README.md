# Wavy

A small tray app that reminds you to drink water, with attitude. For Windows, macOS and Linux.

![Wavy widget states](docs/design/png/widget.png)

**Status: early development.** There is nothing to install yet. The image shows the design.

- Works offline. No account, no telemetry, no server.
- Your data stays on your computer. On Windows, the interface uses Microsoft Edge WebView2, a system component with Microsoft's own privacy policy.
- English and Brazilian Portuguese, following your system language.

## Health notice

Wavy gives a general estimate based on [published references](docs/SCIENTIFIC_REFERENCES.md). It was not reviewed by a health professional and does not replace one.

## Build

You need Rust 1.94 or newer, Node.js, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system.

```sh
npm ci
npm run tauri dev
```

Checks:

```sh
npm run check
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Documentation

[Product](docs/PRD.md) · [Architecture](docs/ARCHITECTURE.md) · [Database](docs/DATABASE.md) · [Reminders](docs/NOTIFICATION_ENGINE.md) · [Science](docs/SCIENTIFIC_REFERENCES.md) · [Plan](docs/DEVELOPMENT_PLAN.md) · [Acceptance](docs/ACCEPTANCE_CRITERIA.md)

## License

[MIT](LICENSE)
