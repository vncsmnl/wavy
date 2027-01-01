//! SQLite access. The only module that contains SQL.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use jiff::Timestamp;
use jiff::civil::Date;
use rusqlite::backup::Backup;
use rusqlite::types::Type;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Params, Row, Transaction, TransactionBehavior,
    named_params, params,
};
use rusqlite_migration::{M, Migrations};
use serde::de::DeserializeOwned;
use wavy_core::{
    Entry, ErrorCode, Goal, Kind, Ms, Notice, NoticeKind, NoticeResponse, NoticeStatus,
    Preferences, Profile,
};

use crate::Result;

pub const MIGRATIONS: &[M<'static>] = &[
    M::up(include_str!("../migrations/001_initial.sql")),
    M::up(include_str!("../migrations/002_theme.sql")),
    M::up(include_str!("../migrations/003_breaks.sql")),
    M::up(include_str!("../migrations/004_weekend.sql")),
    M::up(include_str!("../migrations/005_updates.sql")),
];

/// Pause and onboarding live beside the preferences the user edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flags {
    pub paused_until_ms: Option<Ms>,
    pub paused_forever: bool,
    pub onboarded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    pub due_ms: Option<Ms>,
    pub due_kind: NoticeKind,
    pub day: Date,
    pub level: u8,
    pub ignored: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EntryRow {
    pub entry: Entry,
    pub offset_min: i32,
    pub live: bool,
    pub created_ms: Ms,
    pub updated_ms: Ms,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NoticeRow {
    pub notice: Notice,
    /// The planned instant, or `test:<id>`. Unique, so one instant never gives two reminders.
    pub slot: String,
    pub goal_id: Option<String>,
    pub day: Date,
    pub deadline_ms: Option<Ms>,
}

/// Every stored row. What a JSON export carries.
#[derive(Debug, Clone, PartialEq)]
pub struct Everything {
    pub profile: Profile,
    pub reviewed_ms: Ms,
    pub preferences: Preferences,
    pub flags: Flags,
    pub goals: Vec<Goal>,
    pub entries: Vec<EntryRow>,
    pub notices: Vec<NoticeRow>,
}

pub struct DaySum {
    pub day: Date,
    pub kind: Kind,
    pub ml: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Updates {
    pub checked_ms: Option<Ms>,
    pub available: Option<String>,
    pub notified: Option<String>,
}

/// Logs the technical code only. SQLite messages can quote values.
#[allow(clippy::needless_pass_by_value)] // Lets callers write `map_err(sql)`.
fn sql(error: rusqlite::Error) -> ErrorCode {
    tracing::error!(code = ?error.sqlite_error_code(), "storage");
    ErrorCode::Storage
}

// ---------------------------------------------------------------- files

/// Opens or creates the database and brings it to the newest schema.
pub fn open(path: &Path, backups: &Path, migrations: &'static [M<'static>]) -> Result<Connection> {
    // Read first through a read-only connection: even setting a pragma can rewrite a newer file.
    let found = if path.exists() { version(path)? } else { 0 };
    if found > migrations.len() {
        return Err(ErrorCode::NewerSchema);
    }
    let mut conn = Connection::open(path).map_err(sql)?;
    conn.execute_batch(
        "PRAGMA busy_timeout = 5000; PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;",
    )
    .map_err(sql)?;
    if found > 0 && found < migrations.len() {
        backup(&conn, backups)?;
    }
    Migrations::from_slice(migrations)
        .to_latest(&mut conn)
        .map_err(|_| {
            tracing::error!("migration");
            ErrorCode::Storage
        })?;
    Ok(conn)
}

/// Gives the connection back when it could not be closed.
pub fn close(conn: Connection) -> std::result::Result<(), Connection> {
    conn.close().map_err(|(conn, error)| {
        sql(error);
        conn
    })
}

/// Takes the write lock at once, so nothing can fail later for having only read.
pub fn begin(conn: &mut Connection) -> Result<Transaction<'_>> {
    conn.transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql)
}

pub fn commit(transaction: Transaction) -> Result<()> {
    transaction.commit().map_err(sql)
}

