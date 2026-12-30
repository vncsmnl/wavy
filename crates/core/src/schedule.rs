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

/// Whether the local wall time is in [wake, sleep).
pub fn is_awake(now: &ZonedDateTime, preferences: &Preferences) -> bool {
    let minute = u32::from(now.hour() as u8) * 60 + u32::from(now.minute() as u8);
    let wake = preferences.wake_min % DAY_MIN;
    (DAY_MIN + minute - wake) % DAY_MIN < waking_min(preferences)
}

fn wall_point(day: Date, minute: u32, zone: &TimeZone) -> Option<Timestamp> {
    let day = if minute >= DAY_MIN {
        day.tomorrow().ok()?
    } else {
        day
    };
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
    let wake = preferences.wake_min % DAY_MIN;
    if waking_min(preferences) == 0 {
        return Timestamp::MAX;
    }
    let mut days = std::iter::successors(Some(now.date()), |day| day.tomorrow().ok());
    days.by_ref()
        .take(5)
        .find_map(|day| {
            // A wake in a gap starts at the first existing minute inside its window.
            (wake..wake + waking_min(preferences))
                .find_map(|minute| wall_point(day, minute, now.time_zone()))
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
