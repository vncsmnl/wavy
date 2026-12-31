//! One method per command. Each locks, loads, asks `wavy_core`, commits, then publishes.

use std::path::Path;
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use jiff::civil::Date;
use wavy_core::hydration::{
    self, resolve_goal, validate_preferences, validate_profile, validate_volume,
};
use wavy_core::schedule::next_wake;
use wavy_core::tone::Tone;
use wavy_core::{
    BreakKind, BreakResponse, Entry, EntryEdit, ErrorCode, Evaluation, Goal, GoalInput, History,
    ImportPreview, Kind, Method, Mode, Ms, NewEntry, Notice, NoticeKind, NoticeResponse,
    NoticeStatus, PauseFor, PauseRequest, Preferences, Profile, Settings, Snapshot, statistics,
};

use crate::storage::{self, EntryRow, Flags};
use crate::work::{MINUTE_MS, Work};
use crate::{
    Caller, Clock, Config, Engine, Notifier, OnChange, Outbox, PendingImport, Presence, Result,
    State, UnknownPresence, backup, lock,
};

const MAX_AGE_MS: Ms = 366 * 24 * 60 * MINUTE_MS;
const TEST_PAUSE_MS: Ms = 3_000;
const MAX_HISTORY_DAYS: i64 = 62;
const MAX_LABEL_CHARS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Json,
    Csv,
}

impl Engine {
    /// Opens or creates the database. `NewerSchema` leaves the file untouched.
    pub fn open(
        config: Config,
        clock: Arc<dyn Clock>,
        notifier: Arc<dyn Notifier>,
        on_change: OnChange,
    ) -> Result<Self> {
        Self::open_with_presence(
            config,
            clock,
            notifier,
            Arc::new(UnknownPresence),
            on_change,
        )
    }

    pub fn open_with_presence(
        config: Config,
        clock: Arc<dyn Clock>,
        notifier: Arc<dyn Notifier>,
        presence: Arc<dyn Presence>,
        on_change: OnChange,
    ) -> Result<Self> {
        create_private_folder(&config.data_dir)?;
        let conn = config.open_database()?;

        // Whatever was on screen before the restart can no longer be answered. This comes before
        // the clock catches up, which would count it as ignored.
        storage::forget_reserved(&conn)?;
        let now_ms = clock.now().timestamp().as_millisecond();
        let mut left_open = Vec::new();
        while let Some(open) = storage::open_notice(&conn)? {
            let id = open.notice.id;
            storage::answer(&conn, &id, NoticeResponse::Cancelled, now_ms)?;
            left_open.push(id);
        }
        let mut state = State::new(conn);
        state.run(&*clock, &config.system_languages, &*presence, None, |_| {
            Ok(())
        })?;
        for id in left_open {
            notifier.dismiss(&id);
        }
        Ok(Self {
            config,
            clock,
            notifier,
            presence,
            on_change,
            state: Mutex::new(state),
            outbox: Mutex::new(Outbox::default()),
            pending_import: Mutex::default(),
            waker: Mutex::new(None),
            refused_check: Mutex::new(None),
        })
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        Ok(self.run(Caller::Read, |_| Ok(()))?.1)
    }

    pub fn settings(&self) -> Result<Settings> {
        let read = |work: &mut Work| {
            let profile = work.profile()?;
            let preferences = work.preferences()?;
            let goal = work.goal()?;
            let (food_ml, drinks_ml) = goal
                .as_ref()
                .filter(|goal| goal.method == Method::Efsa)
                .map_or((None, None), |goal| (goal.food_ml, goal.drinks_ml));
            Ok(Settings {
                evaluation: hydration::evaluate(&profile, &preferences, food_ml, drinks_ml),
                profile,
                preferences,
                goal,
            })
        };
        Ok(self.run(Caller::Read, read)?.0)
    }

    pub fn add_entry(&self, entry: NewEntry) -> Result<Snapshot> {
        Ok(self.run(Caller::Operation, |work| add(work, entry))?.1)
    }

