//! One transaction's view of the state: catching up with the clock, planning and answering reminders.

use std::time::Duration;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use rusqlite::Connection;
use wavy_core::hydration::{self, MAX_ML_PER_HOUR};
use wavy_core::schedule::{self, ANSWER_MIN, LATE_SECS};
use wavy_core::tone::{self, Tone};
use wavy_core::{
    Alert, BreakKind, DayStats, ErrorCode, Goal, GoalInput, Hold, Kind, Locale, Mode, Ms, Notice,
    NoticeKind, NoticeResponse, NoticeStatus, Paused, Preferences, Profile, Snapshot, i18n,
    statistics,
};

use crate::storage::{self, DaySum, Flags, NoticeRow, Schedule};
use crate::{Reminder, Result};

pub const MINUTE_MS: Ms = 60_000;
const HOUR_MS: Ms = 60 * MINUTE_MS;
/// The loop runs at least every 30 s, so a longer silence means the computer was suspended.
const GAP_MS: Ms = 90_000;
/// Time synchronisation moves the clock back by a few milliseconds. That is not a clock change.
const DRIFT_MS: Ms = 1_000;
/// Threads wake a little late. Without this, a reminder shown 5 ms late would still count
/// against the one planned exactly an hour after it.
pub(crate) const JITTER_MS: Ms = 2_000;
const MAX_WAIT_MS: Ms = 30_000;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum WaterWait {
    Away,
    InputUntil(Ms),
}

pub struct Work<'a> {
    pub conn: &'a Connection,
    pub now: ZonedDateTime,
    pub now_ms: Ms,
    pub schedule: Schedule,
    pub breaks: crate::breaks::Breaks,
    stored: Schedule,
    languages: &'a [String],
    pub(crate) dismissed: Vec<String>,
}

impl<'a> Work<'a> {
    pub fn load(conn: &'a Connection, now: ZonedDateTime, languages: &'a [String]) -> Result<Self> {
        let schedule = storage::schedule(conn)?;
        Ok(Self {
            conn,
            now_ms: now.timestamp().as_millisecond(),
            now,
            schedule,
            stored: schedule,
            breaks: crate::breaks::Breaks::default(),
            languages,
            dismissed: Vec::new(),
        })
    }

    /// Stores the schedule if it changed. Returns the reminders to take off the screen.
    pub fn finish(self) -> Result<Vec<String>> {
        if self.schedule != self.stored {
            storage::save_schedule(self.conn, &self.schedule)?;
        }
        Ok(self.dismissed)
    }

    pub fn today(&self) -> Date {
        self.now.date()
    }

    pub fn profile(&self) -> Result<Profile> {
        storage::profile(self.conn).map(|(profile, _)| profile)
    }

    pub fn preferences(&self) -> Result<Preferences> {
        storage::preferences(self.conn).map(|(preferences, _)| preferences)
    }

    pub fn flags(&self) -> Result<Flags> {
        storage::preferences(self.conn).map(|(_, flags)| flags)
    }

    pub fn goal(&self) -> Result<Option<Goal>> {
        storage::goal_for(self.conn, self.today())
    }

    /// Goal id and volume, when reminders may be sent for it. The goal is checked again because the
    /// waking hours may have changed since it was saved, before the day it starts.
    pub(crate) fn reminder_goal(&self) -> Result<Option<(String, u32)>> {
        let profile = self.profile()?;
        if !hydration::may_remind(&profile) {
            return Ok(None);
        }
        let Some((id, pure_ml)) = self.goal()?.and_then(|goal| Some((goal.id, goal.pure_ml?)))
        else {
            return Ok(None);
        };
        let volume = GoalInput::Manual { pure_ml };
        let safe = hydration::resolve_goal(&profile, &self.preferences()?, &volume).is_ok();
        Ok(safe.then_some((id, pure_ml)))
    }

    /// Runs on every pass, so it reads today only.
    fn today_stats(&self) -> Result<DayStats> {
        let today = self.today();
        let sums = storage::sums(self.conn, today, today)?;
        let goal_ml = self.goal()?.and_then(|goal| goal.pure_ml);
        Ok(day_stats(today, &sums, goal_ml))
    }

    /// Whether today's pure water reached today's goal.
    pub fn goal_met(&self) -> Result<bool> {
        Ok(self.today_stats()?.met)
    }

