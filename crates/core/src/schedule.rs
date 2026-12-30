//! When reminders happen. See docs/NOTIFICATION_ENGINE.md.
use crate::Preferences;
use jiff::{
    Timestamp, ZonedDateTime,
    civil::Date,
    tz::{AmbiguousOffset, TimeZone},
};

/// Minimum minutes between any two attempts.
pub const COOLDOWN_MIN: i64 = 10;
pub const MAX_ATTEMPTS_PER_HOUR: usize = 2;
/// Minutes an accepted reminder waits for an answer.
pub const ANSWER_MIN: i64 = 10;
/// A point later than this many seconds is missed.
pub const LATE_SECS: i64 = 60;

const DAY_MIN: u32 = 1440;
const MINUTE_NS: i128 = 60_000_000_000;

/// Length of the local waking window, including windows that cross midnight.
pub fn waking_min(preferences: &Preferences) -> u32 {
    if preferences.wake_min >= DAY_MIN || preferences.sleep_min >= DAY_MIN {
        return 0;
    }
    (DAY_MIN + preferences.sleep_min - preferences.wake_min) % DAY_MIN
}

pub fn interval_min(preferences: &Preferences, goal_ml: u32) -> u32 {
    let reminders = goal_ml.div_ceil(preferences.quick_ml.max(1)).max(1);
    waking_min(preferences).div_ceil(reminders).max(30)
}

/// Whether now is in the resolved [wake, sleep) window.
pub fn is_awake(now: &ZonedDateTime, preferences: &Preferences) -> bool {
    let zone = now.time_zone();
    let wake = preferences.wake_min;
    let window = waking_min(preferences);
    if window == 0 {
        return false;
    }
    let sleep = wake + window;
    let instant = now.timestamp();
    [now.date().yesterday().ok(), Some(now.date())]
        .into_iter()
        .flatten()
        .any(|day| {
            first_wall_point(day, wake..sleep, zone).is_some_and(|start| {
                // A bedtime in a gap ends the window at the first existing minute.
                start <= instant
                    && first_wall_point(day, sleep..sleep + DAY_MIN + 1, zone)
                        .is_some_and(|end| instant < end)
            })
        })
}

fn first_wall_point(
    day: Date,
    minutes: std::ops::Range<u32>,
    zone: &TimeZone,
) -> Option<Timestamp> {
    minutes
        .into_iter()
        .find_map(|minute| wall_point(day, minute, zone))
}

fn wall_point(day: Date, minute: u32, zone: &TimeZone) -> Option<Timestamp> {
    let day = (0..minute / DAY_MIN).try_fold(day, |day, _| day.tomorrow().ok())?;
    let minute = minute % DAY_MIN;
    let civil = day.at((minute / 60) as i8, (minute % 60) as i8, 0, 0);
    let point = zone.to_ambiguous_timestamp(civil);
    if matches!(point.offset(), AmbiguousOffset::Gap { .. }) {
        return None;
    }
    point.earlier().ok()
}

/// The first wake instant strictly after now.
pub fn next_wake(now: &ZonedDateTime, preferences: &Preferences) -> Timestamp {
    let wake = preferences.wake_min;
    let window = waking_min(preferences);
    if window == 0 {
        return Timestamp::MAX;
    }
    let first_day = now.date().yesterday().unwrap_or(now.date());
    std::iter::successors(Some(first_day), |day| day.tomorrow().ok())
        .take(6)
        .find_map(|day| {
            // A wake in a gap starts at the first existing minute inside its window.
            first_wall_point(day, wake..wake + window, now.time_zone())
                .filter(|&point| point > now.timestamp())
        })
        .unwrap_or(Timestamp::MAX)
}

/// First grid point strictly after now and at or after the optional lower bound.
pub fn next_point(
    now: &ZonedDateTime,
    preferences: &Preferences,
    goal_ml: u32,
    not_before: Option<Timestamp>,
) -> Option<Timestamp> {
    let window = waking_min(preferences);
    if window == 0 || goal_ml == 0 || preferences.quick_ml == 0 {
        return None;
    }
    let interval = interval_min(preferences, goal_ml);
    let threshold = not_before.map_or(now.timestamp(), |bound| bound.max(now.timestamp()));
    let zone = now.time_zone();
    let day = zone.to_datetime(threshold).date();
    let first_day = day.yesterday().unwrap_or(day);
    std::iter::successors(Some(first_day), |day| day.tomorrow().ok())
        .take(5)
        .flat_map(|day| {
            (interval / 2..window)
                .step_by(interval as usize)
                .filter_map(move |offset| wall_point(day, preferences.wake_min + offset, zone))
        })
        .filter(|&point| point > now.timestamp() && point >= threshold)
        .min()
}

pub fn may_attempt(now: Timestamp, attempts: &[Timestamp]) -> bool {
    let hour = 60 * MINUTE_NS;
    let mut recent = 0;
    for attempt in attempts {
        let elapsed = now.as_nanosecond() - attempt.as_nanosecond();
        if elapsed < -hour || elapsed >= hour {
            continue;
        }
        if elapsed < i128::from(COOLDOWN_MIN) * MINUTE_NS {
            return false;
        }
        recent += 1;
        if recent >= MAX_ATTEMPTS_PER_HOUR {
            return false;
        }
    }
    true
}
