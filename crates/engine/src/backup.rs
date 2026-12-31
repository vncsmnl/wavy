//! Backup, export and import. See docs/DATABASE.md.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

use jiff::civil::Date;
use jiff::tz::Offset;
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use wavy_core::hydration::{
    MAX_GOAL_ML, resolve_goal, validate_preferences, validate_profile, validate_volume,
};
use wavy_core::{
    Activity, Alert, BreakPreferences, Entry, ErrorCode, Goal, Heat, Kind, Language, Method, Ms,
    Notice, NoticeKind, NoticeResponse, NoticeStatus, Preferences, Profile, Screening, Sex, Theme,
    Weekend,
};

use crate::Result;
use crate::operations::{clean_label, goal_input, valid_id};
use crate::storage::{EntryRow, Everything, Flags, NoticeRow};

pub const BACKUP_PREFIX: &str = "wavy-";
const FORMAT: &str = "wavy";
const SCHEMA_VERSION: u32 = 4;
pub const MAX_IMPORT_BYTES: u64 = 50 * 1024 * 1024;
/// Another computer's clock may be a little ahead of this one.
const FUTURE_TOLERANCE_MS: Ms = 24 * 60 * 60 * 1000;

/// Keeps only what the interface can explain. Never the path.
pub fn io(error: &std::io::Error) -> ErrorCode {
    tracing::error!(kind = ?error.kind(), "file");
    match error.kind() {
        std::io::ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
        _ => ErrorCode::Storage,
    }
}

// The file format. Kept apart from the core types: it must be strict and must not change by accident.