    /// Log water, now, from a notification or the menu. `notice` is the notification's id and the
    /// volume printed on its button, which counts even if the quick volume has changed since.
    pub fn add_quick(&self, notice: Option<(&str, u32)>) -> Result<Snapshot> {
        // A notification button pressed twice sends the same notice id, so it logs only once.
        let id = notice.map_or_else(new_id, |(id, _)| id.to_owned());
        let log = |work: &mut Work| {
            // A button pressed just before an erase must not write into the new diary.
            if notice.is_some() && storage::notice(work.conn, &id)?.is_none() {
                return Err(ErrorCode::NotFound);
            }
            let ml = match notice {
                Some((_, ml)) => ml,
                None => work.preferences()?.quick_ml,
            };
            add(
                work,
                NewEntry {
                    id,
                    kind: Kind::Water,
                    ml,
                    label: None,
                    occurred_ms: None,
                },
            )
        };
        Ok(self.run(Caller::Operation, log)?.1)
    }

    pub fn edit_entry(&self, edit: EntryEdit) -> Result<Snapshot> {
        let change = |work: &mut Work| {
            validate_volume(edit.ml)?;
            let label = clean_label(edit.label)?;
            let mut row = storage::entry(work.conn, &edit.id)?.ok_or(ErrorCode::NotFound)?;
            // An untouched time is not checked: an entry older than a year can still be corrected.
            if edit.occurred_ms != row.entry.occurred_ms {
                set_time(&mut row, edit.occurred_ms, work)?;
            }
            row.entry.kind = edit.kind;
            row.entry.ml = edit.ml;
            row.entry.label = label;
            row.updated_ms = work.now_ms;
            let was_met = work.goal_met()?;
            storage::update_entry(work.conn, &row)?;
            work.totals_changed(was_met)
        };
        Ok(self.run(Caller::Operation, change)?.1)
    }

    pub fn delete_entry(&self, id: &str) -> Result<Snapshot> {
        let delete = |work: &mut Work| {
            let was_met = work.goal_met()?;
            if !storage::delete_entry(work.conn, id)? {
                return Err(ErrorCode::NotFound);
            }
            work.totals_changed(was_met)
        };
        Ok(self.run(Caller::Operation, delete)?.1)
    }

    pub fn entry(&self, id: &str) -> Result<Entry> {
        let row = storage::entry(self.state()?.conn()?, id)?;
        row.map(|row| row.entry).ok_or(ErrorCode::NotFound)
    }

    pub fn evaluate(
        &self,
        profile: &Profile,
        food_ml: Option<u32>,
        drinks_ml: Option<u32>,
    ) -> Result<Evaluation> {
        validate_profile(profile)?;
        let (preferences, _) = storage::preferences(self.state()?.conn()?)?;
        Ok(hydration::evaluate(
            profile,
            &preferences,
            food_ml,
            drinks_ml,
        ))
    }

    /// Saves profile and goal together and finishes onboarding.
    pub fn save_profile(&self, profile: Profile, goal: GoalInput) -> Result<Snapshot> {
        let save = |work: &mut Work| {
            validate_profile(&profile)?;
            // Refusing the whole request would keep the old profile, and its reminders, in force.
            let passive = hydration::mode(&profile, None) == Mode::Passive;
            let goal = if passive { GoalInput::Off } else { goal };
            storage::save_profile(work.conn, &profile, work.now_ms)?;
            storage::save_flags(
                work.conn,
                Flags {
                    onboarded: true,
                    ..work.flags()?
                },
            )?;
            set_goal(work, &goal)
        };
        Ok(self.run(Caller::Operation, save)?.1)
    }

    pub fn save_goal(&self, goal: GoalInput) -> Result<Snapshot> {
        Ok(self.run(Caller::Operation, |work| set_goal(work, &goal))?.1)
    }

    pub fn save_preferences(&self, preferences: Preferences) -> Result<Snapshot> {
        let save = |work: &mut Work| {
            validate_preferences(&preferences)?;
            // A shorter day can make the goal in force unsafe, or one that starts later because the
            // clock was moved back.
            let later = storage::goals(work.conn)?
                .into_iter()
                .filter(|goal| goal.effective_day > work.today());
            for goal in work.goal()?.into_iter().chain(later) {
                let checked = resolve_goal(&work.profile()?, &preferences, &goal_input(&goal));
                if checked == Err(ErrorCode::UnsafeGoal) {
                    return Err(ErrorCode::UnsafeGoal);
                }
            }
            let old = work.preferences()?;
            storage::save_preferences(work.conn, &preferences)?;
            if old.water_alert == wavy_core::Alert::Notify
                && preferences.water_alert != old.water_alert
            {
                work.cancel_open()?;
            }
            if preferences.initial_level != old.initial_level {
                // Someone who asks for a softer voice should not have to wait until tomorrow.
                work.set_tone(Tone {
                    level: preferences.initial_level,
                    ignored: work.schedule.ignored,
                });
            }
            let grid = |value: &Preferences| {
                let hours = (value.wake_min, value.sleep_min, value.weekend);
                (hours, value.quick_ml)
            };
            if grid(&preferences) != grid(&old) {
                work.cancel_open()?;
                work.plan()?;
            }
            Ok(())
        };
        Ok(self.run(Caller::Operation, save)?.1)
    }