    pub(crate) fn zoned(&self, at: Ms) -> Result<ZonedDateTime> {
        let instant = Timestamp::from_millisecond(at).map_err(|_| ErrorCode::Internal)?;
        Ok(instant.to_zoned_datetime(self.now.time_zone().clone()))
    }

    // ------------------------------------------------------------ clock

    /// Applies everything that time alone changes. Runs first in every operation and tick, because
    /// the computer may have been off for days and either can be the first to notice.
    ///
    /// `seen` is the instant and zone of the last pass, or `None` for the first one after opening.
    pub fn catch_up(
        &mut self,
        seen: Option<&(Ms, TimeZone)>,
        idle: impl FnOnce() -> Option<Duration>,
    ) -> Result<()> {
        let moved_back = seen.is_some_and(|(at, _)| self.now_ms < at - DRIFT_MS);
        let gap = moved_back || seen.is_some_and(|(at, _)| self.now_ms - at > GAP_MS);
        if moved_back {
            self.breaks.rewind(self.now_ms);
        }
        if gap {
            self.breaks.interrupt(&mut self.dismissed);
        }
        let new_day = self.schedule.day != self.today();
        let preferences = self.preferences()?;

        if let Some(open) = storage::open_notice(self.conn)? {
            self.settle(&open, gap || new_day, &preferences, idle)?;
        }
        if new_day {
            self.breaks.new_day();
            self.set_tone(Tone::start_of_day(preferences.initial_level));
            self.schedule.day = self.today();
        }
        let flags = self.flags()?;
        if flags.paused_until_ms.is_some_and(|end| end <= self.now_ms) {
            storage::save_flags(
                self.conn,
                Flags {
                    paused_until_ms: None,
                    ..flags
                },
            )?;
        }

        // A point that is due right now belongs to the tick, unless the computer slept through it.
        let due = self.schedule.due_ms;
        let pending = due.is_some_and(|due| due <= self.now_ms);
        let regular = self.schedule.due_kind == NoticeKind::Normal;
        let stale = match seen {
            // How long the app was closed is unknown, so only the lateness of the point counts.
            // A later one is planned again, because the zone may have changed meanwhile.
            None => due.is_some_and(|due| self.is_late(due)) || (regular && !pending),
            Some((_, zone)) => {
                moved_back
                    || (gap && pending)
                    || (regular && (zone != self.now.time_zone() || (new_day && !pending)))
            }
        };
        if stale || (new_day && self.breaks.water_wait.is_some()) {
            self.plan()?;
        }
        Ok(())
    }

    fn is_late(&self, due: Ms) -> bool {
        self.now_ms - due > LATE_SECS * 1_000
    }

    /// Decides what time did to the open reminder.
    fn settle(
        &mut self,
        open: &NoticeRow,
        interrupted: bool,
        preferences: &Preferences,
        idle: impl FnOnce() -> Option<Duration>,
    ) -> Result<()> {
        let deadline = open.deadline_ms.unwrap_or(open.notice.attempted_ms);
        let asleep = !schedule::is_awake(&self.zoned(deadline.min(self.now_ms))?, preferences);
        if interrupted || asleep {
            self.answer(&open.notice.id, NoticeResponse::Cancelled)
        } else if self.now_ms <= deadline {
            // Up to and including the deadline, the answer still belongs to the user.
            Ok(())
        } else if open.notice.status == NoticeStatus::Reserved {
            // Showing it never finished, so its silence says nothing about the user.
            storage::finish(self.conn, &open.notice.id, NoticeStatus::Unknown)
        } else {
            // Only expiry needs a fresh reading when a command beats the next tick.
            let elapsed =
                Duration::from_millis((self.now_ms - open.notice.attempted_ms).unsigned_abs());
            let response = if idle().is_some_and(|idle| idle >= elapsed) {
                NoticeResponse::Cancelled
            } else {
                self.set_tone(self.tone().after_ignored());
                NoticeResponse::Ignored
            };
            // Keep either notice on screen so a late press can still log.
            storage::answer(self.conn, &open.notice.id, response, self.now_ms)?;
            Ok(())
        }
    }

