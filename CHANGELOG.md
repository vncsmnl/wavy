# Changelog

What changed in each version of Wavy. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.5.2] - 2026-12-31

### Fixed

- **Check for updates** no longer fails when other programs or people on the same connection have used up GitHub's hourly limit. Versions 0.5.0 and 0.5.1 can miss a new version because of it.
- When a check for a new version fails, Wavy tries again after an hour. Before, it waited until the next day.

### Known limits

- Quitting Wavy from the menu right after a change in **Settings**, while an earlier one is still being saved, can lose the last change.
- macOS and Linux were tested by the automatic checks only, not by hand.

## [0.5.1] - 2026-12-31

### Changed

- The dot on the tray icon keeps moving for as long as a reminder is open. Before, it stopped after about ten seconds. It still stands still when your system reduces motion.
- The water reminder has a new sign: a drop that hangs from its tip and swings.

### Fixed

- The sign of a test water reminder stays on the icon until you answer it, log a drink, open the widget or pause. Before, it disappeared after about ten seconds.
- A change made in **Settings** just before closing the window is saved, even while an earlier one is still being saved.
- On Linux without a tray icon, Wavy no longer closes by itself now and then at the end of setup.
- On Linux, the library that talks to the desktop is up to date, with a fix for a fault that could make a program stop answering.

### Known limits

- Quitting Wavy from the menu right after a change in **Settings**, while an earlier one is still being saved, can lose the last change.
- macOS and Linux were tested by the automatic checks only, not by hand.

## [0.5.0] - 2026-12-31

### Added

- Wavy tells you when there is a new version, with one notification and a line in the menu and in **Settings**. It asks GitHub once a day and sends nothing about you, but GitHub sees your IP address, as any website does. It never downloads or installs anything. You can turn off **Check for updates**, or press **Check now**.
- Weekends can have their own waking hours, or no reminders at all.
- **History** lets you add a drink you forgot, today or on a past day.
- The quick glass can be any amount from 1 to 5000 ml, and **Settings** shows about how often Wavy will remind you.
- Pause for 30 minutes, or until a time you choose.
- With **Sound on breaks** on, the 20-second eye countdown ends with a soft tone, so you know when to look back.
- When setup ends, the widget opens once and the last page says where to find Wavy.

### Changed

- Water reminders wait while you are away or typing, as breaks already did. A reminder that arrives while nobody is at the computer does not count as ignored.
- The widget and the menu name the day when the next reminder is a day or more away.

### Fixed

- **Erase all data** leaves the exports you saved in the backups folder alone, as it promises. Before, it deleted any file there whose name started with `wavy-`.
- Times save with one click on **Save**. Before, typing `730` and clicking **Save** needed a second click, and times such as `130` or `030` were not accepted. A time that cannot be saved goes back to the last one and says why.
- Changing another setting, such as **Sound**, no longer drops the hours you had just typed.
- A snoozed reminder comes back at the time you were told.
- When water is **Off**, the widget and the menu no longer announce a next water reminder.
- If you use only the breaks, you can pause and resume them from the widget and the menu. **Settings** keeps every pause choice while a timed pause is on.
- On Windows, a water notification leaves the screen and the notification centre once you answer it elsewhere.
- Erasing or restoring your data also clears the breaks that were waiting.
- After the computer's clock moves back, the goal you saved last is the one that counts.
- A very large diary exports to a file that Wavy can restore. If that is not possible, Wavy says so and leaves the old file alone.
- A backup you chose to restore is dropped if you cancel, close the window or erase your data.
- **History** keeps its **Week** and **Month** tabs after a week without entries.
- On macOS 13 and older Linux systems, the falling drop is blue again.
- Quick changes in **Settings** are all saved, even while an earlier one is still being saved or if you switch to **History**.
- After a restore, **Settings** never offers the same file again or shows the settings from before.
- If a new goal estimate fails during setup, Wavy no longer offers the old number. You can try again.
- **History** shows a drink you logged elsewhere while a form was open, also after **Cancel**.
- The menu no longer offers **Snooze** during a pause without an end, where it did nothing.

## [0.4.0] - 2026-12-31

### Added

- The dot on the tray icon acts out each reminder. It drips for water, looks around and blinks for your eyes, stretches, or rolls on the wave to get you moving. It moves for about ten seconds, then holds still until you answer. It does not move when your system reduces motion.

### Changed

- The reminder to change position is now a reminder to stretch. Your choice and interval stay as they were.
- Times are always in 24 hours. The fields for waking, sleeping and editing an entry no longer ask for AM or PM. You can type `7`, `730` or `7:30`, or use the arrow keys.

### Fixed

