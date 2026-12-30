# Acceptance criteria

The MVP is the end of Phase 3. Every row needs evidence on Windows, macOS **and** Linux where marked ●, with system version, desktop and date. Nothing below has been run yet.

| # | Criterion | Passes when | Real system |
|---|---|---|---|
| 1 | Works without a window | Close everything. The next reminder still fires. Quit ends the process | ● |
| 2 | Tray on three systems | Icon, menu text, next time, every action and quit work after install and login. Left click opens the widget on Windows and macOS. GNOME without the extension reaches the widget by second launch | ● |
| 3 | Logging | Six presets (3000 ml) + 125 custom + 200 other → 3125 pure, 200 other. Edit 125 → 100 and delete 150 → 2950. Zero, negative and future are rejected | |
| 4 | Persistence | Same data after reboot, after killing the process right after an entry, and after migrating from each earlier version. A failed migration leaves the original intact | ● |
| 5 | Documented goal | Male/none 2000, male/1–2 cups 1700, female/none 1600, female/3+ 1000. Source and each deduction are visible. Changing weight changes nothing | |
| 6 | Missing data | Skipped age, skipped sex, heat or intense exercise, and "not sure" never show an estimate. With "none of these", the first three can set a manual goal and get reminders. "Not sure" is diary only. Screening not asked yet: manual goal, no reminders | |
| 7 | Background reminders | Shown with permission and chosen sound. Refused permission is displayed and never escalates tone. Tone follows 3 → 4 → entry 3 → fifth ignored 3 → next day 3 | ● |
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
| 17 | Privacy | 24 h capture shows no connection from Wavy's process. WebView2 connections are listed |
| 18 | Accessibility | Log, undo, snooze, pause and change goal by keyboard and with a screen reader. AA contrast. Usable at 200% text |
| 19 | Footprint | Targets from spike S4: idle under 30 MB with no window, widget under 1 s. Replace with measured limits after S4 |
| 20 | Delete everything | Database, side files, logs, own backups and autostart are gone. The dialog says exported files remain |

Phase 4 adds: JSON round trip without loss, newer schema refused, restore interrupted at every step keeps the old data, CSV opens without running formulas, averages and streaks match hand-checked cases.
