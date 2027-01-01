# Scheduler and notification engine

Status: approved on 2026-12-30.

## Release notices

After setup, and while daily checks are on, a newer stable release can trigger one silent native notice per version. Its button opens the release page. Wait through pauses, sleep, silent weekends and open reminders. Wait while water is due or held for input. Leave ten minutes around planned and recent reminders. Breaks and release notices share a limit of two notifications in any hour, including water. Reserve room for planned water notifications. A release notice never delays or cancels water. If the system refuses delivery, count nothing and try again after the next check or a restart. Release notices never affect tone, ignored reminders, streaks or break cooldowns.

## When reminders happen

```text
W = waking minutes            07:00–23:00 → 960
G = goal, Q = quick volume    2000, 250
N = ceil(G / Q)               8
I = max(30, ceil(W / N))      120 min
first point = wake + floor(I / 2), then every I, strictly before sleep
→ 08:00, 10:00, … 22:00
```

| Goal / quick | W | I | Points |
|---|---:|---:|---|
| 2000 / 250 | 960 | 120 | 08:00 … 22:00 |
| 1750 / 250 | 960 | 138 | 08:09 … 21:57 |
| 1250 / 250 | 960 | 192 | 08:36 … 21:24 |
| 2000 / 150, 4 h awake | 240 | 30 | Floor applied |

- **After a live entry**, the next reminder is the first grid point at least `I / 2` from now. Logged at 14:03 → 16:00. Logged at 17:10 → 20:00.
- Consecutive normal reminders are at least `I` apart. After a goal or schedule change, compare against the previous reminder and the new `I`.
- The exception is a reminder shown more than 60 s late, because Wavy held it. The next normal point is then at least `I / 2` after the moment it was shown. With `I` = 120, one planned for 08:00 and shown at 09:49 skips 10:00, and the next is 12:00. A held snooze follows the same rule.
- The interval never shrinks because the user is behind.
- A sleep window crossing midnight is supported. Goals and totals still use the local calendar day.
- Saturday and Sunday use the weekday hours, hours of their own, or no reminders. A window belongs to the day it starts on: Friday's still runs after midnight on a silent Saturday, and Sunday's own hours may end on Monday. `W`, `I` and the points come from that window's hours. If two windows overlap, the one that started last gives `I`.
- A goal must be safe in the shorter of the two windows. A weekend with no reminders does not count.
- On a day with reminders off, water and breaks are silent and the diary still works. The hold is `dayOff`, from the last bedtime before it until midnight at its end. The widget and the menu name the weekday of the next reminder, or of the end of a pause, when it is 24 hours or more ahead or later than tomorrow, and always on a day off.
- Grid points in a clock-change gap are skipped. Wake and sleep times in a gap move to the first existing minute. If the entire waking window falls in the gap, there is no wake time for that window. A repeated local time uses its first occurrence for wake, sleep and grid points.

## The loop

One `std::thread` owns the schedule. It waits on a channel for at most 30 s and recomputes from the wall clock and the database.

```text
now = UTC wall clock; reset the jiff time zone cache
if the clock jumped, the zone changed or the day changed → recompute
if newly due and late by more than 60 s → drop it as missed, plan the next future point
if due and every gate passes → reserve row, commit, show, store result
wait min(time to next event, 30 s) or until a command wakes it
```

Sleeping until the due time would be wrong: `Instant` stops during suspend on Linux and macOS but not on Windows. Only one next reminder is ever stored, so nothing can pile up.

**Waiting for input.** When the system reports at least three minutes without input, Wavy holds one due water notification until the first tick back. While typing, it waits for five seconds without input or five minutes from the due time, whichever comes first. A return from away and a requested snooze both skip this typing delay. The usual 30 s loop checks for input. With no idle reading, neither delay applies. Quiet water hints keep their schedule.

The wait lives in memory. While Wavy waits for typing to stop, the widget and the menu show the latest time the reminder can arrive, and Snooze works. While the person is away, they show no next time. A point that fails a gate is dropped, not held. Wavy checks the gates again before sending, and skips the held point if the next regular reminder it would really send is less than ten minutes away. Sleep, a new day or replanning clears the wait.