/// The schema version, read without leaving a trace.
fn version(path: &Path) -> Result<usize> {
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    let version = if Path::new(&wal).exists() {
        // The newest version may still be in the log, so SQLite has to read it.
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
        Connection::open_with_flags(path, flags)
            .and_then(|conn| conn.query_row("PRAGMA user_version", [], |row| row.get(0)))
            .map_err(sql)?
    } else {
        // Even a read-only connection would create side files here.
        header_version(path)?
    };
    usize::try_from(version).map_err(|_| ErrorCode::Storage)
}

/// `user_version` from the file header: https://www.sqlite.org/fileformat.html#user_version_number
fn header_version(path: &Path) -> Result<i32> {
    let mut header = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(64).read_to_end(&mut header))
        .map_err(|error| crate::backup::io(&error))?;
    match header.as_slice() {
        // Created but never written: a new database.
        [] => Ok(0),
        [magic @ .., a, b, c, d]
            if header.len() == 64 && magic.starts_with(b"SQLite format 3\0") =>
        {
            Ok(i32::from_be_bytes([*a, *b, *c, *d]))
        }
        _ => Err(ErrorCode::Storage),
    }
}

/// Writes a checked, single-file copy into `folder`.
pub fn backup(conn: &Connection, folder: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(folder).map_err(|error| crate::backup::io(&error))?;
    let name = format!(
        "{}{}-{}.db",
        crate::backup::BACKUP_PREFIX,
        Timestamp::now().strftime("%Y%m%d-%H%M%S"),
        uuid::Uuid::new_v4()
    );
    let target = folder.join(&name);
    let temporary = folder.join(format!("{name}.tmp"));
    let result = copy(conn, &temporary).and_then(|()| {
        std::fs::rename(&temporary, &target).map_err(|error| crate::backup::io(&error))
    });
    if result.is_err() {
        // Best effort: the original error matters more than a leftover file.
        let _ = std::fs::remove_file(&temporary);
    }
    result.map(|()| target)
}

fn copy(conn: &Connection, path: &Path) -> Result<()> {
    let mut to = Connection::open(path).map_err(sql)?;
    Backup::new(conn, &mut to)
        .and_then(|run| run.run_to_completion(256, std::time::Duration::ZERO, None))
        .map_err(sql)?;
    // Leaves WAL mode, so the copy is complete without side files.
    to.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))
        .map_err(sql)?;
    let check: String = to
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(sql)?;
    // Windows cannot rename a file that is still open.
    to.close().map_err(|(_, error)| sql(error))?;
    if check == "ok" {
        Ok(())
    } else {
        Err(ErrorCode::Storage)
    }
}

// ---------------------------------------------------------------- rows

fn parse<T: FromStr>(row: &Row, column: &str) -> rusqlite::Result<T> {
    row.get::<_, String>(column)?
        .parse()
        .map_err(|_| bad_text())
}

fn parse_opt<T: FromStr>(row: &Row, column: &str) -> rusqlite::Result<Option<T>> {
    row.get::<_, Option<String>>(column)?
        .map(|text| text.parse().map_err(|_| bad_text()))
        .transpose()
}

/// A column added later is null until the user changes it.
fn json_or_default<T: DeserializeOwned + Default>(row: &Row, column: &str) -> rusqlite::Result<T> {
    row.get::<_, Option<String>>(column)?
        .map_or_else(|| Ok(T::default()), |json| serde_json::from_str(&json))
        .map_err(|_| bad_text())
}

fn bad_text() -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(ErrorCode::Storage))
}

fn all<T>(
    conn: &Connection,
    query: &str,
    params: impl Params,
    read: fn(&Row) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut statement = conn.prepare_cached(query).map_err(sql)?;
    let rows = statement.query_map(params, read).map_err(sql)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql)
}

fn first<T>(
    conn: &Connection,
    query: &str,
    params: impl Params,
    read: fn(&Row) -> rusqlite::Result<T>,
) -> Result<Option<T>> {
    let mut statement = conn.prepare_cached(query).map_err(sql)?;
    statement.query_row(params, read).optional().map_err(sql)
}

fn run(conn: &Connection, query: &str, params: impl Params) -> Result<usize> {
    let mut statement = conn.prepare_cached(query).map_err(sql)?;
    statement.execute(params).map_err(sql)
}