/// Read before the rest, so a file from a newer Wavy is not reported as damaged.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Header {
    format: String,
    schema_version: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Envelope {
    format: String,
    schema_version: u32,
    exported_at: Timestamp,
    profile: Option<ProfileFile>,
    preferences: Option<PreferencesFile>,
    goals: Vec<GoalFile>,
    entries: Vec<EntryFile>,
    notices: Vec<NoticeFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileFile {
    age: Option<u32>,
    sex: Option<Sex>,
    weight_g: Option<u32>,
    height_mm: Option<u32>,
    activity: Activity,
    heat: Heat,
    screening: Option<Screening>,
    professional_ml: Option<u32>,
    reviewed_ms: Ms,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PreferencesFile {
    wake_min: u32,
    sleep_min: u32,
    quick_ml: u32,
    snooze_min: u32,
    initial_level: u8,
    sound: bool,
    language: Language,
    /// Since schema 2.
    theme: Option<Theme>,
    breaks: Option<BreakPreferences>,
    water_alert: Option<Alert>,
    break_sound: Option<bool>,
    /// Since schema 4.
    weekend: Option<Weekend>,
    check_updates: Option<bool>,
    paused_until_ms: Option<Ms>,
    paused_forever: bool,
    onboarded: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GoalFile {
    id: String,
    effective_day: Date,
    method: Method,
    pure_ml: Option<u32>,
    total_ml: Option<u32>,
    food_ml: Option<u32>,
    drinks_ml: Option<u32>,
    created_ms: Ms,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EntryFile {
    id: String,
    kind: Kind,
    label: Option<String>,
    ml: u32,
    occurred_ms: Ms,
    zone: String,
    offset_min: i32,
    day: Date,
    live: bool,
    created_ms: Ms,
    updated_ms: Ms,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NoticeFile {
    id: String,
    slot: String,
    kind: NoticeKind,
    goal_id: Option<String>,
    day: Date,
    level: u8,
    message_id: String,
    status: NoticeStatus,
    response: Option<NoticeResponse>,
    attempted_ms: Ms,
    deadline_ms: Option<Ms>,
    resolved_ms: Option<Ms>,
}

impl Envelope {
    fn new(data: Everything, now: Timestamp) -> Self {
        let Everything {
            profile,
            reviewed_ms,
            preferences,
            flags,
            goals,
            entries,
            notices,
        } = data;
        Self {
            format: FORMAT.to_owned(),
            schema_version: SCHEMA_VERSION,
            exported_at: now,
            profile: Some(ProfileFile {
                age: profile.age,
                sex: profile.sex,
                weight_g: profile.weight_g,
                height_mm: profile.height_mm,
                activity: profile.activity,
                heat: profile.heat,
                screening: profile.screening,
                professional_ml: profile.professional_ml,
                reviewed_ms,
            }),
            preferences: Some(PreferencesFile {
                wake_min: preferences.wake_min,
                sleep_min: preferences.sleep_min,
                quick_ml: preferences.quick_ml,
                snooze_min: preferences.snooze_min,
                initial_level: preferences.initial_level,
                sound: preferences.sound,
                language: preferences.language,
                theme: Some(preferences.theme),
                breaks: Some(preferences.breaks),
                water_alert: Some(preferences.water_alert),
                break_sound: Some(preferences.break_sound),
                weekend: Some(preferences.weekend),
                check_updates: Some(preferences.check_updates),
                paused_until_ms: flags.paused_until_ms,
                paused_forever: flags.paused_forever,
                onboarded: flags.onboarded,
            }),
            goals: goals
                .into_iter()
                .map(|goal| GoalFile {
                    id: goal.id,
                    effective_day: goal.effective_day,
                    method: goal.method,
                    pure_ml: goal.pure_ml,
                    total_ml: goal.total_ml,
                    food_ml: goal.food_ml,
                    drinks_ml: goal.drinks_ml,
                    created_ms: goal.created_ms,
                })
                .collect(),
            entries: entries
                .into_iter()
                .map(|row| EntryFile {
                    id: row.entry.id,
                    kind: row.entry.kind,
                    label: row.entry.label,
                    ml: row.entry.ml,
                    occurred_ms: row.entry.occurred_ms,
                    zone: row.entry.zone,
                    offset_min: row.offset_min,
                    day: row.entry.day,
                    live: row.live,
                    created_ms: row.created_ms,
                    updated_ms: row.updated_ms,
                })
                .collect(),
            notices: notices
                .into_iter()
                .map(|row| NoticeFile {
                    id: row.notice.id,
                    slot: row.slot,
                    kind: row.notice.kind,
                    goal_id: row.goal_id,
                    day: row.day,
                    level: row.notice.level,
                    message_id: row.notice.message_id,
                    status: row.notice.status,
                    response: row.notice.response,
                    attempted_ms: row.notice.attempted_ms,
                    deadline_ms: row.deadline_ms,
                    resolved_ms: row.notice.resolved_ms,
                })
                .collect(),
        }
    }

    fn into_data(self) -> Everything {
        let (profile, reviewed_ms) = self.profile.map_or((Profile::default(), 0), |file| {
            let profile = Profile {
                age: file.age,
                sex: file.sex,
                weight_g: file.weight_g,
                height_mm: file.height_mm,
                activity: file.activity,
                heat: file.heat,
                screening: file.screening,
                professional_ml: file.professional_ml,
            };
            (profile, file.reviewed_ms)
        });
        let nothing = Flags {
            paused_until_ms: None,
            paused_forever: false,
            onboarded: false,
        };
        let (preferences, flags) =
            self.preferences
                .map_or((Preferences::default(), nothing), |file| {
                    let preferences = Preferences {
                        wake_min: file.wake_min,
                        sleep_min: file.sleep_min,
                        quick_ml: file.quick_ml,
                        snooze_min: file.snooze_min,
                        initial_level: file.initial_level,
                        sound: file.sound,
                        language: file.language,
                        theme: file.theme.unwrap_or(Theme::System),
                        breaks: file.breaks.unwrap_or_default(),
                        water_alert: file.water_alert.unwrap_or(Alert::Notify),
                        break_sound: file.break_sound.unwrap_or_default(),
                        check_updates: file.check_updates.unwrap_or(true),
                        weekend: file.weekend.unwrap_or_default(),
                    };
                    let flags = Flags {
                        paused_until_ms: file.paused_until_ms,
                        paused_forever: file.paused_forever,
                        onboarded: file.onboarded,
                    };
                    (preferences, flags)
                });
        Everything {
            profile,
            reviewed_ms,
            preferences,
            flags,
            goals: self
                .goals
                .into_iter()
                .map(|file| Goal {
                    id: file.id,
                    effective_day: file.effective_day,
                    method: file.method,
                    pure_ml: file.pure_ml,
                    total_ml: file.total_ml,
                    food_ml: file.food_ml,
                    drinks_ml: file.drinks_ml,
                    created_ms: file.created_ms,
                })
                .collect(),
            entries: self
                .entries
                .into_iter()
                .map(|file| EntryRow {
                    entry: Entry {
                        id: file.id,
                        kind: file.kind,
                        label: file.label,
                        ml: file.ml,
                        occurred_ms: file.occurred_ms,
                        zone: file.zone,
                        day: file.day,
                    },
                    offset_min: file.offset_min,
                    live: file.live,
                    created_ms: file.created_ms,
                    updated_ms: file.updated_ms,
                })
                .collect(),
            notices: self
                .notices
                .into_iter()
                .map(|file| NoticeRow {
                    notice: Notice {
                        id: file.id,
                        kind: file.kind,
                        attempted_ms: file.attempted_ms,
                        level: file.level,
                        message_id: file.message_id,
                        status: file.status,
                        response: file.response,
                        resolved_ms: file.resolved_ms,
                    },
                    slot: file.slot,
                    goal_id: file.goal_id,
                    day: file.day,
                    deadline_ms: file.deadline_ms,
                })
                .collect(),
        }
    }
}

// ---------------------------------------------------------------- export

pub fn to_json(data: Everything, now: Timestamp, limit: u64) -> Result<Vec<u8>> {
    let envelope = Envelope::new(data, now);
    let pretty = serde_json::to_vec_pretty(&envelope).map_err(|_| ErrorCode::Internal)?;
    if pretty.len() as u64 <= limit {
        return Ok(pretty);
    }
    drop(pretty);
    let compact = serde_json::to_vec(&envelope).map_err(|_| ErrorCode::Internal)?;
    if compact.len() as u64 > limit {
        return Err(ErrorCode::ExportTooLarge);
    }
    Ok(compact)
}

pub fn to_csv(entries: &[EntryRow]) -> Vec<u8> {
    let mut out = String::from("id,day,occurred_at,zone,kind,label,ml\r\n");
    for row in entries {
        let entry = &row.entry;
        let cells = [
            entry.id.clone(),
            entry.day.to_string(),
            local_time(entry.occurred_ms, row.offset_min)
                .map(|(text, _)| text)
                .unwrap_or_default(),
            entry.zone.clone(),
            entry.kind.as_str().to_owned(),
            entry.label.clone().unwrap_or_default(),
            entry.ml.to_string(),
        ];
        out.push_str(&cells.map(|cell| csv_cell(&cell)).join(","));
        out.push_str("\r\n");
    }
    out.into_bytes()
}

/// Spreadsheets run cells that start like a formula. A leading quote keeps them as text.
fn csv_cell(text: &str) -> String {
    let formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let text = if formula {
        format!("'{text}")
    } else {
        text.to_owned()
    };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// ISO 8601 text and local day of an instant, with the offset it was logged in.
fn local_time(at: Ms, offset_min: i32) -> Option<(String, Date)> {
    let offset = Offset::from_seconds(offset_min.checked_mul(60)?).ok()?;
    let instant = Timestamp::from_millisecond(at).ok()?;
    let day = offset.to_datetime(instant).date();
    Some((instant.display_with_offset(offset).to_string(), day))
}

/// Writes beside the target and renames, so a failure never leaves half a file.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let folder = path.parent().ok_or(ErrorCode::InvalidInput)?;
    let temporary = folder.join(format!(".wavy-{}.tmp", uuid::Uuid::new_v4()));
    let written = File::create_new(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    written.map_err(|error| {
        // Best effort: the original error matters more than a leftover file.
        let _ = fs::remove_file(&temporary);
        io(&error)
    })
}

// ---------------------------------------------------------------- import

pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let file = File::open(path).map_err(|error| io(&error))?;
    // One byte over the limit is enough to know, whatever size the system reports.
    file.take(MAX_IMPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| io(&error))?;
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        return Err(ErrorCode::InvalidBackup);
    }
    Ok(bytes)
}

/// Parses and checks everything before the database is touched.
pub fn from_json(bytes: &[u8], now: &ZonedDateTime) -> Result<(u32, Everything)> {
    let invalid = |_| ErrorCode::InvalidBackup;
    let header: Header = serde_json::from_slice(bytes).map_err(invalid)?;
    if header.format != FORMAT || header.schema_version == 0 {
        return Err(ErrorCode::InvalidBackup);
    }
    if header.schema_version > SCHEMA_VERSION {
        return Err(ErrorCode::NewerSchema);
    }
    let mut envelope: Envelope = serde_json::from_slice(bytes).map_err(invalid)?;
    match &mut envelope.preferences {
        // Schema 1 had no appearance, so nothing in such a file can choose one.
        Some(preferences) if header.schema_version == 1 => preferences.theme = None,
        Some(preferences) if preferences.theme.is_none() => return Err(ErrorCode::InvalidBackup),
        _ => {}
    }
    if let Some(preferences) = &mut envelope.preferences {
        if header.schema_version < 3 {
            preferences.breaks = None;
            preferences.water_alert = None;
            preferences.break_sound = None;
        } else if preferences.breaks.is_none()
            || preferences.water_alert.is_none()
            || preferences.break_sound.is_none()
        {
            return Err(ErrorCode::InvalidBackup);
        }
        if header.schema_version < 4 {
            preferences.weekend = None;
            preferences.check_updates = None;
        } else if preferences.weekend.is_none() || preferences.check_updates.is_none() {
            return Err(ErrorCode::InvalidBackup);
        }
    }
    let data = envelope.into_data();
    if is_valid(&data, now) {
        Ok((header.schema_version, data))
    } else {
        Err(ErrorCode::InvalidBackup)
    }
}

fn is_valid(data: &Everything, now: &ZonedDateTime) -> bool {
    let latest = now.timestamp().as_millisecond() + FUTURE_TOLERANCE_MS;
    let instant = |at: Ms| at >= 0 && Timestamp::from_millisecond(at).is_ok();

    // A date far in the past would make every statistic walk through thousands of years.
    // One far in the future would outlive every later change. Travelling west puts it a day ahead.
    let last_day = now.date().saturating_add(jiff::Span::new().days(2));
    let recorded = |day: Date| (jiff::civil::date(1970, 1, 1)..=last_day).contains(&day);
    let past = |at: Ms| (0..=latest).contains(&at);

    let mut goal_ids = HashSet::new();
    let mut entry_ids = HashSet::new();
    let mut notice_ids = HashSet::new();
    let mut slots = HashSet::new();

    let settings = validate_profile(&data.profile).is_ok()
        && validate_preferences(&data.preferences).is_ok()
        && instant(data.reviewed_ms)
        && data.flags.paused_until_ms.is_none_or(instant);

    let goals = data.goals.iter().all(|goal| {
        let parts = [goal.total_ml, goal.food_ml, goal.drinks_ml];
        valid_id(&goal.id)
            && goal_ids.insert(goal.id.as_str())
            && recorded(goal.effective_day)
            && past(goal.created_ms)
            && goal
                .pure_ml
                .is_none_or(|ml| (1..=MAX_GOAL_ML).contains(&ml))
            && parts.iter().flatten().all(|&ml| ml <= MAX_GOAL_ML)
            && match goal.method {
                Method::Off => goal.pure_ml.is_none(),
                Method::Manual => goal.pure_ml.is_some(),
                Method::Efsa => goal.pure_ml.is_some() && parts.iter().all(Option::is_some),
            }
    });

    let entries = data.entries.iter().all(|row| {
        let entry = &row.entry;
        valid_id(&entry.id)
            && entry_ids.insert(entry.id.as_str())
            && validate_volume(entry.ml).is_ok()
            && clean_label(entry.label.clone()).is_ok_and(|label| label == entry.label)
            && plain(&entry.zone)
            && past(entry.occurred_ms)
            && local_time(entry.occurred_ms, row.offset_min)
                .is_some_and(|(_, day)| day == entry.day)
            && past(row.created_ms)
            && past(row.updated_ms)
    });

    let notices = data.notices.iter().all(|row| {
        let notice = &row.notice;
        valid_id(&notice.id)
            && notice_ids.insert(notice.id.as_str())
            && slots.insert(row.slot.as_str())
            && match notice.kind {
                NoticeKind::Test => row.slot.starts_with("test:") && plain(&row.slot),
                // The next reminder is planned from this instant, so it cannot be ahead of its attempt.
                NoticeKind::Normal | NoticeKind::Snooze => row
                    .slot
                    .parse::<Timestamp>()
                    .is_ok_and(|slot| slot.as_millisecond() <= notice.attempted_ms),
            }
            && row
                .goal_id
                .as_ref()
                .is_none_or(|id| goal_ids.contains(id.as_str()))
            && (1..=4).contains(&notice.level)
            && plain(&notice.message_id)
            && recorded(row.day)
            && notice.response.is_some() == notice.resolved_ms.is_some()
            && past(notice.attempted_ms)
            && [row.deadline_ms, notice.resolved_ms]
                .into_iter()
                .flatten()
                .all(instant)
    });

    settings && goals && entries && notices && goal_is_allowed(data, now.date())
}

/// Nobody can bring back, through a file, a goal the health rules refuse. Checks the goal in
/// force and any that starts later.
fn goal_is_allowed(data: &Everything, today: Date) -> bool {
    let order = |goal: &&Goal| (goal.effective_day, goal.created_ms);
    let current = data
        .goals
        .iter()
        .filter(|goal| goal.effective_day <= today)
        .max_by_key(order);
    let later = data.goals.iter().filter(|goal| goal.effective_day > today);
    current.into_iter().chain(later).all(|goal| {
        let checked = resolve_goal(&data.profile, &data.preferences, &goal_input(goal));
        if goal.method == Method::Efsa {
            // An estimate is only what the profile gives, never a number written in the file.
            return checked.is_ok_and(|figures| {
                figures.pure_ml == goal.pure_ml
                    && figures.total_ml == goal.total_ml
                    && figures.food_ml == goal.food_ml
                    && figures.drinks_ml == goal.drinks_ml
            });
        }
        !matches!(
            checked,
            Err(ErrorCode::HealthBlocked | ErrorCode::UnsafeGoal)
        )
    })
}

/// Short printable ASCII: zone names, slots and catalogue keys.
fn plain(text: &str) -> bool {
    (1..=64).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_graphic())
}

// ---------------------------------------------------------------- erase

/// Whether `storage::backup` wrote a file with this name: `wavy-20261231-164000-<uuid>.db`, with
/// `.tmp` while it was being written. An export may be in the same folder and also starts with
/// `wavy-`, and the user was told that it stays.
fn is_backup(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(BACKUP_PREFIX) else {
        return false;
    };
    let rest = rest.strip_suffix(".tmp").unwrap_or(rest);
    let Some((stamp, id)) = rest
        .strip_suffix(".db")
        .and_then(|rest| rest.split_at_checked("20261231-164000-".len()))
    else {
        return false;
    };
    stamp.bytes().enumerate().all(|(at, byte)| {
        if matches!(at, 8 | 15) {
            byte == b'-'
        } else {
            byte.is_ascii_digit()
        }
    }) && uuid::Uuid::try_parse(id).is_ok()
}

/// Deletes the database files and Wavy's own backups. Anything else in the folder stays.
/// The database goes first: if it cannot be removed, its backups are still worth keeping.
pub fn remove_files(database: &Path, backups: &Path) -> Result<()> {
    for suffix in ["", "-wal", "-shm"] {
        let mut name = database.as_os_str().to_owned();
        name.push(suffix);
        remove(Path::new(&name))?;
    }
    let own = match fs::read_dir(backups) {
        Ok(items) => items
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|error| io(&error))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(io(&error)),
    };
    for item in own {
        if is_backup(&item.file_name().to_string_lossy()) {
            remove(&item.path())?;
        }
    }
    // Fails when the user keeps files of their own there, which is a reason to leave it.
    let _ = fs::remove_dir(backups);
    Ok(())
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(io(&error)),
        _ => Ok(()),
    }
}
