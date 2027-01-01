# Architecture

Status: approved on 2026-12-30. Links for the main platform claims are under [Evidence](#evidence). What was run on each system is in [ACCEPTANCE_CRITERIA.md](ACCEPTANCE_CRITERIA.md#evidence).

## Shape

One Rust process, no server, no permanent window.

```text
 widget / panel (TypeScript)     tray menu     notification buttons
          │ invoke                   │                │
          ▼                          ▼                ▼
 src-tauri: commands, windows, tray, notifier, autostart
                                   │
                                   ▼
      engine: one lock ── storage (SQLite) ── reminder thread
                                   │
                                   ▼
                      core: rules, no side effects
```

| Module | Does | Must not |
|---|---|---|
| `crates/core` | Goal, grid, gates, tone, statistics, catalogue lookup. Pure functions | Touch SQL, Tauri, the clock or global state |
| `crates/engine` | Storage, one operation per command, backup, reminder loop | Know about windows, tray or Tauri |
| `src-tauri` | Commands, tray, windows, notifications, autostart, system language | Contain rules or SQL |
| `src/` (TypeScript) | Render snapshots and send intents | Compute goals, totals or schedules |

Dependencies point one way: `src-tauri` → `engine` → `core`. `Clock`, `Presence` and `Notifier` let the tests replace the system clock, sample input activity and capture notifications. An engine operation is: lock, load, call `core`, commit, unlock, publish. The scheduler samples input activity before it takes the lock. The exception is a command that finds a water reminder past its deadline before the next tick does: it samples once with the lock held, for at most three seconds on Linux. The lock is never held while a dialog or notification is shown.

```text
locales/<en|pt-BR>/                      messages (reminders, widget), system (menu, notification), ui
src/             widget/ panel/ (onboarding, history, settings) shared/ styles/
crates/core/src/ breaks error hydration i18n models schedule statistics tone
crates/engine/   src/ operations work scheduler breaks updates storage backup    migrations/
src-tauri/src/   commands tray icon windows reminders updates logging platform/
```

## Concurrency

The connection sits behind one `Mutex` inside the engine. Commands, menu, notification callbacks and the scheduler all pass through it, so an entry and a due reminder can never interleave halfway. After each commit, the engine publishes a snapshot, which the app emits as `wavy://changed`, and wakes the scheduler.

The architecture review proposed a writer actor, request table and revision numbers. This is a single-user app with a few writes per hour, so a mutex and caller-made ids give the same guarantees with less code. Revisit if a lock is ever held long enough to notice.

No Tokio in our own code. Tauri brings it, and async commands use it only to stay off the UI thread.

## Contract, version 1

JSON uses camelCase. `Ms` = UTC milliseconds, `Day` = `YYYY-MM-DD`, minutes count from midnight. `?` = may be null. Every command returns the listed type or an `ErrorCode`.

The full contract lives in code, in one place per side:

- [`crates/core/src/models.rs`](../crates/core/src/models.rs): Rust types.
- [`src/shared/contract.ts`](../src/shared/contract.ts): the same types, every command with its input and output, and the events.

Rules both sides rely on:

- Rust recomputes the estimate in `save_profile`. The client never sends a calculated result.
- `save_profile` stores the goal as `off` when screening is `yes` or `unsure`, or the known age is under 18.
- Screening `null` accepts a manual goal but never enables reminders. Settings shows the health answer as not given.
- `mode` is `passive` when screening or age forbids a goal, `noGoal` when none is set, and `active` otherwise.
- File paths come from native dialogs opened by Rust. The webview never sends or receives a path.
- `Undo` is `delete_entry` with the id just created. It does not restore the tone level.

Errors: `invalidInput`, `notFound`, `healthBlocked`, `unsafeGoal`, `permissionDenied`, `unsupported`, `storage`, `invalidBackup`, `exportTooLarge`, `newerSchema`, `cancelled`, `internal`. They carry a code only: no SQL, path or personal value. The client maps each to a catalogue text.

Events: `wavy://changed` with the new `Snapshot`, after commit. `wavy://fault` with an `ErrorCode`. `wavy://panel` asks an open panel to switch screens. The client subscribes first, then asks for a snapshot, and asks again on focus.

The TypeScript types are written by hand. A Rust test generates `src/shared/fixtures.ts` with samples marked `satisfies <Type>`, and fails when the committed file is out of date. The TypeScript check then fails if both sides disagree.

## Tray and widget

- **Windows and macOS:** left click opens the widget beside the icon; right click opens the menu. Position is computed from the icon rectangle and clamped to that monitor's work area before the window is shown.
- **Linux:** the menu is the entry point. The widget opens from "Open Wavy", and the compositor chooses where. No Linux click event or position is promised.
- **GNOME without the AppIndicator extension** shows no icon. A second launch opens the widget, and onboarding explains why. Closing onboarding before it is finished quits Wavy there.
- The widget opens once by itself when onboarding closes.
- The widget closes on `Esc`, and on focus loss except while a form is open.
- Windows are created on demand from an async command or separate thread, and destroyed on close. Creating one inside an event handler deadlocks on Windows. The cost is a short opening delay, measured in spike S4.
- The menu is built once. After that, text and enabled state change, Pause and Resume take each other's place, a language change rebuilds the two submenus, and a line for a new version comes and goes.
- The icon has a few fill levels; macOS uses a template image. Tooltips never hold unique information.

## Dependencies

| Crate | Version | For |
|---|---|---|
| `tauri` (`tray-icon`) | 2.13.1 | Shell |
| `tauri-plugin-single-instance` | 2.5.5 | One instance; registered first |
| `tauri-plugin-dialog` | 2.9.0 | Save and open dialogs (Phase 4) |
| `auto-launch` | 0.6.1 | Start with the system on Windows (`CurrentUser`) and macOS. Linux writes its own XDG entry |
| `smappservice-rs` | 0.1.3 | Confirms on macOS that nothing is left registered after an erase |
| `notify-rust` | 4.19 | Notifications on macOS and Linux, behind `Notifier` |
| `mac-usernotifications` | 0.3.1 | Removes an answered notification on macOS. Already under `notify-rust` |
| `windows` | 0.62 | Notifications on Windows, whether they are turned off, and reduced motion |
| `system-idle-time` | 1.0.4 | Measures keyboard and mouse idle time on Windows |
| `objc2-core-graphics` | 0.3.2 | Measures keyboard and mouse idle time on macOS |
| `objc2-app-kit` | 0.3.2 | Reduced motion on macOS |
| `gtk` | 0.19 | Reduced motion on Linux |
| `zbus`, `tokio` | 6, 1 | Linux tray discovery, input idle time, and desktop service timeouts |
| `rusqlite`, `rusqlite_migration` | 0.43, 2.9 | Storage. 0.44 does not match the migration crate |
| `jiff` | 1.x | Time and zones. Chrono is [no longer maintained](https://rustsec.org/advisories/RUSTSEC-2026-0543) |
| `sys-locale` | 0.3.2 | System language |
| `uuid`, `serde`, `serde_json`, `tracing`, `tracing-subscriber` | current | Ids, contract, errors, logs |

Rust 1.94 or newer. Frontend: TypeScript, HTML and CSS with Vite, no framework.

Left out on purpose: the updater, HTTP, shell and SQL plugins; the official notification plugin (it discards errors); the autostart plugin (no mode choice); an ORM; a translation library.

`auto-launch` is enabled once, at the end of onboarding. Calling it at every start would undo a choice made in Task Manager.

## Security and privacy

- After setup, Rust checks the latest GitHub release once per day, first about three minutes after Wavy starts, or on request. The daily check is on by default and can be turned off in Settings. It asks where the public page of the latest release leads and reads the version from that address. It does not use GitHub's API, which refuses after 60 questions an hour from everyone behind the same connection. A failed check is tried again after an hour. If the clock moves behind the last check, Wavy allows a fresh check. Nothing is downloaded or installed. The request carries nothing about the person, and GitHub sees the IP address. It runs system curl, a dependency of the Linux packages, with personal configuration disabled, a fixed Wavy user agent, HTTPS only, no redirects, an eight-second timeout and a 1 KiB limit. Debug builds and tests do not connect. Release links use only the fixed repository and a validated numeric tag. CSP allows only the app itself and Tauri IPC. Fonts and images are bundled.
- Each window gets only the commands it needs. No shell and no file access from the webview.
- Logs are local, in English, with technical codes only: no volume, weight, health answer or path.
- `cargo-deny` checks licences, advisories and sources in CI. An advisory exception needs a reason and a review date. There are none now.
- The project has no signing secrets. macOS builds are signed ad hoc.

## Consolidated decisions

| Topic | Proposals | Decision |
|---|---|---|
| Main surface | Menu only, or popover | Widget on click plus native menu, from the approved "Nível" design |
| Interval after an entry | Now + `I` | Now + `I / 2`. The first would skip a point after every log |
| Food share | Ask the user, or a fixed number | 20%, labelled and editable |
| Pause | On/off, or durations | Durations, and later a chosen time |
| Snooze | 5 min allowed | 10 min minimum |
| Reminder after waking from suspend | 2 min later, or next grid point | Next grid point |
| Concurrency | Actor and revisions, or simple lock | Lock |
| Professional goal | Goal with reminders, or passive | Passive |

## Evidence

Read on 2026-12-30. Documentation and source only, not tested.

| Claim | Source |
|---|---|
| Tauri gives no icon rectangle on Linux; click events there need `linux-ksni` | [tray module](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri/src/tray/mod.rs) |
| Wrong tray coordinates with mixed-scale monitors on macOS | [#7890](https://github.com/tauri-apps/tauri/issues/7890) |
| Creating a window in an event handler deadlocks on Windows | [webview window](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri/src/webview/webview_window.rs) |
| Native menu items cannot hold a progress bar or input | [muda items](https://github.com/tauri-apps/muda/blob/dev/src/items/mod.rs) |
| The official plugin discards display errors and reports permission as granted | [desktop.rs](https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/notification/src/desktop.rs) |
| macOS needs the newer notification API and an `.app` bundle | [notify-rust](https://github.com/hoodie/notify-rust) |
| Windows toasts need a Start menu shortcut with an app id | [Microsoft](https://learn.microsoft.com/en-us/windows/win32/shell/enable-desktop-toast-with-appusermodelid) |
| `Instant` uses different clocks per system | [Rust](https://doc.rust-lang.org/stable/std/time/struct.Instant.html) |
| `enable()` rewrites the Task Manager choice | [auto-launch](https://github.com/zzzgydi/auto-launch/blob/main/src/windows.rs) |
| Ad hoc signing is free but users must approve the app; notarization needs the paid account | [Tauri](https://v2.tauri.app/distribute/sign/macos/) |
| Free signing for open source has conditions | [SignPath](https://signpath.org/terms.html) |
| Flathub refuses tray-only apps | [Flathub](https://docs.flathub.org/docs/for-app-authors/requirements) |