fn read_goal(row: &Row) -> rusqlite::Result<Goal> {
    Ok(Goal {
        id: row.get("id")?,
        effective_day: parse(row, "effective_day")?,
        method: parse(row, "method")?,
        pure_ml: row.get("pure_ml")?,
        total_ml: row.get("total_ml")?,
        food_ml: row.get("food_ml")?,
        drinks_ml: row.get("drinks_ml")?,
        created_ms: row.get("created_ms")?,
    })
}

fn read_entry(row: &Row) -> rusqlite::Result<EntryRow> {
    Ok(EntryRow {
        entry: Entry {
            id: row.get("id")?,
            kind: parse(row, "kind")?,
            label: row.get("label")?,
            ml: row.get("ml")?,
            occurred_ms: row.get("occurred_ms")?,
            zone: row.get("zone")?,
            day: parse(row, "day")?,
        },
        offset_min: row.get("offset_min")?,
        live: row.get("live")?,
        created_ms: row.get("created_ms")?,
        updated_ms: row.get("updated_ms")?,
    })
}

fn read_notice(row: &Row) -> rusqlite::Result<NoticeRow> {
    Ok(NoticeRow {
        notice: Notice {
            id: row.get("id")?,
            kind: parse(row, "kind")?,
            attempted_ms: row.get("attempted_ms")?,
            level: row.get("level")?,
            message_id: row.get("message_id")?,
            status: parse(row, "status")?,
            response: parse_opt(row, "response")?,
            resolved_ms: row.get("resolved_ms")?,
        },
        slot: row.get("slot")?,
        goal_id: row.get("goal_id")?,
        day: parse(row, "day")?,
        deadline_ms: row.get("deadline_ms")?,
    })
}

// ---------------------------------------------------------------- profile and preferences

pub fn profile(conn: &Connection) -> Result<(Profile, Ms)> {
    conn.query_row("SELECT * FROM profile", [], |row| {
        let profile = Profile {
            age: row.get("age")?,
            sex: parse_opt(row, "sex")?,
            weight_g: row.get("weight_g")?,
            height_mm: row.get("height_mm")?,
            activity: parse(row, "activity")?,
            heat: parse(row, "heat")?,
            screening: parse_opt(row, "screening")?,
            professional_ml: row.get("professional_ml")?,
        };
        Ok((profile, row.get("reviewed_ms")?))
    })
    .map_err(sql)
}

pub fn save_profile(conn: &Connection, profile: &Profile, reviewed_ms: Ms) -> Result<()> {
    run(
        conn,
        "UPDATE profile SET age = ?1, sex = ?2, weight_g = ?3, height_mm = ?4, activity = ?5,
         heat = ?6, screening = ?7, professional_ml = ?8, reviewed_ms = ?9",
        params![
            profile.age,
            profile.sex.map(|value| value.as_str()),
            profile.weight_g,
            profile.height_mm,
            profile.activity.as_str(),
            profile.heat.as_str(),
            profile.screening.map(|value| value.as_str()),
            profile.professional_ml,
            reviewed_ms,
        ],
    )
    .map(drop)
}

pub fn preferences(conn: &Connection) -> Result<(Preferences, Flags)> {
    conn.query_row("SELECT * FROM preferences", [], |row| {
        let preferences = Preferences {
            wake_min: row.get("wake_min")?,
            sleep_min: row.get("sleep_min")?,
            quick_ml: row.get("quick_ml")?,
            snooze_min: row.get("snooze_min")?,
            initial_level: row.get("initial_level")?,
            sound: row.get("sound")?,
            language: parse(row, "language")?,
            theme: parse(row, "theme")?,
            water_alert: parse(row, "water_alert")?,
            break_sound: row.get("break_sound")?,
            breaks: json_or_default(row, "breaks")?,
            check_updates: row.get("check_updates")?,
            weekend: json_or_default(row, "weekend")?,
        };
        let flags = Flags {
            paused_until_ms: row.get("paused_until_ms")?,
            paused_forever: row.get("paused_forever")?,
            onboarded: row.get("onboarded")?,
        };
        Ok((preferences, flags))
    })
    .map_err(sql)
}

