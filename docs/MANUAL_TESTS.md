# Manual tests

What automation cannot reach: the real tray, real notifications, sleep, and login. About 20 minutes per system. Record results at the bottom.

Before you start, set **Wake and sleep** so that now is inside the window. Reminders never fire outside it.

## Every system

| # | Do | Expect |
|---|---|---|
| 1 | Install and open Wavy | The setup window opens in the system language |
| 2 | Finish setup with "None" and a goal | An icon appears in the tray. No widget or window stays open |
| 3 | Left click the icon (menu → Open Wavy on Linux) | The widget opens beside the icon, fully on screen |
| 3b | With the widget open, click the icon again, once fast and once slowly (Windows, macOS) | It closes and stays closed |
| 4 | Log 250 ml, then Undo | The number rises, then returns |
| 5 | Settings → Test reminder | A notification with two buttons |
| 6 | Press its **Log 250 ml** button | The widget shows 250 ml more, once |
| 7 | Test again, press **Snooze** | Nothing is logged |
| 8 | Close every window, wait for the next reminder time shown in the widget | The reminder arrives |
| 9 | Suspend one minute before a reminder. Wake 30 minutes later | No old reminder. The next one is in the future |
| 10 | Open Wavy a second time | The widget opens. There is still one icon |
| 11 | Turn Wavy's notifications off in the system. Wait for a reminder | The widget opens by itself as the reminder, without taking the keyboard |
| 12 | Restart the computer and log in | The icon is back. No window opens. Data is the same |
| 13 | Quit from the menu | The icon and the process are gone |
| 14 | Settings → Your data → Erase all data | Setup opens again. After quitting and logging in, Wavy does not start |

Tip for 8: set **Wake** a few minutes before now and a goal of 10 glasses or more. The shortest interval is 30 minutes and the first reminder comes half an interval after waking.

## macOS (Intel)

- First open: **System Settings → Privacy & Security → Open Anyway**. Does it work without a paid certificate?
- Does macOS ask for permission to notify? Does the reminder in step 5 arrive, or does the widget open in its place? Both are correct. Write down which one.
- The menu bar icon follows light and dark mode. Wavy does not show in the Dock.
- With **Open with the system** on, opening Wavy by hand shows only the icon.

## Linux

- Write down the desktop and whether it is Wayland or X11.
- GNOME without the AppIndicator extension: step 10 must open the widget, and Settings must have a **Quit Wavy** row.
- AppImage: move the file after turning on **Open with the system**, open it once, log in again. It still starts.

## Windows

- Two monitors with different scales, with the taskbar on each: step 3.
- Log off with Wavy open: Windows does not wait for it.

## Results

| Date | System, version, desktop | Wavy | Passed | Failed, and what happened |
|---|---|---|---|---|
