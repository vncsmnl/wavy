# Scheduler and notification engine

Status: approved on 2026-12-30.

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
- The interval never shrinks because the user is behind.
- A sleep window crossing midnight is supported. Goals and totals still use the local calendar day.
- Grid points in a clock-change gap are skipped. Wake and sleep times in a gap move to the first existing minute. If the entire waking window falls in the gap, there is no wake time for that window. A repeated local time uses its first occurrence for wake, sleep and grid points.

## The loop

One `std::thread` owns the schedule. It waits on a channel for at most 30 s and recomputes from the wall clock and the database.

```text
now = UTC wall clock; reset the jiff time zone cache
if the clock jumped, the zone changed or the day changed → recompute
if due and late by more than 60 s → drop it as missed, plan the next future point
if due and every gate passes → reserve row, commit, show, store result
wait min(time to next event, 30 s) or until a command wakes it
```

Sleeping until the due time would be wrong: `Instant` stops during suspend on Linux and macOS but not on Windows. Only one next reminder is ever stored, so nothing can pile up.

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
          │            ├─ snoozed     returns once, 10 min later
          │            ├─ ignored     10 min passed with neither
          │            └─ cancelled   pause, goal met, sleep, setting change
          ├─ failed    system refused it
          └─ unknown   crash or restart in between
```

"Ignored" means **no entry was recorded**. It never means the person did not drink, and the interface says "no entry". Closing the notification is not used, because systems report it unreliably. Failed, unknown, missed and test reminders never count as ignored. If the computer suspends while a reminder is open, it is cancelled.

- **Snooze** replaces the open reminder with one return. It is dropped if it would fall in sleep time. It cannot chain: the returned reminder has no snooze button. A snooze from the widget with no open reminder delays the next point by the same time.
- **Pause** lasts 1 h, 2 h, until the next wake time, or until resumed. It survives restarts.
- **Test** ignores tone changes and history counts, and has its own 3 s limit. It is allowed at any hour because the user asked for it. Nothing else skips the gates.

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
6. Lines that mention an earlier reminder are tagged `afterMissed` and used only when one was ignored that day.
7. No personal volume or health detail. Notifications can appear on a lock screen.
8. Avoid the last three messages shown. Store the message id, never the text.

The product owner approved the lines `notice.2.1.missed`, `notice.3.1` and `notice.4.1.missed` as exceptions to the copy rules.

### Catalogue

The lines live in [`locales/en/messages.json`](../locales/en/messages.json) and [`locales/pt-BR/messages.json`](../locales/pt-BR/messages.json): eight per level and language. Keys ending in `.missed` need an ignored reminder that day. Each language is written on its own, with the same ids.

Widget lines have at most 22 characters (24 when the goal is met), so they fit beside the buttons.

## Platform behaviour

| | Windows | macOS | Linux |
|---|---|---|---|
| Buttons | Yes. Lost once the toast moves to the notification centre | Two buttons may collapse into "Options" | Only if the server declares support |
| Needs | Installed app (AppUserModelID) | `.app` bundle, permission, ad hoc signing (spike S1) | A running notification server |
| Can be silenced by the system | Yes | Yes | Yes |

"Impossible to ignore" therefore comes from persistence and voice. Wavy never fights Do Not Disturb. The log and snooze actions always exist in the widget and menu, so no feature depends on notification buttons.