pub fn save_preferences(conn: &Connection, preferences: &Preferences) -> Result<()> {
    run(
        conn,
        "UPDATE preferences SET wake_min = ?1, sleep_min = ?2, quick_ml = ?3, snooze_min = ?4,
         initial_level = ?5, sound = ?6, language = ?7, theme = ?8, breaks = ?9, water_alert = ?10, break_sound = ?11,
         weekend = ?12, check_updates = ?13",
        params![
            preferences.wake_min,
            preferences.sleep_min,
            preferences.quick_ml,
            preferences.snooze_min,
            preferences.initial_level,
            preferences.sound,
            preferences.language.as_str(),
            preferences.theme.as_str(),
            serde_json::to_string(&preferences.breaks).map_err(|_| ErrorCode::Internal)?,
            preferences.water_alert.as_str(),
            preferences.break_sound,
            serde_json::to_string(&preferences.weekend).map_err(|_| ErrorCode::Internal)?,
            preferences.check_updates,
        ],
    )
    .map(drop)
}

pub fn save_flags(conn: &Connection, flags: Flags) -> Result<()> {
    run(
        conn,
        "UPDATE preferences SET paused_until_ms = ?1, paused_forever = ?2, onboarded = ?3",
        params![flags.paused_until_ms, flags.paused_forever, flags.onboarded],
    )
    .map(drop)
}

// ---------------------------------------------------------------- goals

/// The goal in force on `day`: the latest one that started on or before it.
pub fn goal_for(conn: &Connection, day: Date) -> Result<Option<Goal>> {
    first(
        conn,
        "SELECT * FROM goal WHERE effective_day <= ?1
         ORDER BY effective_day DESC, created_ms DESC, rowid DESC LIMIT 1",
        [day.to_string()],
        read_goal,
    )
}

/// Oldest first; the last one that applies to a day wins.
pub fn goals(conn: &Connection) -> Result<Vec<Goal>> {
    all(
        conn,
        "SELECT * FROM goal ORDER BY effective_day, created_ms, rowid",
        [],
        read_goal,
    )
}

pub fn insert_goal(conn: &Connection, goal: &Goal) -> Result<()> {
    run(
        conn,
        "INSERT INTO goal (id, effective_day, method, pure_ml, total_ml, food_ml, drinks_ml, created_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            goal.id,
            goal.effective_day.to_string(),
            goal.method.as_str(),
            goal.pure_ml,
            goal.total_ml,
            goal.food_ml,
            goal.drinks_ml,
            goal.created_ms,
        ],
    )
    .map(drop)
}

/// Moves the goals that start after `day` to that day.
pub fn bring_goals_forward(conn: &Connection, day: Date) -> Result<()> {
    run(
        conn,
        "UPDATE goal SET effective_day = ?1 WHERE effective_day > ?1",
        [day.to_string()],
    )
    .map(drop)
}

// ---------------------------------------------------------------- entries

/// Returns false when the id already exists.
pub fn insert_entry(conn: &Connection, row: &EntryRow) -> Result<bool> {
    let entry = &row.entry;
    run(
        conn,
        "INSERT INTO entry (id, kind, label, ml, occurred_ms, zone, offset_min, day, live, created_ms, updated_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) ON CONFLICT (id) DO NOTHING",
        params![
            entry.id,
            entry.kind.as_str(),
            entry.label,
            entry.ml,
            entry.occurred_ms,
            entry.zone,
            row.offset_min,
            entry.day.to_string(),
            row.live,
            row.created_ms,
            row.updated_ms,
        ],
    )
    .map(|changed| changed == 1)
}

pub fn update_entry(conn: &Connection, row: &EntryRow) -> Result<()> {
    let entry = &row.entry;
    run(
        conn,
        "UPDATE entry SET kind = ?2, label = ?3, ml = ?4, occurred_ms = ?5, zone = ?6,
         offset_min = ?7, day = ?8, updated_ms = ?9 WHERE id = ?1",
        params![
            entry.id,
            entry.kind.as_str(),
            entry.label,
            entry.ml,
            entry.occurred_ms,
            entry.zone,
            row.offset_min,
            entry.day.to_string(),
            row.updated_ms,
        ],
    )
    .map(drop)
}

pub fn delete_entry(conn: &Connection, id: &str) -> Result<bool> {
    run(conn, "DELETE FROM entry WHERE id = ?1", [id]).map(|changed| changed == 1)
}