**Reserve before showing.** A unique `slot` row is committed first. A crash between commit and display loses one reminder and never duplicates one. On start, a leftover `reserved` row becomes `unknown` and is not resent.

## Gates

In order. The first that fails wins.

1. Screening is anything but "no", known age under 18, or no goal
2. Goal met
3. Paused
4. Outside waking hours
5. 700 ml or more logged in the last 60 min
6. Less than 10 min since any attempt, or two attempts in the last 60 min
7. Another reminder still open

Failing a gate drops the point. There is no queue.

## Life of a reminder

```text
reserved ─┬─ accepted ─┬─ logged      live entry within 10 min
          │            ├─ snoozed     returns once, after the snooze time
          │            ├─ ignored     10 min passed with neither
          │            └─ cancelled   pause, goal met, sleep, setting change
          ├─ failed    system refused it
          └─ unknown   crash or restart in between
```

"Ignored" means **no entry was recorded**. It never means the person did not drink, and the interface says "no entry". Closing the notification is not used, because systems report it unreliably. Failed, unknown, missed and test reminders never count as ignored. If the computer suspends while a reminder is open, it is cancelled. Wavy also cancels an unanswered notification if the idle reading at expiry shows no input since it was sent. Partial inactivity or an unknown reading still counts as ignored. In both cases the notification stays on screen and a late press can still log water.

- **Snooze** replaces the open reminder with one return, after the snooze time in Settings: 10, 15, 20 or 30 min. It is dropped if it would fall in sleep time. It cannot chain: the returned reminder has no snooze button. A snooze from the widget with no open reminder delays the next point by the same time.
- **Pause** lasts 30 min, 1 h, 2 h, until the next wake time, until resumed, or until a chosen local time. The chosen time, **Until…**, is the last choice in the widget and in Settings. The tray menu does not have it. A chosen time must be in the future and at most 24 h away. A time already past means tomorrow. It survives restarts.
- **Test** ignores tone changes and history counts, and has its own 3 s limit. It is allowed at any hour because the user asked for it. Nothing else skips the gates. Its sign on the tray icon stays until the person answers the test, records a volume for today, opens the widget or pauses, or until a new reminder sign takes over. It covers a break sign that was already there, which returns when the test ends. Only the shell knows this sign, so a restart ends it.

## Breaks

Eye, stretching and movement reminders are optional and default to off, including after an update. Their default intervals are 30, 45 and 60 minutes. Each accepts 20, 30, 45, 60, 90 or 120 minutes. Breaks start after onboarding and use the same waking hours and pause as water. Any water goal, screening answer or age is compatible with breaks.

