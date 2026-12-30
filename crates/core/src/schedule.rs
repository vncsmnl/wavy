//! When reminders happen. See docs/NOTIFICATION_ENGINE.md.

use jiff::{Timestamp, ZonedDateTime};

use crate::Preferences;

/// Minimum minutes between any two attempts.
pub const COOLDOWN_MIN: i64 = 10;
pub const MAX_ATTEMPTS_PER_HOUR: usize = 2;
/// Minutes an accepted reminder waits for an answer.
pub const ANSWER_MIN: i64 = 10;
/// A point later than this many seconds is missed, not sent.
pub const LATE_SECS: i64 = 60;

/// Length of the waking window in minutes. Handles windows that cross midnight.
pub fn waking_min(_preferences: &Preferences) -> u32 {
    todo!()
}

/// Minutes between reminders: `max(30, ceil(W / ceil(G / Q)))`.
pub fn interval_min(_preferences: &Preferences, _goal_ml: u32) -> u32 {
    todo!()
}

/// Whether `now` is in `[wake, sleep)`, local time.
pub fn is_awake(_now: &ZonedDateTime, _preferences: &Preferences) -> bool {
    todo!()
}

/// The first wake instant strictly after `now`.
pub fn next_wake(_now: &ZonedDateTime, _preferences: &Preferences) -> Timestamp {
    todo!()
}

/// First grid point strictly after `now` and not before `not_before`, in `now`'s zone.
/// May be in a later waking window. Skips clock-change hours that do not exist.
pub fn next_point(
    _now: &ZonedDateTime,
    _preferences: &Preferences,
    _goal_ml: u32,
    _not_before: Option<Timestamp>,
) -> Option<Timestamp> {
    todo!()
}

/// Whether the cooldown and hourly limit allow an attempt at `now`. `attempts` may be in any order.
pub fn may_attempt(_now: Timestamp, _attempts: &[Timestamp]) -> bool {
    todo!()
}
