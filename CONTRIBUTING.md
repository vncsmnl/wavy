# Contributing

1. Read [the architecture](docs/ARCHITECTURE.md). Rules go in `crates/core`, state in `crates/engine`, system code in `src-tauri`, and drawing in `src`.
2. Keep each pull request to one change. Write code, comments and commits in English.
3. Put every text the user sees in `locales/`, in both languages. Write humour natively in each one, and follow the [copy rules](docs/NOTIFICATION_ENGINE.md#copy-rules).
4. Run the checks listed in the [README](README.md#build).

Changes to goals, limits or health screening need a published source and a change to [the science document](docs/SCIENTIFIC_REFERENCES.md) in the same pull request.

Wavy accepts no telemetry, accounts or network access.

Useful help right now: tests on Apple Silicon, on KDE and GNOME, and a review of the health rules by a professional.
