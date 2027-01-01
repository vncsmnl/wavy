# Acceptance criteria

The MVP is the end of Phase 3. Every row needs evidence on Windows, macOS **and** Linux where marked ●, with system version, desktop and date. The [evidence](#evidence) says what was run and what still needs a person.

| # | Criterion | Passes when | Real system |
|---|---|---|---|
| 1 | Works without a window | Close everything. The next reminder still fires. Quit ends the process | ● |
| 2 | Tray on three systems | Icon, menu text, next time, every action and quit work after install and login. Left click opens the widget on Windows and macOS. GNOME without the extension reaches the widget by second launch | ● |
| 3 | Logging | Six presets (3000 ml) + 125 custom + 200 other → 3125 pure, 200 other. Edit 125 → 100 and delete 150 → 2950. Zero, negative and future are rejected | |
| 4 | Persistence | Same data after reboot, after killing the process right after an entry, and after migrating from each earlier version. A failed migration leaves the original intact | ● |
| 5 | Documented goal | Male/none 2000, male/1–2 cups 1700, female/none 1600, female/3+ 1000. Source and each deduction are visible. Changing weight changes nothing | |
| 6 | Missing data | Skipped age, skipped sex, heat or intense exercise, and "not sure" never show an estimate. With "none of these", the first three can set a manual goal and get reminders. "Not sure" is diary only. Screening not asked yet: manual goal, no reminders | |
| 7 | Background reminders | Shown with permission and chosen sound. Refused permission is displayed. The widget that replaces a refused notification counts as a shown reminder; one that nothing could show never escalates tone. Tone follows 3 → 4 → entry 3 → fifth ignored 3 → next day 3 | ● |
| 8 | No duplicates | Repeated tick, second instance, double click, repeated clock hour, and crash before or after display give at most one reminder per slot and one entry per id | ● |
| 9 | Sleep | Silent at 06:59 and 23:00, allowed at 07:00 and 22:59. Also 22:00–06:00 workers, clock changes, zone changes and pause | |
| 10 | Snooze | Reminder 08:00, snoozed 08:02 → one return at 08:12, not counted as ignored. An entry at 08:11 cancels it. Snooze at 22:55 does not fire at 23:05 | ● |
| 11 | Suspend | Suspend 07:59, wake 15:05 → nothing old, next at 16:00. Same for hibernate, power off, and suspend with a reminder open | ● |
| 12 | Health protection | Each screening answer, under 18, and not sure remove the estimate and cancel reminders at once. A professional number never shows fill, percent or streak | |
| 13 | No excess | 500 water + 200 other in 59 min silences and counts 500. It lifts at 60 min. 2800 ml in 4 waking hours cannot enable reminders. Goal met silences. No message names an amount or asks to catch up | |
| 14 | Automated checks | `fmt`, `clippy`, `cargo test`, type check, contract and copy tests pass on three systems | |

Also required for the MVP:

| # | Criterion | Passes when |
|---|---|---|
| 15 | Next reminder after an entry | 120-min grid: entry at 14:03 → 16:00; at 17:10 → 20:00 |
| 16 | Language | pt-BR and pt-PT → Portuguese; en, de, fr → English. No missing key |
| 17 | Privacy | 24 h capture covers Wavy and its child processes. Only the optional GitHub release check is allowed after setup, once a day, an hour after a failure, or on request. List WebView2 connections separately |
| 18 | Accessibility | Log, undo, snooze, pause and change goal by keyboard and with a screen reader. AA contrast. Usable at 200% text |
| 19 | Footprint | Windows: idle under 30 MB with no window, widget under 1 s. Linux loads WebKitGTK at start, so its idle memory is higher |
| 20 | Delete everything | Database, side files, logs, own backups and autostart are gone. The dialog says exported files remain |

Phase 4 adds: JSON round trip without loss, newer schema refused, restore interrupted at every step keeps the old data, CSV opens without running formulas, averages and streaks match hand-checked cases.

Version 0.5.0 adds: weekends with their own hours or silence; one held water reminder after time away or typing, and the next at least half an interval after it; an entry on a past day updates that day, the average and the streak, and never the tone or an open reminder; a chosen pause ends on time; the check for a new version stays off when turned off and never repeats a notice.

## Evidence

The network results below predate the optional update check.

Version 0.1.0, 2026-12-30. **Auto**: automated tests with a fake clock and a fake notifier, run on Windows 11 and Debian 12. **Live**: the real app. Linux means Debian 12 in a container with a virtual X11 screen, not a desktop. Row 14 comes from GitHub Actions. macOS has only run the automated tests there.

| # | Windows 11 | Linux | macOS | Still open |
|---|---|---|---|---|
| 1 | Live: reminder with no window open, clean quit | Live: reminder with no window open | | |
| 2 | Live: tray, widget placement, second launch, install and uninstall | Live: no tray host, second launch opens the widget. The x64 packages install on clean Debian 12, Ubuntu 24.04 and Fedora containers | | GNOME, KDE, a restart |
| 3 | Auto. Live: log, undo, other drink | Auto | | |
| 4 | Auto. Live: process killed right after an entry | Auto | | A restart, a power cut |
| 5 | Auto. Live: male, 1–2 cups, 1700 | Auto | | |
| 6 | Auto | Auto | | |
| 7 | Auto. Live: notification, and its Log button pressed by the owner. The fallback was checked with a simulated refusal | Auto. Live: notification, and the widget when no server answers | | Turning notifications off in Windows |
| 8 | Auto, with 200 races between two ticks. Live: two launches, one process | Auto | | |
| 9 | Auto | Auto | | |
| 10 | Auto | Auto | | Pressing Snooze on a real notification |
| 11 | Auto, with clock jumps | Auto | | Real suspend and hibernate, on every system |
| 12 | Auto | Auto | | |
| 13 | Auto. Live: 750 ml within an hour put reminders on hold | Auto | | |
| 14 | Pass on x64 and ARM64. Tests also pass as a 32-bit build | Pass on x64 and ARM64 (Ubuntu 24.04) | Pass on Intel and Apple Silicon | |
| 15 | Auto | Auto | | |
| 16 | Auto. Live: English system, then Portuguese | Live: Portuguese system | | |
| 17 | Strict CSP and no network code. No open connection seen in a short check | | | The 24 h capture |
| 18 | axe: no violations in 60 screens, both languages. No overflow at 200% text. Contrast colours checked in a browser | | | Screen readers, high contrast |
| 19 | Idle: 28 MB working set, 3.3 MB private. Widget in about 0.4 s | Idle: about 170 MB resident, mostly shared WebKitGTK libraries | | |
| 20 | Live: database, backups and autostart gone, log emptied | Auto | | |

Version 0.2.0, 2026-12-30: the automated checks passed again on the same systems. On Windows 11, the released x64 installer installed, opened in the light appearance of the system, updated a new 0.1.0 install with an automatic backup, and uninstalled. The rest of the table was not repeated.

### Windows, 2026-12-31

Builds after 0.3.0, on Windows 11 Pro 26200 and in Windows Sandbox (Windows 11 Enterprise 26100). The published 0.3.0 was used where noted.

| # | Checked | Still open |
|---|---|---|
| 2, 4 | Restart with the widget open: Windows did not wait. After signing in, Wavy started in the tray with no window, the right level and the entry made just before the restart. With autostart off it did not start. Autostart off and Erase all both removed the Run value | A power cut |
| 2 | Explorer stopped, Wavy started, Explorer started: 0.3.0 kept an empty icon, the new build showed the right level | |
| 7 | With notifications turned off, the widget opened in their place and did not take the focus | |
| 11 | The process frozen across a due reminder: nothing was shown or recorded afterwards, and the next one was in the future. Frozen with a reminder open: it became Cancelled, and Snooze on its old notification planned nothing. In real S3 sleep across a due reminder, nothing was shown or recorded after waking | Real sleep of more than 90 seconds with a reminder open, hibernate, Modern Standby |
| 14 | The published x86 installer on x64 Windows: install, **Log 250 ml** once, Snooze, uninstall with the data kept | 32-bit Windows 10, Windows on ARM |
| 17 | Kernel network events for 1 h 41 min on a desktop, with the app installed and test copies in use: none from `wavy.exe`. WebView2 reached Microsoft servers and the DNS servers set on the computer. A 4-minute trace in Windows Sandbox gave the same, and the WebView2 log there named `config.edge.skype.com` and `ecs.nel.measure.office.net` | The full 24 h was not run. The owner accepted the shorter capture |
| 18 | The four contrast themes, applied with the windows open. Widget at 100%, 130% and 200% text size | Speech of NVDA and Narrator |
| Breaks | Done and Snooze on the notification, the return after a snooze with no second Snooze, removal after 2 minutes, a notice left by an earlier run, and Quiet with no notification | |
| Appearance | A change of the system theme with the widget and Settings open, a choice against the system, a restart, and no flash of the other colours | |

No run by hand is recorded here for the released 0.4.0 or for 0.5.0.

The remaining checks are in [MANUAL_TESTS.md](MANUAL_TESTS.md) and in the [issues labelled testing](https://github.com/vncsmnl/wavy/issues?q=label%3Atesting).
