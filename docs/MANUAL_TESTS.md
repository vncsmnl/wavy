# Manual tests

What automation cannot reach: the real tray, real notifications, sleep, and login. Several steps need waiting, so plan more than an hour per system. Record results at the bottom.

Before you start, set **Wake and sleep** so that now is inside the window. At a weekend, check **Weekends** too. Reminders never fire outside it.

## Every system

| # | Do | Expect |
|---|---|---|
| 1 | Install and open Wavy | The setup window opens in the system language |
| 2 | Finish setup with "None" and a goal | The last page offers breaks and says where Wavy lives. The setup window closes, an icon appears in the tray and the widget opens beside it, once. On Linux the desktop chooses where |
| 3 | Left click the icon (menu → Open Wavy on Linux) | The widget opens beside the icon, fully on screen |
| 3b | With the widget open, click the icon again, once fast and once slowly (Windows, macOS) | It closes and stays closed |
| 4 | Log 250 ml, then Undo | The number rises, then returns |
| 4b | With a reminder open, choose yesterday in History, select Add entry and save a glass | Yesterday stays selected and its total rises. The reminder stays open and the tone stays the same |
| 5 | Settings → Test reminder, then change a setting | A notification with two buttons. A drop hangs on the tray icon, swings from side to side and keeps swinging after the change. With reduced motion in the system, it stands still |
| 6 | Press its **Log 250 ml** button | The widget shows 250 ml more, once. The drop is gone |
| 7 | Test again, press **Snooze** | Nothing is logged. The drop is gone |
| 8 | Close every window, wait for the next reminder time shown in the widget | The reminder arrives |
| 9 | Suspend one minute before a reminder. Wake 30 minutes later | No old reminder. The next one is in the future |
| 10 | Open Wavy a second time | The widget opens. There is still one icon |
| 11 | Turn Wavy's notifications off in the system. Wait for a reminder | The widget opens by itself as the reminder, without taking the keyboard |
| 12 | Restart the computer and log in | The icon is back. No window opens. Data is the same |
| 13 | Quit from the menu | The icon and the process are gone |
| 14 | Settings → Your data → Erase all data | Setup opens again. After quitting and logging in, Wavy does not start |
| 15 | With **Appearance** on System, change the system between light and dark while the panel is open, then while the widget is open | Each window follows at once, title bar included |
| 16 | Set **Appearance** to the opposite of the system, restart Wavy, open the panel and the widget, then choose System again | The choice holds, with no flash of the other colours. System follows the system again |
| 17 | Settings → Reminders. Set Eyes to **Quiet**, 20 min, and work for 20 minutes | No notification. The dot on the tray icon becomes an eye that keeps looking around until the break closes, and the widget offers a 20 s countdown |
| 17b | Turn on **Sound on breaks**, start the countdown and look away. Then start another and press it again before the end, and start a third and close the widget | One short, soft tone at the end of the first. Silence for the other two |
| 18 | Set Movement to **Notify** and press **Try it** | A notification with **Done** and **Snooze**. **Done** removes it and logs no water |
| 19 | With a break almost due, keep typing past its time | It waits for a pause of about 5 s, and never more than 5 min |
| 20 | Leave the keyboard and mouse alone for more than 3 minutes just before a break, then come back | No break is waiting. The interval starts again |
| 20b | With a water reminder almost due, keep typing past its time | It waits for a pause of about 5 s, and never more than 5 min |
| 20c | Leave the keyboard and mouse alone from more than 3 minutes before a water reminder until after its time, then come back | One reminder arrives within about 30 s, unless the next is less than 10 min away. The one after it comes at least half an interval later |
| 21 | Leave a break notification unanswered | It is gone from the screen and the notification centre after 2 minutes |
| 22 | Set all four goals to **Off** | No reminder of any kind. Logging still works |
| 23 | Set Quick glass to Custom, enter 330 ml and check the interval | The widget, tray and next water notification show and log 330 ml |
| 24 | Pause for 30 minutes from the tray, then choose a past time in Settings or the widget | The chosen time shows tomorrow. Both reminders stay quiet and resume without a backlog |
| 25 | On a Saturday or Sunday, Settings → Weekends → **No reminders** | The widget and the menu say that it is the weekend and name the day of the next reminder. Nothing arrives, and logging still works |
| 26 | Capture traffic from a packaged build and its children through setup, restart and wake | No check before setup ends. One HTTPS HEAD to the GitHub page of the latest release after three minutes, then once every 24 h, or an hour after a failed check. Fixed Wavy user agent, no cookies or personal fields |
| 27 | Turn checks off. Choose Check now online and offline | No background checks. Settings shows the installed version and reports current, available or unable to check. Offline failures produce no notification |
| 28 | Use an older build during pause, sleep, a silent weekend or near a reminder. Resume and restart | One silent notice in a free slot. No repeat. The notice, button, tray and Settings open the matching GitHub release in the browser. No automatic download |
| 29 | Repeat in both languages at 200% text with keyboard only | All controls have visible focus and readable labels |

Tip for 8: set **Wake** a few minutes before now, **Sleep** two hours after that, a goal of 1,000 ml and a quick glass of 250 ml. The interval is then 30 minutes, the shortest there is, and the first reminder comes 15 minutes after waking.

## macOS (Intel)

- First open: **System Settings → Privacy & Security → Open Anyway**. Does it work without a paid certificate?
- Does macOS ask for permission to notify? Does the reminder in step 5 arrive, or does the widget open in its place? Both are correct. Write down which one.
- The menu bar icon follows light and dark mode. Wavy does not show in the Dock.
- Steps 19 to 20c must work without a new permission prompt.
- Step 16: the file dialogs of **Your data** have the chosen appearance too.
- With **Open with the system** on, opening Wavy by hand shows only the icon.

## Linux

- Write down the desktop and whether it is Wayland or X11.
- Steps 19 to 20c on GNOME and on KDE. Known limit: on KDE with Wayland, Wavy cannot tell whether you are typing or away, so breaks and water arrive when due.
- GNOME without the AppIndicator extension: step 10 must open the widget, and Settings must have a **Quit Wavy** row.
- Steps 15 and 16 with a GTK theme whose name ends in `-dark`, such as Yaru-dark: **Light** must still give a light panel and widget.
- Known limit, on a desktop without the settings portal: choosing **System** after Light or Dark gives the light appearance, even where the GTK settings prefer dark.

## Windows

- Two monitors with different scales, with the taskbar on each: step 3.
- Log off with Wavy open: Windows does not wait for it.
- Set **Settings → Accessibility → Text size** to 200% and open Wavy again: every button of the widget can be reached.
- Step 15 changes **Settings → Personalisation → Colours → Choose your default app mode**.

## Results

| Date | System, version, desktop | Wavy | Passed | Failed, and what happened |
|---|---|---|---|---|