    /// At most 62 days, both ends included.
    pub fn history(&self, from: Date, to: Date) -> Result<History> {
        let days = from.duration_until(to).as_hours() / 24;
        if !(0..MAX_HISTORY_DAYS).contains(&days) {
            return Err(ErrorCode::InvalidInput);
        }
        let read = |work: &mut Work| {
            let today = work.today();
            let start = storage::first_day(work.conn)?.map_or(today, |day| day.min(today));
            let tracked = work.day_series(start, today)?;
            let passive = hydration::mode(&work.profile()?, None) == Mode::Passive;
            Ok(History {
                days: work.day_series(from, to)?,
                entries: storage::entries_between(work.conn, from, to)?,
                notices: storage::notices_between(work.conn, from, to)?,
                streak: if passive {
                    0
                } else {
                    statistics::streak(&tracked, &work.preferences()?)
                },
                average_ml: statistics::average_ml(&tracked),
            })
        };
        Ok(self.run(Caller::Read, read)?.0)
    }

    pub fn pause(&self, duration: PauseFor) -> Result<Snapshot> {
        self.set_pause(PauseRequest::Preset(duration))
    }

    pub fn set_pause(&self, request: PauseRequest) -> Result<Snapshot> {
        let pause = |work: &mut Work| {
            let until = match request {
                PauseRequest::Until { until_ms } => {
                    if until_ms <= work.now_ms || until_ms > work.now_ms + 1440 * MINUTE_MS {
                        return Err(ErrorCode::InvalidInput);
                    }
                    Some(until_ms)
                }
                PauseRequest::Preset(duration) => match duration {
                    PauseFor::HalfHour => Some(work.now_ms + 30 * MINUTE_MS),
                    PauseFor::OneHour => Some(work.now_ms + 60 * MINUTE_MS),
                    PauseFor::TwoHours => Some(work.now_ms + 120 * MINUTE_MS),
                    PauseFor::Tomorrow => {
                        Some(next_wake(&work.now, &work.preferences()?).as_millisecond())
                    }
                    PauseFor::Forever | PauseFor::Off => None,
                },
            };
            storage::save_flags(
                work.conn,
                Flags {
                    paused_until_ms: until,
                    paused_forever: matches!(request, PauseRequest::Preset(PauseFor::Forever)),
                    ..work.flags()?
                },
            )?;
            if !matches!(request, PauseRequest::Preset(PauseFor::Off)) {
                work.cancel_open()?;
            }
            work.plan()
        };
        Ok(self.run(Caller::Operation, pause)?.1)
    }

    /// Snoozes the open reminder, or delays the next one when none is open.
    pub fn snooze(&self, notice_id: Option<&str>) -> Result<Snapshot> {
        Ok(self
            .run(Caller::Operation, |work| snooze(work, notice_id))?
            .1)
    }

    /// Shows a real reminder now. Never changes tone. At most one every 3 seconds.
    pub fn test_notification(&self) -> Result<Notice> {
        let reserve = |work: &mut Work| {
            let last = storage::last_test(work.conn, work.now_ms)?
                .max(work.breaks.last_test.filter(|&at| at <= work.now_ms));
            if last.is_some_and(|at| work.now_ms - at < TEST_PAUSE_MS) {
                return Err(ErrorCode::InvalidInput);
            }
            work.reserve_test()
        };
        let (reminder, _) = self.run(Caller::Operation, reserve)?;
        let status = self.show(&reminder)?;
        let record = |work: &mut Work| work.record_shown(&reminder.notice_id, status);
        // Missing only if everything was erased while the reminder was being shown.
        self.run(Caller::Operation, record)?
            .0
            .ok_or(ErrorCode::NotFound)
    }

    pub fn answer_break(&self, id: &str, response: BreakResponse) -> Result<Snapshot> {
        Ok(self
            .run(Caller::Read, |work| work.answer_break(id, response))?
            .1)
    }