pub fn entry(conn: &Connection, id: &str) -> Result<Option<EntryRow>> {
    first(conn, "SELECT * FROM entry WHERE id = ?1", [id], read_entry)
}

/// Newest first, both days included.
pub fn entries_between(conn: &Connection, from: Date, to: Date) -> Result<Vec<Entry>> {
    let rows = all(
        conn,
        "SELECT * FROM entry WHERE day BETWEEN ?1 AND ?2 ORDER BY occurred_ms DESC, rowid DESC",
        [from.to_string(), to.to_string()],
        read_entry,
    )?;
    Ok(rows.into_iter().map(|row| row.entry).collect())
}

/// Oldest first.
pub fn entries(conn: &Connection) -> Result<Vec<EntryRow>> {
    all(
        conn,
        "SELECT * FROM entry ORDER BY occurred_ms, rowid",
        [],
        read_entry,
    )
}

/// Totals per day and kind, oldest day first.
pub fn sums(conn: &Connection, from: Date, to: Date) -> Result<Vec<DaySum>> {
    all(
        conn,
        "SELECT day, kind, SUM(ml) AS ml FROM entry WHERE day BETWEEN ?1 AND ?2
         GROUP BY day, kind ORDER BY day",
        [from.to_string(), to.to_string()],
        |row| {
            Ok(DaySum {
                day: parse(row, "day")?,
                kind: parse(row, "kind")?,
                ml: saturate(row.get("ml")?),
            })
        },
    )
}

/// Everything logged in `(after, until]`, any drink.
pub fn volume_between(conn: &Connection, after: Ms, until: Ms) -> Result<u32> {
    conn.query_row(
        "SELECT COALESCE(SUM(ml), 0) FROM entry WHERE occurred_ms > ?1 AND occurred_ms <= ?2",
        [after, until],
        |row| row.get(0),
    )
    .map(saturate)
    .map_err(sql)
}

fn saturate(ml: i64) -> u32 {
    u32::try_from(ml).unwrap_or(u32::MAX)
}

pub fn last_live_entry(conn: &Connection, until: Ms) -> Result<Option<Ms>> {
    conn.query_row(
        "SELECT MAX(created_ms) FROM entry WHERE live = 1 AND created_ms <= ?1",
        [until],
        |row| row.get(0),
    )
    .map_err(sql)
}

/// The first day with an entry or a goal.
pub fn first_day(conn: &Connection) -> Result<Option<Date>> {
    conn.query_row(
        "SELECT MIN(day) AS day FROM (SELECT MIN(day) AS day FROM entry
         UNION ALL SELECT MIN(effective_day) FROM goal)",
        [],
        |row| parse_opt(row, "day"),
    )
    .map_err(sql)
}

// ---------------------------------------------------------------- notices

/// Returns false when this slot was already used.
pub fn insert_notice(conn: &Connection, row: &NoticeRow) -> Result<bool> {
    let notice = &row.notice;
    run(
        conn,
        "INSERT INTO notice (id, slot, kind, goal_id, day, level, message_id, status, response,
         attempted_ms, deadline_ms, resolved_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) ON CONFLICT (slot) DO NOTHING",
        params![
            notice.id,
            row.slot,
            notice.kind.as_str(),
            row.goal_id,
            row.day.to_string(),
            notice.level,
            notice.message_id,
            notice.status.as_str(),
            notice.response.map(|value| value.as_str()),
            notice.attempted_ms,
            row.deadline_ms,
            notice.resolved_ms,
        ],
    )
    .map(|changed| changed == 1)
}

pub fn notice(conn: &Connection, id: &str) -> Result<Option<NoticeRow>> {
    first(
        conn,
        "SELECT * FROM notice WHERE id = ?1",
        [id],
        read_notice,
    )
}

/// The condition is written as in the partial index `notice_open`, or SQLite would not use it.
pub const OPEN_NOTICE: &str = "SELECT * FROM notice WHERE kind <> 'test' AND response IS NULL
     AND status IN ('reserved', 'accepted') ORDER BY attempted_ms DESC LIMIT 1";

