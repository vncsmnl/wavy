# Development plan

Status: approved on 2026-12-30. The tables below are the plan as approved, with what happened added under **State**.

## State

| Phase | State |
|---|---|
| 0 to 3 | Done, in 0.1.0 |
| 4 History | Done, in 0.1.0. No result is recorded for the encryption review, and screen readers are still to be tested |
| 5 Release | Installers done, in 0.1.0. Tests on real machines are open |
| 6 Breaks | Added after the plan. Done, in 0.3.0 |
| 7 Everyday use | Added after the plan. Written, for 0.5.0: weekends, reminders that wait, entries on past days, custom quick glass, longer choice of pauses, check for new versions |

Still open, because the repository has no result for it:

- **S1:** reminders on the Intel Mac. **S2:** GNOME and KDE.
- **S3:** Do Not Disturb. Buttons and blocked notifications were tested on Windows.
- **S4:** monitors with different scales. The widget opened in about 0.4 s on Windows.
- **S5:** real sleep with a reminder open, hibernate, Modern Standby, and any suspend on macOS or Linux.
- **5.2:** the SignPath request. Ad hoc signing, hashes and the opening steps are done.
- **5.3:** macOS, Linux desktops, ARM and 32-bit Windows.
- **5.4:** a list of third-party licences. The rest is done.

**S6** ended with a capture of 1 h 41 min instead of 24 h: nothing from Wavy, and WebView2's hosts listed. That was before the update check. Results are in [ACCEPTANCE_CRITERIA.md](ACCEPTANCE_CRITERIA.md#evidence).

## Phases

Sizes are relative (S, M, L). They compare tasks and are not time estimates.

| Phase | Delivers | Size | What drives it |
|---|---|---|---|
| 0 Planning | These documents and the design | | |
| 1 Tray base | Widget, menu, logging, manual goal, storage, two languages | **L** | Widget placement on three systems, plus the spikes |
| 2 Goal | Screening, profile, estimate, onboarding, entry editing | **M** | Health rules and wording |
| 3 Reminders | Scheduler, notifications, tone, snooze, pause | **L** | macOS notifications, suspend, time tests |
| | **MVP review** | | |
| 4 History | Week, month, streak, backup, polish | **M** | Safe restore |
| 5 Release | Installers, compatibility, docs | **L** | Three systems and their packaging |

Phase 1 grew from M to L because the approved widget needs a window beside the icon.

## Spikes, first in Phase 1

Throwaway code. Each answers one question.

| # | Question | Passes when | If it fails |
|---|---|---|---|
| S1 | Do reminders with two buttons show and respond on an Intel Mac with free ad hoc signing? | Shown in background; click reaches Rust | Wavy opens its own widget beside the icon as the reminder. It needs no permission or paid account |
| S2 | Does the menu work on GNOME and KDE, Wayland and X11? | Opens and updates in all four | Document the unsupported case |
| S3 | How do installed Windows toasts behave with buttons and Do Not Disturb? | Behaviour written down | Rely on widget actions |
| S4 | Can the widget open beside the icon quickly, with mixed DPI and several monitors? | 50 cycles with no deadlock, under 1 s, idle under 30 MB | Centre it, or keep one hidden window |
| S5 | Suspend, zone change, App Nap, logoff | At most one reminder, never two | System events per platform |
| S6 | What network traffic occurs in 24 h? | None from Wavy; WebView2's listed | Correct the privacy text |

S1–S4 come first because they can change the design. The owner runs S1, S2 and the macOS and Linux parts of S4 on their machines.

## Backlog

Owner: **B** Claude (backend), **F** Antigravity (frontend), **R** Codex (review), **O** Orca.