    /// Time until something can change on its own, at most 30 s.
    pub fn wait(&self) -> Result<Duration> {
        let deadline = storage::open_notice(self.conn)?.and_then(|open| open.deadline_ms);
        let next = [
            self.water_due_time()?
                .filter(|_| self.breaks.water_wait.is_none()),
            match self.breaks.water_wait {
                Some(WaterWait::InputUntil(end)) => Some(end),
                _ => None,
            },
            deadline.map(|at| at + 1),
            self.flags()?.paused_until_ms,
            self.breaks.deadline(),
            self.breaks.next_wake(self.now_ms),
            self.breaks.input_wait.then_some(self.now_ms + 2_000),
        ]
        .into_iter()
        .flatten()
        .map(|at| at - self.now_ms)
        .min()
        .unwrap_or(MAX_WAIT_MS)
        .clamp(0, MAX_WAIT_MS);
        Ok(Duration::from_millis(next.unsigned_abs()))
    }

    // ------------------------------------------------------------ planning

    /// Plans the next regular reminder from what is stored. Drops a pending snooze.
    pub fn plan(&mut self) -> Result<()> {
        self.plan_from(None)
    }

    fn plan_from(&mut self, earliest_ms: Option<Ms>) -> Result<()> {
        self.breaks.water_wait = None;
        self.schedule.due_kind = NoticeKind::Normal;
        self.schedule.due_ms = None;
        let flags = self.flags()?;
        let Some((_, goal_ml)) = self.reminder_goal()?.filter(|_| !flags.paused_forever) else {
            return Ok(());
        };
        let preferences = self.preferences()?;
        let interval = i64::from(schedule::interval_at(&self.now, &preferences, goal_ml));
        let tomorrow = if self.goal_met()? {
            Some(self.start_of_tomorrow()?)
        } else {
            None
        };
        let half = interval / 2 * MINUTE_MS;
        // One held while the person was away or typing went out late. The next point may be minutes
        // away, so it also keeps half an interval from the moment that one was shown.
        let shown_late = storage::slots_and_attempts(
            self.conn,
            self.now_ms - half,
            self.now_ms + interval * MINUTE_MS,
        )?
        .into_iter()
        .filter(|(slot, at)| at - slot.as_millisecond() > LATE_SECS * 1_000)
        .map(|(_, at)| at.min(self.now_ms) + half)
        .max();
        let not_before = [
            earliest_ms,
            shown_late,
            flags.paused_until_ms,
            storage::last_live_entry(self.conn, self.now_ms)?.map(|at| at + half),
            // The planned slot, not the attempt: a reminder shown 1 s late must not skip a point.
            // One a little ahead was left by a clock moved back, and counts as just made.
            storage::last_normal_slot(self.conn, self.now_ms + interval * MINUTE_MS)?
                .map(|slot| slot.as_millisecond().min(self.now_ms) + interval * MINUTE_MS),
            tomorrow,
        ]
        .into_iter()
        .flatten()
        .max()
        .map(Timestamp::from_millisecond)
        .transpose()
        .map_err(|_| ErrorCode::Internal)?;
        self.schedule.due_ms = schedule::next_point(&self.now, &preferences, goal_ml, not_before)
            .map(Timestamp::as_millisecond);
        Ok(())
    }

    fn start_of_tomorrow(&self) -> Result<Ms> {
        self.today()
            .tomorrow()
            .and_then(|day| day.to_zoned_datetime(self.now.time_zone().clone()))
            .map(|start| start.timestamp().as_millisecond())
            .map_err(|_| ErrorCode::Internal)
    }

    /// Call after past entries, edits and deletions. Those never touch tone or an open reminder,
    /// except when they change whether the goal is met.
    pub fn totals_changed(&mut self, was_met: bool) -> Result<()> {
        let met = self.goal_met()?;
        if met && !was_met {
            self.cancel_open()?;
        }
        let waiting = self.schedule.due_ms.is_some_and(|due| due > self.now_ms);
        if met != was_met || (waiting && self.schedule.due_kind == NoticeKind::Normal) {
            self.plan()?;
        }
        Ok(())
    }

    /// Moves the next reminder to `due_ms` as a snooze. One that would fall in sleep time is dropped.
    pub fn plan_snooze(&mut self, due_ms: Ms) -> Result<()> {
        if schedule::is_awake(&self.zoned(due_ms)?, &self.preferences()?) {
            self.breaks.water_wait = None;
            self.schedule.due_ms = Some(due_ms);
            self.schedule.due_kind = NoticeKind::Snooze;
            Ok(())
        } else {
            // Not before the refused time, or the point the user asked to delay would come back.
            self.plan_from(Some(due_ms))
        }
    }