- **Off** suppresses alerts. **Quiet** shows the due state in the snapshot without sound, a system notification or an automatically opened widget. Quiet water exposes `waterDueNow`, preserves the planned grid and does not raise tone. Quiet break notices stay open until the next break, an answer, or a condition that stops them from applying. **Notify** uses the native notification or opens the widget when the system refuses it. Break sound has its own switch and defaults to off. It also allows one soft tone at the end of an eye countdown the user started, in Quiet too, because the user is looking away. A countdown that is cut short stays silent.
- Clocks are in memory. A kind starts a full interval after enabling it, starting Wavy, resuming, waking or returning. Changing one kind leaves the others alone. Being away for at least three minutes suspends the break clocks. A suspend gap clears pending breaks. The first tick with recent input starts full intervals again. When idle time is unavailable, Wavy treats the user as present. Idle ticks with no change publish no snapshot.
- Notify breaks wait for five seconds without input, or for five minutes after the due time, whichever comes first. The scheduler checks approximately every two seconds while waiting for input. The five-minute limit applies to input only. Spacing, budget and away still apply.
- Notifications must be at least ten minutes apart. A notify break waits while a water reminder is open and during the ten minutes before a planned water notification. A notify break requires fewer than two notifications in the preceding hour, including water and release notices. The engine reserves budget for upcoming water points. If a settings change enables a water notification within ten minutes of a break that already went out, the water notification waits until those ten minutes have elapsed. Quiet alerts and tests use neither spacing nor budget. A water reminder the user snoozed returns on time even if it is the third notification in that hour.
- Once a break is due, Wavy considers kinds within five minutes in the order movement, eyes and stretching. Movement restarts the movement and stretching clocks. If eyes is also due within five minutes, the movement line includes looking far away and restarts all three clocks. Eyes and stretching only restart their own clocks. A quiet movement break never covers a kind set to Notify.
- `Done` closes the notice. `Snooze` schedules that kind once using the configured snooze time. The returned notice offers only `Done`. Native break notices expire after two minutes and are dismissed sooner when paused, asleep, away or switched off.
- Two unanswered break notifications trigger a shared cooldown across all kinds. Wavy sends at most one break notification every two hours until the next local day or until the user answers an active break with Done or Snooze. Only accepted notifications that expire unanswered count. Away, pause and disabling a kind can close a break without changing the counter. Quiet breaks and water keep their normal schedules. When the cooldown ends, Wavy applies the usual priority and combining rules to deliver one break. For a Notify break, the snapshot reports the earliest time allowed by the cooldown. Input and water gates can still delay delivery. Breaks add no history rows, counters, streaks or changes to water tone.

The snapshot exposes `nextBreak` and `openBreak`. The latter has an in-memory `break:<uuid>` id. Native body clicks open the widget. Water and break toasts on Windows have separate groups, and Wavy clears the banner and the Notification Center entry of either once it is answered or no longer applies. In code and stored settings, the stretching kind keeps its first name, `posture`. The messages use `break.<kind>.<soft|sharp>.<1..4>` and `break.moveEyes.<soft|sharp>.<1..4>`. The initial tone setting selects soft at levels 1–2 and sharp at levels 3–4, and the last message of each kind is excluded.

## Tone

Levels: 1 polite, 2 sarcastic, 3 aggressive, 4 morbid corporate. Each day starts at the chosen level, 3 by default.

- Ignored: +1, up to 4. Only the first four ignored per day count.
- Live entry of any drink: −1, down to 1.
- Past-dated entries and edits change nothing.

Example from 3: four ignored → 4. One entry → 3. A fifth ignored → stays 3. Next day → 3.

## Copy rules

1. Say there is no entry. Never say the person did not drink.
2. Never name an amount to drink, and never ask to catch up.
3. No invented statistics. No threat of transplant, catheter or certain illness.
4. No insults aimed at groups.
5. Errors, health, backup and deletion use neutral text at every level.
6. Lines that mention an earlier reminder have a key ending in `.missed` and are used only when one was ignored that day.
7. No personal volume or health detail. Notifications can appear on a lock screen.
8. Avoid the last three messages shown. Store the message id, never the text.

The product owner approved the lines `notice.2.1.missed`, `notice.3.1` and `notice.4.1.missed` as exceptions to the copy rules.

### Catalogue

The lines live in [`locales/en/messages.json`](../locales/en/messages.json) and [`locales/pt-BR/messages.json`](../locales/pt-BR/messages.json): eight per level and language. Keys ending in `.missed` need an ignored reminder that day. Each language is written on its own, with the same ids.

Widget lines, for water and breaks, have at most 22 characters (24 when the goal is met), so they fit beside the buttons.

## Platform behaviour

| | Windows | macOS | Linux |
|---|---|---|---|
| Buttons | Yes. Lost once the toast moves to the notification centre | Two buttons may collapse into "Options" | Only if the server declares support |
| Needs | Installed app (AppUserModelID) | `.app` bundle, permission, ad hoc signing (spike S1) | A running notification server |
| Can be silenced by the system | Yes | Yes | Yes |

"Impossible to ignore" therefore comes from persistence and voice. Wavy never fights Do Not Disturb. The log and snooze actions always exist in the widget and menu, so no feature depends on notification buttons.