    pub fn test_break(&self, kind: BreakKind) -> Result<Notice> {
        let ((reminder, at, level), _) = self.run(Caller::Read, |work| {
            if storage::last_test(work.conn, work.now_ms)?
                .is_some_and(|at| work.now_ms - at < TEST_PAUSE_MS)
            {
                return Err(ErrorCode::InvalidInput);
            }
            Ok((
                work.reserve_break_test(kind)?,
                work.now_ms,
                work.preferences()?.initial_level,
            ))
        })?;
        let status = self.show(&reminder)?;
        self.run(Caller::Read, |work| {
            work.record_break_shown(&reminder.notice_id, status);
            Ok(())
        })?;
        Ok(Notice {
            id: reminder.notice_id,
            kind: NoticeKind::Test,
            attempted_ms: at,
            level,
            message_id: reminder.message_id,
            status,
            response: None,
            resolved_ms: None,
        })
    }

    /// Consistent copy inside `backups/`. Returns its path.
    pub fn backup_now(&self) -> Result<std::path::PathBuf> {
        storage::backup(self.state()?.conn()?, &self.config.backups())
    }

    /// Returns how many entries were written.
    pub fn export(&self, format: ExportFormat, path: &Path) -> Result<u32> {
        self.export_with_limit(format, path, backup::MAX_IMPORT_BYTES)
    }

    pub(crate) fn export_with_limit(
        &self,
        format: ExportFormat,
        path: &Path,
        limit: u64,
    ) -> Result<u32> {
        let (count, bytes) = match format {
            ExportFormat::Json => {
                let data = storage::read_all(self.state()?.conn()?)?;
                (
                    count(data.entries.len()),
                    backup::to_json(data, self.clock.now().timestamp(), limit)?,
                )
            }
            ExportFormat::Csv => {
                let entries = storage::entries(self.state()?.conn()?)?;
                (count(entries.len()), backup::to_csv(&entries))
            }
        };
        backup::write_file(path, &bytes)?;
        Ok(count)
    }

    /// Validates a JSON export and keeps it in memory under a token.
    pub fn preview_import(&self, path: &Path) -> Result<ImportPreview> {
        self.preview_with_reader(|| backup::read_file(path))
    }

    pub(crate) fn preview_with_reader(
        &self,
        read: impl FnOnce() -> Result<Vec<u8>>,
    ) -> Result<ImportPreview> {
        let generation = {
            let mut imports = lock(&self.pending_import);
            imports.generation += 1;
            imports.generation
        };
        let bytes = read()?;
        let (schema_version, data) = backup::from_json(&bytes, &self.clock.now())?;
        let preview = ImportPreview {
            token: new_id(),
            schema_version,
            entries: count(data.entries.len()),
        };
        let mut imports = lock(&self.pending_import);
        // An erase or a newer request may have overtaken the file read.
        if imports.generation != generation {
            return Err(ErrorCode::Cancelled);
        }
        imports.pending = Some(PendingImport {
            token: preview.token.clone(),
            data,
        });
        Ok(preview)
    }

    pub fn discard_import(&self, token: &str) {
        let mut imports = lock(&self.pending_import);
        if imports.pending.as_ref().is_some_and(|p| p.token == token) {
            imports.pending = None;
        }
    }

    /// A closed panel cannot dismiss its preview or receive a late token.
    pub fn close_import_panel(&self) {
        let mut imports = lock(&self.pending_import);
        imports.generation += 1;
        imports.pending = None;
    }

    /// Backs up, replaces everything in one transaction and pauses reminders.
    pub fn apply_import(&self, token: &str) -> Result<Snapshot> {
        let mut imports = lock(&self.pending_import);
        let import = imports
            .pending
            .as_ref()
            .filter(|import| import.token == token)
            .ok_or(ErrorCode::NotFound)?;
        let replace = |work: &mut Work| {
            work.cancel_open()?;
            work.breaks.reset(&mut work.dismissed);
            storage::replace_all(work.conn, &import.data)?;
            // The file may come from a computer that was showing a reminder at that moment.
            storage::forget_reserved(work.conn)?;
            storage::cancel_all_open(work.conn, work.now_ms)?;
            storage::save_flags(
                work.conn,
                Flags {
                    paused_until_ms: None,
                    paused_forever: true,
                    ..work.flags()?
                },
            )?;
            work.set_tone(Tone::start_of_day(work.preferences()?.initial_level));
            work.plan()
        };
        let done = {
            // One lock for both, so the backup holds exactly what is replaced.
            let mut state = self.state()?;
            storage::backup(state.conn()?, &self.config.backups())?;
            state.run(
                &*self.clock,
                &self.config.system_languages,
                &*self.presence,
                None,
                replace,
            )?
        };
        // Kept until here, so a failed import can be tried again.
        imports.pending = None;
        drop(imports);
        Ok(self.after(Caller::Operation, done).1)
    }

