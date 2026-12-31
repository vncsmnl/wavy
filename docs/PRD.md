# Wavy: product requirements

Status: approved on 2026-12-30.

Wavy is a small tray app that reminds you to drink water, with attitude. It can also remind you to rest your eyes, stretch and move, when you ask for it. It runs on Windows, macOS and Linux, works offline and keeps your records on your computer. After setup it checks GitHub for releases daily by default. Settings lets you turn checks off or check manually. GitHub sees your IP address. It is open source under the MIT license.

## Goals

1. Log a glass of water in two clicks.
2. Remind at sensible times, in a voice nobody confuses with a health app.
3. Suggest a daily goal only when there is a documented source for it, and say where it came from.
4. Stay quiet when it should: asleep, paused, goal met, or when health conditions make a generic goal unsafe.

## Not goals

Accounts, sync, telemetry, remote backend, social features, challenges, medical advice, automatic downloads or installation of updates, ounces, weather lookup, a permanent dashboard.

It must not look like a health app, look like a little game, take much of the user's time, or hide its personality.

## Surfaces

The design file is [`design/wavy-nivel.figcraft`](design/wavy-nivel.figcraft). Rendered screens are in [`design/png/`](design/png/). They show an earlier design, before breaks, weekends and the update check.

| Surface | What it is | Opens from |
|---|---|---|
| Widget | 330 × 150 tile that fills with water. Shows amount, goal, next reminder, one short line and one main action | Left click on the tray icon (Windows, macOS); "Open Wavy" in the menu; second launch; once by itself when onboarding closes |
| Expanded widget | Same tile plus other volumes, custom volume, other drink, snooze, pause (also until a chosen time), history, settings | "More" button |
| Tray menu | Native menu with the main actions in text, and a line when a new version is available | Right click; on Linux, the click the desktop provides |
| Water reminder | Native notification with "Log 250 ml" and "Snooze 10 min" where the system supports buttons | Scheduler, or "Test reminder" |
| Break reminder | Native notification with "Done" and "Snooze", or only the moving dot of the tray icon and a line in the widget | Scheduler, or "Try it" in Settings |
| New version | One silent native notification per version, with "View release" | Daily check |
| Panel window | Onboarding, History or Settings. One window, created on demand and destroyed on close | Widget or menu |

The widget looks the same on every system: compact, one accent of water. It is light or dark as the system is, and Settings can fix either one. Notifications and the right-click menu stay native. macOS uses the system font. Windows and Linux ship Inter (OFL), because SF Pro cannot be redistributed.

### Onboarding path

```text
Health ─┬─ None of these ─► Profile ─┬─ enough data ─► Estimate ─► confirm or type another
        │                            └─ missing or not moderate ─► Manual goal
        └─ any box, or "Not sure" ─► Diary only (optional professional note)

Every path ─► Breaks (all off, optional) ─► done
```

Wavy asks the system for notification permission once a goal is set. The diary-only path asks only when a break is chosen. Finishing turns on autostart. The last page, about breaks, also says where Wavy lives, and the widget opens once when the panel closes. Restoring a backup or editing the profile later does not open it.

### Widget states

| State | Top right | Main action | Rule |
|---|---|---|---|
| Normal | Next reminder | + quick volume | Water height = pure water ÷ goal |
| Reminders unanswered | Next reminder, orange | + quick volume | Text also changes; colour is never the only signal |
| Just logged | Next reminder | Undo, for 10 s | Then returns to normal |
| Water due (Quiet) | "Water due" | + quick volume | Water reminders set to Quiet |
| Reminder held | Empty | + quick volume | The person is away or typing |
| Goal met | Check, "Tomorrow", or the day when it is later | More | Water stops at 100%. No praise for drinking beyond it |
| Paused | "Paused" | Resume | Water turns gray |
| Asleep | Wake time | More | Logging still works |
| Day off | Day and time of the next reminder | + quick volume | Weekend with reminders off |
| No goal | Empty | Set goal | Amount only, no reminders |
| Passive (health) | Empty | + quick volume | Amount only: no fill, percent, streak or reminders |
| Break waiting | Unchanged | Done, or a 20 s countdown for the eyes, which ends with a soft tone when break sound is on | Snooze stays beside it. A water notification waiting for an answer comes first |
| Save failed | "Not saved" | Retry | Neutral text. The amount on screen never includes the unsaved entry |

## Functional requirements