/// The reminder still waiting for an answer. A reserved one counts: it may be on screen already.
pub fn open_notice(conn: &Connection) -> Result<Option<NoticeRow>> {
    first(conn, OPEN_NOTICE, [], read_notice)
}

/// Settles every open reminder of an imported file at once.
pub fn cancel_all_open(conn: &Connection, at: Ms) -> Result<()> {
    run(
        conn,
        "UPDATE notice SET response = 'cancelled', resolved_ms = ?1
         WHERE kind <> 'test' AND response IS NULL AND status IN ('reserved', 'accepted')",
        [at],
    )
    .map(drop)
}

pub fn answer(conn: &Connection, id: &str, response: NoticeResponse, at: Ms) -> Result<()> {
    run(
        conn,
        "UPDATE notice SET response = ?2, resolved_ms = ?3 WHERE id = ?1 AND response IS NULL",
        params![id, response.as_str(), at],
    )
    .map(drop)
}

/// Stores what the system said. Only a reserved row can change.
pub fn finish(conn: &Connection, id: &str, status: NoticeStatus) -> Result<()> {
    run(
        conn,
        "UPDATE notice SET status = ?2 WHERE id = ?1 AND status = 'reserved'",
        [id, status.as_str()],
    )
    .map(drop)
}

/// Reminders interrupted by a crash or restart: nobody knows whether they were shown.
pub fn forget_reserved(conn: &Connection) -> Result<()> {
    run(
        conn,
        "UPDATE notice SET status = 'unknown' WHERE status = 'reserved'",
        [],
    )
    .map(drop)
}

/// When reminders were attempted in `(after, until]`, tests excluded.
pub fn attempts(conn: &Connection, after: Ms, until: Ms) -> Result<Vec<Ms>> {
    all(
        conn,
        "SELECT attempted_ms FROM notice
         WHERE kind <> 'test' AND attempted_ms > ?1 AND attempted_ms <= ?2",
        [after, until],
        |row| row.get(0),
    )
}

pub fn sent_water(conn: &Connection, after: Ms, until: Ms) -> Result<Vec<Ms>> {
    all(
        conn,
        "SELECT attempted_ms FROM notice
         WHERE kind <> 'test' AND status <> 'failed' AND attempted_ms > ?1 AND attempted_ms <= ?2",
        [after, until],
        |row| row.get(0),
    )
}

pub fn last_normal_slot(conn: &Connection, until: Ms) -> Result<Option<Timestamp>> {
    first(
        conn,
        "SELECT slot FROM notice WHERE kind = 'normal' AND attempted_ms <= ?1
         ORDER BY attempted_ms DESC LIMIT 1",
        [until],
        |row| parse(row, "slot"),
    )
}

/// Planned slot and real time of each reminder, tests excluded.
pub fn slots_and_attempts(conn: &Connection, after: Ms, until: Ms) -> Result<Vec<(Timestamp, Ms)>> {
    all(
        conn,
        "SELECT slot, attempted_ms FROM notice
         WHERE kind <> 'test' AND attempted_ms > ?1 AND attempted_ms <= ?2",
        [after, until],
        |row| Ok((parse(row, "slot")?, row.get("attempted_ms")?)),
    )
}

pub fn last_test(conn: &Connection, until: Ms) -> Result<Option<Ms>> {
    conn.query_row(
        "SELECT MAX(attempted_ms) FROM notice WHERE kind = 'test' AND attempted_ms <= ?1",
        [until],
        |row| row.get(0),
    )
    .map_err(sql)
}

pub fn recent_messages(conn: &Connection) -> Result<Vec<String>> {
    all(
        conn,
        "SELECT message_id FROM notice ORDER BY attempted_ms DESC, rowid DESC LIMIT 3",
        [],
        |row| row.get(0),
    )
}

/// Newest first, both days included.
pub fn notices_between(conn: &Connection, from: Date, to: Date) -> Result<Vec<Notice>> {
    let rows = all(
        conn,
        "SELECT * FROM notice WHERE day BETWEEN ?1 AND ?2 ORDER BY attempted_ms DESC, rowid DESC",
        [from.to_string(), to.to_string()],
        read_notice,
    )?;
    Ok(rows.into_iter().map(|row| row.notice).collect())
}