    /// Removes the database, side files and backups, then starts an empty database.
    pub fn erase_all(&self) -> Result<Snapshot> {
        // Held to the end, so no import prepared before the erase can be applied after it.
        let mut imports = lock(&self.pending_import);
        imports.generation += 1;
        imports.pending = None;
        let (done, removed) = {
            let mut state = self.state()?;
            let open = storage::open_notice(state.conn()?)?;
            if let Some(Err(conn)) = state.conn.take().map(storage::close) {
                state.conn = Some(conn);
                return Err(ErrorCode::Storage);
            }
            let removed = backup::remove_files(&self.config.database(), &self.config.backups());
            // Opened again even after a failure: the app must keep working with what is left.
            state.conn = Some(self.config.open_database()?);
            let mut breaks = Vec::new();
            if removed.is_ok() {
                state.breaks.reset(&mut breaks);
            }
            let mut done = state.run(
                &*self.clock,
                &self.config.system_languages,
                &*self.presence,
                None,
                |_| Ok(()),
            )?;
            // Still there when the database could not be removed.
            if storage::open_notice(state.conn()?)?.is_none() {
                done.dismissed.extend(open.map(|open| open.notice.id));
            }
            done.dismissed.append(&mut breaks);
            (done, removed)
        };
        drop(imports);
        let (_, snapshot) = self.after(Caller::Operation, done);
        removed.map(|()| snapshot)
    }

    /// Shows a reserved reminder. The status is `Unknown` when it was settled before this point,
    /// for example by a pause, and so was never shown.
    pub(crate) fn show(&self, reminder: &crate::Reminder) -> Result<NoticeStatus> {
        let current = {
            let state = self.state()?;
            if reminder.action == crate::ReminderAction::Done {
                state.breaks.contains(&reminder.notice_id)
            } else {
                storage::notice(state.conn()?, &reminder.notice_id)?
                    .is_some_and(|row| row.notice.response.is_none())
            }
        };
        if !current {
            return Ok(NoticeStatus::Unknown);
        }
        Ok(match self.notifier.show(reminder) {
            Ok(()) => NoticeStatus::Accepted,
            Err(code) => {
                tracing::warn!(?code, "reminder refused");
                NoticeStatus::Failed
            }
        })
    }
}

fn create_private_folder(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).map_err(|error| backup::io(&error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| backup::io(&error))?;
    }
    Ok(())
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn count(entries: usize) -> u32 {
    u32::try_from(entries).unwrap_or(u32::MAX)
}

pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// Trims, and turns an empty label into none.
pub fn clean_label(label: Option<String>) -> Result<Option<String>> {
    let label = label.map(|text| text.trim().to_owned()).unwrap_or_default();
    if label.chars().count() > MAX_LABEL_CHARS || label.chars().any(char::is_control) {
        return Err(ErrorCode::InvalidInput);
    }
    Ok(Some(label).filter(|text| !text.is_empty()))
}

/// The input that would produce this stored goal.
pub fn goal_input(goal: &Goal) -> GoalInput {
    match (goal.method, goal.pure_ml) {
        (Method::Off, _) | (_, None) => GoalInput::Off,
        (Method::Manual, Some(pure_ml)) => GoalInput::Manual { pure_ml },
        (Method::Efsa, Some(_)) => GoalInput::Efsa {
            food_ml: goal.food_ml.unwrap_or(0),
            drinks_ml: goal.drinks_ml.unwrap_or(0),
        },
    }
}