| ID | Requirement | Phase |
|---|---|---|
| F1 | Stay in the tray with no window open; one instance per user | 1 |
| F2 | Open the widget from the tray icon; fall back to the native menu | 1 |
| F3 | Log pure water: 150, 250, 350, 500, 750, 1000 ml or custom | 1 |
| F4 | Log other drinks separately; they never count toward the goal | 1 |
| F5 | Undo the last entry | 1 |
| F6 | Manual goal, quick volume, language, start with the system | 1 |
| F7 | Interface follows the system language: pt-BR or English | 1 |
| F8 | Health screening before any estimate | 2 |
| F9 | Partial profile; explained estimate; manual goal when data is missing | 2 |
| F10 | View, edit and delete individual entries, in a day list. Phase 4 adds the week, month and reminder tabs around it | 2 |
| F11 | Automatic interval from goal and waking hours | 3 |
| F12 | Four tones, escalation, cooldown, snooze, timed pause, sleep silence, sound on/off | 3 |
| F13 | Test reminder button | 3 |
| F14 | Week, month, streak and reminder history | 4 |
| F15 | CSV and JSON export, JSON import, local backup, delete everything | 4 |
| F16 | Installers for three systems | 5 |
| F17 | Break reminders for eyes, stretching and movement. Each is off by default and has its own interval | 6 |
| F18 | Every goal, water included, can be off, quiet or notify | 6 |
| F19 | Few interruptions: wait for a pause in typing, count time away as a break, combine breaks, send at most two notifications an hour, and slow down when breaks are ignored | 6 |
| F20 | Weekends with the same hours as weekdays, their own hours, or no reminders. Set in Settings, not in onboarding | 7 |
| F21 | Water reminders wait while the person is away, and for up to five minutes while they type | 7 |
| F22 | Add an entry to today or to a past day in History | 7 |
| F23 | Custom quick volume, with the approximate interval shown in Settings | 7 |
| F24 | Pause for 30 minutes or until a chosen time | 7 |
| F25 | Tell people about a new version. Daily check on by default, can be turned off, manual check in Settings. Nothing is installed automatically | 7 |

A basic "delete everything" ships with Phase 1, because the app stores personal data from its first build.

## Defaults

Wake 07:00, sleep 23:00, every day. The weekend can have its own hours or no reminders. Quick volume 250 ml. Snooze 10 min. Tone 3. Sound on. Activity moderate, as the brief sets. Heat has no default: it stays unknown until the user answers the heat and exercise question, and no estimate appears before that. Break reminders: off, with 30 min for eyes, 45 min for stretching and 60 min for movement once turned on, and no sound. Daily check for a new version: on. Start with the system: on, set once at the end of onboarding, and the user can turn it off.

Snooze choices are 10, 15, 20 and 30 min. The 10-minute floor matches the cooldown.

## Language

- Languages in v1: `pt-BR` and `en`.
- The first entry in the system's preferred language list decides. Any `pt*` selects pt-BR. Everything else selects English.
- Settings has a manual override: System, Português, English.
- Humour is written separately for each language, never translated literally.
- Times use 24 h. Volumes use ml.

## Accessibility

Target is WCAG 2.2 AA: full keyboard use, visible focus, live region after logging, `role="progressbar"` with a text value, text usable at 200%, targets of at least 32 px, no meaning carried by colour alone, `prefers-reduced-motion` stops the wave, `forced-colors` and `prefers-contrast` supported. `Esc` closes the widget and returns focus.

## Privacy statement

> Everything stays on this computer. Wavy doesn't collect or send anything.
> On Windows, the interface uses Microsoft Edge WebView2, a system component with Microsoft's own privacy policy.
>
> Once a day, Wavy asks GitHub for the latest version. It sends no personal data. GitHub sees your IP address, as on any website.

The first two lines are under **Your data**, the last one beside **Check for updates**. The WebView2 line is necessary: WebView2 has required diagnostic data an app cannot turn off ([Microsoft](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy)).

## Decisions approved on 2026-12-30

| # | Decision |
|---|---|
| Q1 | **No paid Apple account.** macOS builds use free ad hoc signing. Users approve the app once in System Settings → Privacy & Security → Open Anyway ([Apple](https://support.apple.com/en-us/102445)) |
| Q2 | Windows v1 is unsigned and shows a SmartScreen warning. Apply to SignPath after the first release |
| Q3 | The v1 database is not encrypted, and the app says so |
| Q4 | The privacy text mentions WebView2 |
| Q5 | pt-PT systems get pt-BR. Settings has a language override |
| Q6 | Minimum: Windows 10, macOS 13, Linux with WebKitGTK 4.1 |
| Q7 | The project owner tests on real Windows, Linux and macOS machines. The Mac is **Intel**. Apple Silicon builds are released as untested by hand until someone with that hardware reports |
| Q8 | No clinician is available. Health rules rest on peer-reviewed sources, and the app and README state that no health professional reviewed Wavy itself |
