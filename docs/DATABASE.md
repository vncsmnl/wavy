# Database

Status: approved on 2026-12-30. SQLite through `rusqlite` 0.43 (`bundled`, `backup`) and `rusqlite_migration` 2.9.

## Principles

- The database is the only source of truth. Widget, menu and notifications are views of it.
- Instants are UTC milliseconds. Each entry also keeps its IANA zone, offset and local day, so travelling never moves an old entry to another day.
- Daily summaries are queries, not a table.
- Volumes are integers in ml. Ids are UUID text.
- Enum columns, ranges and most booleans have `CHECK` constraints. `breaks`, `weekend` and `check_updates` do not: Rust validates them. `foreign_keys` is on for every connection.

## Tables

`?` = nullable.

| Table | Columns |
|---|---|
| `profile` (one row) | `id=1`, `age?`, `sex?` m/f, `weight_g?`, `height_mm?`, `activity` low/moderate/high/unknown, `heat` moderate/hot/cold/unknown, `screening?` yes/no/unsure (null = not asked yet), `professional_ml?`, `reviewed_ms` |
| `preferences` (one row) | `id=1`, `wake_min`, `sleep_min`, `weekend?` JSON (null = same as weekdays), `quick_ml`, `snooze_min` 10–30, `initial_level` 1–4, `sound`, `language` system/pt-BR/en, `theme` system/light/dark, `breaks?` JSON (null = all off), `water_alert` off/quiet/notify, `break_sound`, `paused_until_ms?`, `paused_forever`, `onboarded`, `check_updates` |
| `updates` (one local row) | `checked_ms?`, `available?`, `notified?`. Erase all resets these. They never enter JSON exports |
| `goal` | `id`, `effective_day`, `method` manual/efsa2010-v1/off, `pure_ml?`, `total_ml?`, `food_ml?`, `drinks_ml?`, `created_ms` |
| `entry` | `id`, `kind` water/other, `label?`, `ml` > 0, `occurred_ms`, `zone`, `offset_min`, `day`, `live`, `created_ms`, `updated_ms` |
| `notice` | `id`, `slot` unique, `kind` normal/snooze/test, `goal_id?` → goal, `day`, `level`, `message_id`, `status` reserved/accepted/failed/unknown, `response?` logged/snoozed/ignored/cancelled, `attempted_ms`, `deadline_ms?`, `resolved_ms?` |
| `schedule` (one row) | `id=1`, `due_ms?`, `due_kind`, `day`, `level`, `ignored` 0–4 |

Indexes: `entry(day)`, `entry(occurred_ms)`, `notice(day)`, `notice(attempted_ms)`, `goal(effective_day, created_ms)`, and a partial one that finds the open reminder.

Constraints between columns:

- `goal`: `method = 'off'` exactly when `pure_ml` is null; `efsa2010-v1` needs total, food and drinks.
- `profile` starts with `activity = moderate`, `heat = unknown` and `screening` null.
- `preferences`: `wake_min ≠ sleep_min`.
- `entry.id` is created by the caller. Repeating an insert with the same id does nothing, which makes double clicks and retries safe.

`rusqlite_migration` records the version in `user_version`, which covers the brief's `SchemaMigrations`. Whether autostart is on is read from the system, not stored.

| Brief | Here |
|---|---|
| UserProfile, UserPreferences | `profile`, `preferences` |
| HydrationGoal, ConsumptionEntry | `goal`, `entry` |
| NotificationSchedule, NotificationHistory | `schedule`, `notice` |
| DailySummary | Query over `entry` and `goal` |
| SchemaMigrations | `user_version` |

## Rules

- Goal for a day: the latest row with `effective_day` ≤ that day. A new goal applies to the whole current day.
- A day counts as met when pure water ≥ its goal. Days with no goal do not count and do not break a streak. Neither do Saturdays and Sundays below the goal with weekend reminders off, by the setting in force now. Today breaks a streak only after it ends.
- The weekly average uses the last seven finished days since tracking started, with days without entries as 0 ml **logged**.
- Editing or deleting an entry changes history and streaks. A past day can receive new entries, up to 366 days back. An entry with a past time is not live: it never changes the tone, and it closes an open reminder only when it completes today's goal. Entries in the future are rejected.

## Durability

`journal_mode=WAL`, `synchronous=FULL`, `busy_timeout=5000`. Few writes happen, so safety costs little. The file sits in the local (not roaming) app data folder, mode `0700` on Unix.

## Migrations

Numbered SQL files, embedded, forward only, each in one transaction. Wavy backs up before migrating. A database newer than the app opens nothing and changes nothing: it shows a clear message. Tests migrate a database from each released schema: 1 (0.1.0), 2 (0.2.0) and 3 (0.3.0 and 0.4.0).

## Backup, export and import

- **Local backup:** goes to `backups/` beside the database, on request, before a migration and before an import. It uses the SQLite backup API to a temporary file, `integrity_check`, then rename. Never copy only the `.db`, because recent data may be in `-wal`.
- **JSON:** complete, readable, versioned. Export retries without indentation above the 50 MiB import limit. If the compact file still exceeds the limit, the destination stays unchanged.

```json
{"format":"wavy","schemaVersion":4,"exportedAt":"2026-12-30T12:00:00Z",
 "profile":null,"preferences":null,"goals":[],"entries":[],"notices":[]}
```

- **CSV:** entries only. `id,day,occurred_at,zone,kind,label,ml`, UTF-8, ISO 8601, cells that start with `=`, `+`, `-`, `@`, a tab or a carriage return escaped.
- **Import** replaces, it does not merge. Validate size, version, ranges and references first, show a count, confirm, back up the current data, then write in one transaction. Reminders come back paused. A failure leaves the old data untouched.
- Older schema versions are upgraded in memory with tests. Newer ones are refused.
- Migration 005 enables daily checks by default. Schema 4 also requires `checkUpdates` when preferences are present. Earlier schemas default to on.
- Schema 4 adds `weekend` to the preferences, and requires it when they are present. Older files import with the same hours every day. Migration 004 adds the column, and nothing changes for existing users.
- Schema 3 adds break settings, a separate break sound setting and the water alert mode. They are required when preferences are present. Schema 1 and 2 restore with all breaks off, break sound off and water notifications on. Migration 003 adds these settings to the preferences row. Break clocks, notices and backoff are kept in memory.
- Schema 2 added `theme` to the preferences, and requires it when they are present. A schema 1 file imports with `system`.

## Deleting everything

Asks for confirmation, holds the engine lock so no reminder runs, closes the connection, removes the database, `-wal`, `-shm`, the rotated log and Wavy's own backups, starts an empty database, empties the current log, and turns off autostart. Files the user exported stay where they are, even inside `backups/`, and the dialog says so. This is not forensic erasure.

## Encryption

v1 is **not encrypted**. Anyone who can read the user's files can read the database. Settings says so and suggests BitLocker, FileVault or LUKS.

SQLCipher was considered. It needs a key vault on each system, Secret Service may not exist on Linux, losing the key loses the data, and it does not stop programs running as the same user. The decision for v1 stands. If encryption is adopted, never fall back silently to plain text or to an empty database.