    // ------------------------------------------------------------ reminders

    fn tone(&self) -> Tone {
        Tone {
            level: self.schedule.level,
            ignored: self.schedule.ignored,
        }
    }

    pub fn set_tone(&mut self, tone: Tone) {
        self.schedule.level = tone.level;
        self.schedule.ignored = tone.ignored;
    }

    pub fn soften(&mut self) {
        self.set_tone(self.tone().after_live_entry());
    }

    pub fn answer(&mut self, id: &str, response: NoticeResponse) -> Result<()> {
        storage::answer(self.conn, id, response, self.now_ms)?;
        self.dismissed.push(id.to_owned());
        Ok(())
    }

    pub fn cancel_open(&mut self) -> Result<()> {
        while let Some(open) = storage::open_notice(self.conn)? {
            self.answer(&open.notice.id, NoticeResponse::Cancelled)?;
        }
        Ok(())
    }

    /// Keeps a newly introduced water point outside a break's cooldown.
    fn water_due_time(&self) -> Result<Option<Ms>> {
        let Some(due) = self.schedule.due_ms else {
            return Ok(None);
        };
        if self.preferences()?.water_alert != Alert::Notify {
            return Ok(Some(due));
        }
        Ok(Some(due.max(
            self.breaks.protected_until(self.now_ms).unwrap_or(due),
        )))
    }

    /// Reserves due water and plans the next point in the same transaction.
    pub fn take_due(&mut self) -> Result<Option<Reminder>> {
        let Some(effective) = self.water_due_time()?.filter(|&due| due <= self.now_ms) else {
            return Ok(None);
        };
        let Some(due) = self.schedule.due_ms else {
            return Ok(None);
        };
        let preferences = self.preferences()?;
        let alert = preferences.water_alert;
        if alert != Alert::Notify {
            self.breaks.water_due = alert == Alert::Quiet
                && !self.is_late(due)
                && self.reminder_goal()?.is_some()
                && self.hold()?.is_none();
            self.plan()?;
            return Ok(None);
        }
        let waiting = self.breaks.water_wait.is_some();
        if (!waiting && self.is_late(effective)) || !schedule::is_awake(&self.now, &preferences) {
            self.plan()?;
            return Ok(None);
        }
        // Before holding: a point that fails a gate now must not come back when the gate opens.
        let Some((goal_id, _)) = self.reminder_goal()? else {
            self.plan()?;
            return Ok(None);
        };
        if !self.may_send()? {
            self.plan()?;
            return Ok(None);
        }
        let typing = self
            .breaks
            .idle
            .is_some_and(|idle| idle < crate::breaks::INPUT_GAP);
        // Keep the original slot in storage. A return takes priority over typing.
        let end = effective + 5 * MINUTE_MS;
        if self.breaks.away {
            self.breaks.water_wait = Some(WaterWait::Away);
            return Ok(None);
        }
        if typing
            && self.schedule.due_kind == NoticeKind::Normal
            && self.now_ms < end
            && self.breaks.water_wait != Some(WaterWait::Away)
        {
            self.breaks.water_wait = Some(WaterWait::InputUntil(end));
            return Ok(None);
        }
        if waiting {
            // Drop it only for the reminder that would really come next: a grid point can be near
            // and still be skipped.
            let kind = self.schedule.due_kind;
            self.plan()?;
            if self
                .schedule
                .due_ms
                .is_some_and(|next| next - self.now_ms < schedule::COOLDOWN_MIN * MINUTE_MS)
            {
                return Ok(None);
            }
            self.schedule.due_ms = Some(due);
            self.schedule.due_kind = kind;
        }
        let reminder = self.reserve_due(due, goal_id)?;
        self.plan()?;
        Ok(reminder)
    }