fn notices(conn: &Connection) -> Result<Vec<NoticeRow>> {
    all(
        conn,
        "SELECT * FROM notice ORDER BY attempted_ms, rowid",
        [],
        read_notice,
    )
}

// ---------------------------------------------------------------- schedule

pub fn schedule(conn: &Connection) -> Result<Schedule> {
    conn.query_row("SELECT * FROM schedule", [], |row| {
        Ok(Schedule {
            due_ms: row.get("due_ms")?,
            due_kind: parse(row, "due_kind")?,
            day: parse(row, "day")?,
            level: row.get("level")?,
            ignored: row.get("ignored")?,
        })
    })
    .map_err(sql)
}

pub fn save_schedule(conn: &Connection, schedule: &Schedule) -> Result<()> {
    run(
        conn,
        "UPDATE schedule SET due_ms = :due, due_kind = :kind, day = :day, level = :level,
         ignored = :ignored",
        named_params! {
            ":due": schedule.due_ms,
            ":kind": schedule.due_kind.as_str(),
            ":day": schedule.day.to_string(),
            ":level": schedule.level,
            ":ignored": schedule.ignored,
        },
    )
    .map(drop)
}

// ---------------------------------------------------------------- updates

pub fn updates(conn: &Connection) -> Result<Updates> {
    conn.query_row(
        "SELECT checked_ms, available, notified FROM updates",
        [],
        |row| {
            Ok(Updates {
                checked_ms: row.get("checked_ms")?,
                available: row.get("available")?,
                notified: row.get("notified")?,
            })
        },
    )
    .map_err(sql)
}

pub fn begin_update_check(conn: &Connection, now: Ms, manual: bool, cutoff: Ms) -> Result<bool> {
    run(
        conn,
        "UPDATE updates SET checked_ms = ?1
         WHERE ?2 OR checked_ms IS NULL OR checked_ms > ?1 OR checked_ms <= ?3",
        params![now, manual, cutoff],
    )
    .map(|changed| changed == 1)
}

/// Makes the check that started at `started` count as one made at `at`.
pub fn move_update_check(conn: &Connection, started: Ms, at: Ms) -> Result<()> {
    run(
        conn,
        "UPDATE updates SET checked_ms = ?1 WHERE checked_ms = ?2",
        [at, started],
    )
    .map(drop)
}

pub fn save_available_update(conn: &Connection, started: Ms, version: Option<&str>) -> Result<()> {
    run(
        conn,
        "UPDATE updates SET available = ?1 WHERE checked_ms = ?2",
        params![version, started],
    )
    .map(drop)
}

pub fn mark_update_notified(conn: &Connection, version: &str) -> Result<()> {
    run(conn, "UPDATE updates SET notified = ?1", [version]).map(drop)
}

pub fn revert_update_notified(
    conn: &Connection,
    version: &str,
    previous: Option<&str>,
) -> Result<bool> {
    run(
        conn,
        "UPDATE updates SET notified = ?1 WHERE notified = ?2",
        params![previous, version],
    )
    .map(|changed| changed == 1)
}

// ---------------------------------------------------------------- everything

pub fn read_all(conn: &Connection) -> Result<Everything> {
    let (profile, reviewed_ms) = profile(conn)?;
    let (preferences, flags) = preferences(conn)?;
    Ok(Everything {
        profile,
        reviewed_ms,
        preferences,
        flags,
        goals: goals(conn)?,
        entries: entries(conn)?,
        notices: notices(conn)?,
    })
}

/// Call inside a transaction: a failure half way must leave the old data.
pub fn replace_all(conn: &Connection, data: &Everything) -> Result<()> {
    for table in ["notice", "entry", "goal"] {
        run(conn, &format!("DELETE FROM {table}"), [])?;
    }
    save_profile(conn, &data.profile, data.reviewed_ms)?;
    save_preferences(conn, &data.preferences)?;
    save_flags(conn, data.flags)?;
    for goal in &data.goals {
        insert_goal(conn, goal)?;
    }
    for entry in &data.entries {
        if !insert_entry(conn, entry)? {
            return Err(ErrorCode::InvalidBackup);
        }
    }
    for notice in &data.notices {
        if !insert_notice(conn, notice)? {
            return Err(ErrorCode::InvalidBackup);
        }
    }
    Ok(())
}
