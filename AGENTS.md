# Instructions for coding agents

Wavy is a calm tray app that reminds one person to drink water and, if they ask, to rest their eyes, stretch and move. Rust, Tauri 2, plain TypeScript and SQLite, on Windows, macOS and Linux, in English and Brazilian Portuguese.

Setup, checks and releases are in [CONTRIBUTING.md](CONTRIBUTING.md). Run every check there before you call a change done.

## Where things go

| Path | Holds |
|---|---|
| `crates/core` | Rules: goal, schedule, tone, statistics. No clock, no files, no system calls |
| `crates/engine` | State, SQLite, migrations, backup, reminders. Tested with a fake clock and a fake notifier |
| `src-tauri` | Windows, tray, notifications, autostart and the commands |
| `src` | The widget and the panel. It draws; rules stay in Rust |
| `locales` | Every text a person sees in the app |
| `site` | The public page. Plain HTML, CSS and JavaScript, with no build step |

Read the document before you change its area: [architecture](docs/ARCHITECTURE.md), [reminders](docs/NOTIFICATION_ENGINE.md), [database](docs/DATABASE.md), [science](docs/SCIENTIFIC_REFERENCES.md). If a rule changes, its document changes in the same commit.

## Product rules

- **The tone gets sharper when reminders are ignored. That is the point of the app.** Do not cap it, soften it or offer to fix it.
- The app stays calm. Any new alert must respect pause, sleep, spacing and the hourly budget, and the person must be able to turn it off.
- No telemetry, accounts or cloud. Data stays on the computer. The one request Wavy may make is the check for a new version, described in the architecture document.
- Goals, limits and health screening change only with a peer-reviewed source. Promise no health benefit. Do not remove the statement that no health professional has reviewed Wavy.
- Break texts must work for someone who cannot stand or walk: never "stand up", "walk", "levante-se" or "ande", and nothing about correct posture. No guilt.
- Times are always in 24 hours.

## Code rules

- Code, comments, commits and docs are in simple English. Comments say why.
- Every text exists in `locales/en` and `locales/pt-BR`. Write the Portuguese naturally instead of translating word by word.
- `unsafe` is denied in the workspace. Add a dependency only with a strong reason.
- Never edit a migration that was released; add a new one. Older exports must still import.
- `src/shared/fixtures.ts` is generated. After a contract change, run `WAVY_UPDATE_FIXTURES=1 cargo test -p wavy-core`.
- Interface: keyboard, visible focus, labels, 200% text, contrast themes and reduced motion all work.
- Each behaviour gets a test. A fixed bug gets a test that failed before.

## Simplicity

When two designs compete, apply these in order:

1. Remove what does not need to exist.
2. Split code only when its parts change for different reasons, or when mixing them has already caused a bug. Fewer lines is not the goal; code that is easy to read and test is.
3. Add an abstraction only for two real uses, or when a test needs it, as with the clock, the notifier and presence.

## Safety on a developer's computer

- Do not start, stop or change an installed Wavy, its data or its autostart entry. A release build shares all three, and finishing its setup registers autostart. Test release builds in a virtual machine or Windows Sandbox.
- `npm run tauri dev` does not register autostart when setup ends, but it opens the installed app's data unless `WAVY_DATA_DIR` names another folder. Always set it. The **Open with the system** switch and **Erase all data** change the real autostart entry even there.
- If an installed Wavy is running, do not quit it and do not run `npm run tauri dev`: the launch goes to the installed app. Ask the person.
- `npm run dev` alone opens the screens in a browser with sample data.
- Put no personal data, local paths or logs in commits, issues or pull requests.

## Commits and reports

- A change to the contract between Rust and TypeScript goes alone and first. Work in parallel only on different files.
- An approved decision stands until the owner changes it. Bring the evidence, the impact and an alternative.
- One change per commit: `type(scope): description`, in lowercase, under 72 characters. Add no AI attribution.
- Commit, push, tag or publish only when asked. A person publishes each release.
- Say what you tested, on which system and version, and what you did not test. Results go in [ACCEPTANCE_CRITERIA.md](docs/ACCEPTANCE_CRITERIA.md#evidence). Compiling is not evidence.