    fn may_send(&self) -> Result<bool> {
        // Attempts up to an hour ahead were left by a clock moved back. The core rule takes them as
        // just made, because the real time since then is unknown.
        let from = self.now_ms - HOUR_MS + JITTER_MS;
        let attempts = storage::attempts(self.conn, from, self.now_ms + HOUR_MS)?
            .into_iter()
            .map(Timestamp::from_millisecond)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| ErrorCode::Internal)?;
        // The user asked for a snooze and was told its time, so only the last attempt counts.
        let counted = if self.schedule.due_kind == NoticeKind::Snooze {
            attempts.iter().max().map_or(&[][..], std::slice::from_ref)
        } else {
            &attempts
        };
        Ok(self.hold()?.is_none()
            && schedule::may_attempt(self.now.timestamp(), counted)
            && storage::open_notice(self.conn)?.is_none())
    }

    fn reserve_due(&self, due: Ms, goal_id: String) -> Result<Option<Reminder>> {
        let slot = Timestamp::from_millisecond(due).map_err(|_| ErrorCode::Internal)?;
        let kind = self.schedule.due_kind;
        let row = NoticeRow {
            notice: self.new_notice(kind, due)?,
            slot: slot.to_string(),
            goal_id: Some(goal_id),
            day: self.today(),
            deadline_ms: Some(self.now_ms + ANSWER_MIN * MINUTE_MS),
        };
        self.reserve(row)
    }

    /// A test skips the gates and has no deadline, so it never counts as ignored.
    pub fn reserve_test(&self) -> Result<Reminder> {
        let notice = self.new_notice(NoticeKind::Test, self.now_ms)?;
        let row = NoticeRow {
            slot: format!("test:{}", notice.id),
            notice,
            goal_id: None,
            day: self.today(),
            deadline_ms: None,
        };
        self.reserve(row)?.ok_or(ErrorCode::Internal)
    }

    /// `None` when the slot was already used, which happens after the clock moves back.
    fn reserve(&self, row: NoticeRow) -> Result<Option<Reminder>> {
        if !storage::insert_notice(self.conn, &row)? {
            return Ok(None);
        }
        let preferences = self.preferences()?;
        Ok(Some(Reminder {
            notice_id: row.notice.id,
            locale: self.locale(&preferences),
            message_id: row.notice.message_id,
            action: crate::ReminderAction::Log(preferences.quick_ml),
            quick_ml: preferences.quick_ml,
            snooze_min: preferences.snooze_min,
            can_snooze: row.notice.kind != NoticeKind::Snooze,
            sound: preferences.sound,
        }))
    }

    fn new_notice(&self, kind: NoticeKind, slot_ms: Ms) -> Result<Notice> {
        let recent = storage::recent_messages(self.conn)?;
        let Tone { level, ignored } = self.tone();
        Ok(Notice {
            id: uuid::Uuid::new_v4().to_string(),
            kind,
            attempted_ms: self.now_ms,
            level,
            message_id: tone::pick_notice(level, ignored, &recent, seed(slot_ms)).to_owned(),
            status: NoticeStatus::Reserved,
            response: None,
            resolved_ms: None,
        })
    }

    /// Records what the system said. A reminder answered or erased while it was being shown is
    /// taken off the screen, because the earlier dismissal found nothing to remove.
    pub fn record_shown(&mut self, id: &str, status: NoticeStatus) -> Result<Option<Notice>> {
        storage::finish(self.conn, id, status)?;
        let notice = storage::notice(self.conn, id)?.map(|row| row.notice);
        let current = notice
            .as_ref()
            .is_some_and(|notice| notice.response.is_none());
        if status == NoticeStatus::Accepted
            && !current
            && !self.dismissed.iter().any(|seen| seen == id)
        {
            self.dismissed.push(id.to_owned());
        }
        Ok(notice)
    }

    // ------------------------------------------------------------ views

    /// Why no reminder would be sent now, in the order of the gates.
    pub(crate) fn hold(&self) -> Result<Option<Hold>> {
        let (preferences, flags) = storage::preferences(self.conn)?;
        Ok(if self.goal_met()? {
            Some(Hold::GoalMet)
        } else if flags.paused_forever || flags.paused_until_ms.is_some() {
            Some(Hold::Paused)
        } else if !schedule::is_awake(&self.now, &preferences) {
            Some(if schedule::is_day_off(&self.now, &preferences) {
                Hold::DayOff
            } else {
                Hold::Asleep
            })
        } else if storage::volume_between(self.conn, self.now_ms - HOUR_MS, self.now_ms)?
            >= MAX_ML_PER_HOUR
        {
            Some(Hold::TooFast)
        } else {
            None
        })
    }

    pub(crate) fn locale(&self, preferences: &Preferences) -> Locale {
        i18n::resolve_locale(preferences.language, self.languages)
    }

    /// One item per day, both ends included, oldest first.
    pub fn day_series(&self, from: Date, to: Date) -> Result<Vec<DayStats>> {
        let sums = storage::sums(self.conn, from, to)?;
        let goals = storage::goals(self.conn)?;
        let mut sums = sums.as_slice();
        let mut goals = goals.iter().peekable();
        let mut goal_ml = None;
        let mut days = Vec::new();
        let mut next = Some(from);
        while let Some(day) = next.filter(|&day| day <= to) {
            while let Some(goal) = goals.next_if(|goal| goal.effective_day <= day) {
                goal_ml = goal.pure_ml;
            }
            let (of_day, later) = sums.split_at(sums.partition_point(|sum| sum.day <= day));
            days.push(day_stats(day, of_day, goal_ml));
            sums = later;
            next = day.tomorrow().ok();
        }
        Ok(days)
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        let (preferences, flags) = storage::preferences(self.conn)?;
        let today = self.today_stats()?;
        let mode = hydration::mode(&self.profile()?, today.goal_ml);
        let paused = flags.paused_forever || flags.paused_until_ms.is_some();
        let mut snapshot = Snapshot {
            day: today.day,
            pure_ml: today.pure_ml,
            other_ml: today.other_ml,
            interval_min: today
                .goal_ml
                .filter(|_| mode == Mode::Active && !schedule::is_day_off(&self.now, &preferences))
                .map(|goal| schedule::interval_at(&self.now, &preferences, goal)),
            goal_ml: today.goal_ml.filter(|_| mode != Mode::Passive),
            mode,
            hold: if mode == Mode::Active {
                self.hold()?
            } else {
                // Without water reminders, a pause still holds the breaks.
                (paused
                    && BreakKind::PRIORITY
                        .into_iter()
                        .any(|kind| preferences.breaks.get(kind).alert != Alert::Off))
                .then_some(Hold::Paused)
            },
            // The plan goes on while water is off, but nothing will be sent at that time.
            next_ms: if preferences.water_alert == Alert::Off {
                None
            } else {
                match self.breaks.water_wait {
                    // Nobody knows when the person comes back.
                    Some(WaterWait::Away) => None,
                    // The latest it can arrive. It is still planned, and can still be snoozed.
                    Some(WaterWait::InputUntil(end)) => Some(end),
                    None => self.water_due_time()?,
                }
                .filter(|&at| at >= self.now_ms)
            },
            paused: paused.then_some(Paused {
                until_ms: flags.paused_until_ms,
            }),
            level: self.schedule.level,
            ignored: self.schedule.ignored,
            message_id: String::new(),
            open_notice_id: storage::open_notice(self.conn)?.map(|open| open.notice.id),
            water_due_now: self.breaks.water_due,
            next_break: self.breaks.next(self.now_ms),
            open_break: self.breaks.open(),
            quick_ml: preferences.quick_ml,
            snooze_min: preferences.snooze_min,
            break_sound: preferences.break_sound,
            onboarded: flags.onboarded,
            available_update: self
                .conn
                .query_row("SELECT available FROM updates", [], |row| {
                    row.get::<_, Option<String>>(0)
                })
                .map_err(|_| ErrorCode::Internal)?
                .filter(|v| {
                    crate::version_number(v) > crate::version_number(env!("CARGO_PKG_VERSION"))
                }),
            locale: self.locale(&preferences),
            theme: preferences.theme,
        };
        snapshot.message_id = tone::pick_widget_line(&snapshot).to_owned();
        Ok(snapshot)
    }
}

/// `sums` holds the totals of `day` only.
fn day_stats(day: Date, sums: &[DaySum], goal_ml: Option<u32>) -> DayStats {
    let of = |kind| {
        sums.iter()
            .find(|sum| sum.kind == kind)
            .map_or(0, |sum| sum.ml)
    };
    statistics::day_stats(day, of(Kind::Water), of(Kind::Other), goal_ml)
}

/// Slots are hours apart, so their raw value modulo a small number is almost always the same.
/// This is the SplitMix64 finalizer.
fn seed(slot_ms: Ms) -> u64 {
    let mut mixed = slot_ms.unsigned_abs();
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}