/// Places an entry at `at`, in the zone the computer is in now.
fn set_time(row: &mut EntryRow, at: Ms, work: &Work) -> Result<()> {
    if at > work.now_ms || at < work.now_ms - MAX_AGE_MS {
        return Err(ErrorCode::InvalidInput);
    }
    let zone = work.now.time_zone();
    let local = Timestamp::from_millisecond(at)
        .map_err(|_| ErrorCode::InvalidInput)?
        .to_zoned_datetime(zone.clone());
    row.entry.occurred_ms = at;
    row.entry.day = local.date();
    // A system without a named zone still has an offset, which is stored beside it.
    row.entry.zone = zone.iana_name().unwrap_or("Etc/Unknown").to_owned();
    row.offset_min = local.offset().seconds() / 60;
    Ok(())
}

fn add(work: &mut Work, new: NewEntry) -> Result<()> {
    validate_volume(new.ml)?;
    if !valid_id(&new.id) {
        return Err(ErrorCode::InvalidInput);
    }
    let live = new.occurred_ms.is_none();
    let mut row = EntryRow {
        entry: Entry {
            id: new.id,
            kind: new.kind,
            label: clean_label(new.label)?,
            ml: new.ml,
            occurred_ms: 0,
            zone: String::new(),
            day: work.today(),
        },
        offset_min: 0,
        live,
        created_ms: work.now_ms,
        updated_ms: work.now_ms,
    };
    set_time(&mut row, new.occurred_ms.unwrap_or(work.now_ms), work)?;
    let was_met = work.goal_met()?;
    if !storage::insert_entry(work.conn, &row)? {
        return Ok(());
    }
    if !live {
        return work.totals_changed(was_met);
    }
    if let Some(open) = storage::open_notice(work.conn)? {
        work.answer(&open.notice.id, NoticeResponse::Logged)?;
    }
    work.breaks.water_due = false;
    work.soften();
    work.plan()
}

/// Stores a goal that starts today and plans again.
fn set_goal(work: &mut Work, input: &GoalInput) -> Result<()> {
    let resolved = resolve_goal(&work.profile()?, &work.preferences()?, input)?;
    // One saved before the clock was moved back would replace the new goal on its own day.
    storage::bring_goals_forward(work.conn, work.today())?;
    let current = work.goal()?;
    let goal = Goal {
        id: new_id(),
        effective_day: work.today(),
        method: match input {
            GoalInput::Off => Method::Off,
            GoalInput::Manual { .. } => Method::Manual,
            GoalInput::Efsa { .. } => Method::Efsa,
        },
        pure_ml: resolved.pure_ml,
        total_ml: resolved.total_ml,
        food_ml: resolved.food_ml,
        drinks_ml: resolved.drinks_ml,
        // The latest goal wins, even when the clock was moved back since the last one.
        created_ms: current
            .as_ref()
            .map_or(work.now_ms, |old| old.created_ms.max(work.now_ms)),
    };
    let figures = |goal: &Goal| {
        let parts = (goal.total_ml, goal.food_ml, goal.drinks_ml);
        (goal.method, goal.pure_ml, parts)
    };
    if current.as_ref().map(figures) != Some(figures(&goal)) {
        storage::insert_goal(work.conn, &goal)?;
    }
    work.cancel_open()?;
    work.breaks.water_due = false;
    work.plan()
}

fn snooze(work: &mut Work, notice_id: Option<&str>) -> Result<()> {
    let open = storage::open_notice(work.conn)?;
    let open = match notice_id {
        None => open,
        Some(id) => match open.filter(|open| open.notice.id == id) {
            Some(open) => Some(open),
            None => {
                let row = storage::notice(work.conn, id)?.ok_or(ErrorCode::NotFound)?;
                // Tests have no deadline and are excluded from open_notice.
                if row.notice.kind == NoticeKind::Test
                    && row.notice.response.is_none()
                    && matches!(
                        row.notice.status,
                        NoticeStatus::Reserved | NoticeStatus::Accepted
                    )
                {
                    return work.answer(id, NoticeResponse::Snoozed);
                }
                return Ok(());
            }
        },
    };
    let delay = i64::from(work.preferences()?.snooze_min) * MINUTE_MS;
    match open {
        Some(open) => {
            work.answer(&open.notice.id, NoticeResponse::Snoozed)?;
            // Snoozes do not chain: after a returned reminder, the regular plan goes on.
            if open.notice.kind == NoticeKind::Normal {
                work.plan_snooze(work.now_ms + delay)?;
            }
            Ok(())
        }
        None => match work.schedule.due_ms {
            Some(due) => work.plan_snooze(due.max(work.now_ms) + delay),
            None => Ok(()),
        },
    }
}