- With a larger **Text size** in Windows, the widget grows with the text and scrolls when it runs out of room. Before, its buttons were cut off.
- On Windows, the tray icon no longer stays empty after signing in when Wavy starts before the taskbar is ready.
- In Windows contrast themes, today stands out from the other days in the month, and the water line no longer crosses the amount while it changes.
- Screen readers no longer find an outdated amount while the number is changing.
- On macOS, **Settings** and **History** open from the widget every time. Before, the window could close at once and then stay closed until you restarted Wavy.
- On macOS, Wavy stays out of the Dock and lives only in the menu bar.
- On macOS, the widget opens at the right end of the menu bar when a menu bar manager hides the icon, or when Wavy has just started. Before, it opened at the left edge of the screen.
- On macOS, the menu bar icon is about the size of the system ones.

### Known limits

- On KDE with Wayland, Wavy cannot tell whether you are typing or away, so breaks arrive when due.
- Some checks still need a person or a computer the project does not have, such as screen readers, two monitors and ARM. The [open issues](https://github.com/vncsmnl/wavy/issues?q=is%3Aissue+is%3Aopen+label%3Atesting) list them.
- The installers have no paid certificate, so Windows and macOS show a warning the first time.

## [0.3.0] - 2026-12-31

### Added

- Reminders to rest your eyes, change position and move. All three are off until you turn them on in **Settings → Reminders**, each with its own interval.
- Every goal, water included, can be **Off**, **Quiet** or **Notify**. Quiet shows a dot on the icon and a line in the widget, with no notification.
- Wavy keeps notifications few. Breaks wait for a pause in your typing, time away from the computer counts as a break, and water and breaks together send at most two notifications an hour. Ignore two breaks in a row and they slow down.
- A 20-second countdown in the widget for resting your eyes.
- Motion in the widget and windows: a drop falls when you log water, a wave spreads from it and raises the level, and the goal gets a small celebration. It stops when your system reduces motion.
- The widget can be dragged, and stays where you leave it.

### Changed

- New logo: a body of water carrying a dot, in light blue. In the tray, deeper water rises inside it as you drink, and the dot appears when a reminder is waiting.
- Backups now include the break settings. Wavy 0.2.0 and 0.1.0 cannot restore a backup made by this version.
- The Windows installer asks the system to refresh the icons it keeps, so an update does not leave the old one behind.

### Fixed

- Tray submenus on Linux showed empty labels.
- Snooze did nothing on a test notification.

### Known limits

- On KDE with Wayland, Wavy cannot tell whether you are typing or away, so breaks arrive when due.
- Break reminders have not been tested by hand on macOS or on Linux desktops. The [open issues](https://github.com/vncsmnl/wavy/issues?q=is%3Aissue+is%3Aopen+label%3Atesting) list what to check.
- The installers have no paid certificate, so Windows and macOS show a warning the first time.

## [0.2.0] - 2026-12-30

### Added

- Light mode. Wavy follows your system, or you choose System, Light or Dark in **Settings → Appearance**.

### Changed

- Backups now include the appearance. Wavy 0.1.0 cannot restore a backup made by a newer version.

### Known limits

- Wavy has not been tested by hand on macOS, on Linux desktops or on ARM computers. The [open issues](https://github.com/vncsmnl/wavy/issues?q=is%3Aissue+is%3Aopen+label%3Atesting) list what to check.
- The installers have no paid certificate, so Windows and macOS show a warning the first time.
- On a Linux desktop without a settings portal, going back to System after choosing Light or Dark shows the light appearance.

## [0.1.0] - 2026-12-30

The first version.

### Added

- Reminders between the time you wake and the time you sleep, with buttons to log a glass or snooze. Their tone gets sharper when you ignore them.
- A small widget by the tray or menu bar icon: log a glass, undo, pick another amount, snooze and pause.
- A suggested daily goal based on published references, or a goal of your own. Wavy suggests no goal when a health answer calls for professional advice.
- History by week and month, with entries you can edit.
- Backup, export to JSON and CSV, restore, and erase all data.
- English and Brazilian Portuguese, following your system language.
- Installers for Windows (x64, ARM64 and 32-bit), macOS (Intel and Apple Silicon), and Debian, Ubuntu and Fedora (x64 and ARM64).

### Known limits

- The installers have no paid certificate, so Windows and macOS show a warning the first time.
- Wavy has not been tested by hand on macOS, on Linux desktops or on ARM computers. The [open issues](https://github.com/vncsmnl/wavy/issues?q=is%3Aissue+is%3Aopen+label%3Atesting) list what to check.

[Unreleased]: https://github.com/vncsmnl/wavy/compare/v0.5.2...main
[0.5.2]: https://github.com/vncsmnl/wavy/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/vncsmnl/wavy/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/vncsmnl/wavy/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/vncsmnl/wavy/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/vncsmnl/wavy/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/vncsmnl/wavy/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/vncsmnl/wavy/releases/tag/v0.1.0