| ID | Task | Owner | Size | Depends on |
|---|---|---|---|---|
| **Phase 1** | | | | |
| 1.0 | Repository, MIT licence, CI on three systems, `cargo-deny` | O | S | Approval |
| 1.1 | Spikes S1–S4 | B | L | 1.0 |
| 1.2 | Models, errors, contract fixtures | B | S | 1.0 |
| 1.3 | Storage, first migration, durable settings, erase | B | M | 1.2 |
| 1.4 | `app`, entry and goal commands, events | B | M | 1.3 |
| 1.5 | Tray icon, native menu, single instance, exit | B | M | 1.1, 1.4 |
| 1.6 | Widget window: create, place, close | B | M | 1.1, 1.5 |
| 1.7 | Catalogues, language detection, parity test | B | S | 1.0 |
| 1.8 | Tokens, base components, wave | F | M | 1.2 |
| 1.9 | Widget, expanded widget, all Phase 1 states | F | M | 1.6, 1.7, 1.8 |
| 1.10 | Basic settings, autostart, delete everything | F + B | M | 1.4, 1.8 |
| 1.11 | Installable package per system | B | M | 1.5 |
| 1.12 | Review and three-system check | R, O | M | All above |
| **Phase 2** | | | | |
| 2.1 | Goal rules and profile states | B | M | 1.12 |
| 2.2 | Audit of formula, sources and wording | R | S | 2.1 |
| 2.3 | Onboarding and goal screens | F | M | 2.1 |
| 2.4 | Day list with entry edit and delete, the first version of History | F + B | S | 1.12 |
| 2.5 | Passive mode end to end | B + F | S | 2.1, 2.3 |
| **Phase 3** | | | | |
| 3.1 | Grid, gates and tone as pure functions, fake clock | B | M | 2.1 |
| 3.2 | Scheduler thread, reservation, recovery | B | L | 3.1 |
| 3.3 | Notifier per platform, permission state, actions | B | L | S1, S3 |
| 3.4 | Messages in two languages, rule checks | F + R | S | 3.1 |
| 3.5 | Snooze, pause, tone, sound and test in the interface | F | S | 3.2 |
| 3.6 | Spike S5 and S6 on the real app | B | M | 3.3 |
| 3.7 | MVP review against all criteria | R, O | M | All above |
| **Phase 4** | | | | |
| 4.1 | Statistics and history commands | B | S | 3.7 |
| 4.2 | Week, month and reminder screens | F | M | 4.1 |
| 4.3 | Backup, export, import | B | M | 3.7 |
| 4.4 | Data screen | F | S | 4.3 |
| 4.5 | Encryption review, accessibility pass | R, F | M | 4.2 |
| **Phase 5** | | | | |
| 5.1 | Installers: NSIS; dmg; deb and rpm; x64 and ARM64, plus 32-bit Windows | B | L | 4.5 |
| 5.2 | Ad hoc macOS signing, published hashes, "how to open" page, SignPath request | B | S | 5.1 |
| 5.3 | Compatibility matrix on real machines | O | L | 5.1 |
| 5.4 | README, contributing, privacy, third-party licences | O | S | 5.1 |

`rusqlite`, `app` and the contract gate most work. After 1.4, backend and frontend can run in parallel.

## Risks

| # | Risk | Impact | Likelihood | Response |
|---|---|---|---|---|
| R1 | Ad hoc signed reminders do not appear on macOS | Critical | High | S1 first; widget as the reminder if it fails |
| R2 | Apple Silicon is never tested by hand; the owner's Mac is Intel | High | Certain | CI builds and starts it; release marks it untested; ask the community |
| R3 | Someone treats the goal as a prescription | Critical | Medium | Screening, passive mode, wording, sources and an explicit "not clinically reviewed" notice |
| R4 | GNOME shows no tray icon | High | High | Second launch opens the widget; onboarding explains |
| R5 | Widget opens in the wrong place | High | Medium | S4; clamp to work area; menu always works |
| R6 | Duplicate or late reminders after suspend | High | Medium | Reserve first, one slot, S5 |
| R7 | System warnings scare users away from unsigned builds | High | High | Clear opening steps, hashes, own Homebrew tap |
| R8 | Privacy promise larger than reality | High | Medium | WebView2 line, S6 |
| R9 | Opening the widget feels slow | Medium | Medium | S4 decides whether to keep it alive |
| R10 | Tone 3 annoys at first contact | Medium | Medium | Preview in Settings; one-click change |
| R11 | GTK3 stack on Linux is unmaintained | Medium | Certain | Follow Tauri 3 |

Known limits: no progress bar inside native menus; no reliable "dismissed" signal; no position control on Wayland; the bundled time zone data on Windows updates only with Wavy. Flathub does not accept tray-only apps, so it is not a channel.

## Test strategy

| Layer | How | Covers |
|---|---|---|
| Core | `cargo test`, table cases, fake clock | Goal, grid, gates, tone, streak |
| Storage | Temporary database | Constraints, migrations, backup, interrupted restore |
| App | Fake `Clock` and `Notifier` | Races, crash points, idempotency, suspend |
| Contract | Shared JSON fixtures | Rust and TypeScript agree |
| Copy | Test over catalogues | Same keys and parameters, widget line length, banned claims |
| Frontend | Type check, component states in both languages, axe | Layout, keyboard, contrast, 200% text |
| Real system | Written script per system, on installed builds | Tray, reminders, autostart, suspend, logoff |

CI runs these on each pull request, except axe, contrast and 200% text, which are checked by hand, and the last layer, which needs a person. Results are recorded per system and version.
