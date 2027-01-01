//! When reminders happen. See docs/NOTIFICATION_ENGINE.md.
use crate::{NoticeKind, Preferences, Weekend};
use jiff::{
    Timestamp, ZonedDateTime,
    civil::{Date, Weekday},
    tz::{AmbiguousOffset, TimeZone},
};
use std::ops::Range;

/// Minimum minutes between any two attempts.
pub const COOLDOWN_MIN: i64 = 10;
pub const MAX_ATTEMPTS_PER_HOUR: usize = 2;
/// Minutes an accepted reminder waits for an answer.
pub const ANSWER_MIN: i64 = 10;
/// A point later than this many seconds is missed.
pub const LATE_SECS: i64 = 60;

const DAY_MIN: u32 = 1440;
const MINUTE_NS: i128 = 60_000_000_000;

/// Days looked at from yesterday on. Reaches Monday from a Friday before a silent weekend, with
/// room for a window lost to a clock change.
const LOOKAHEAD: usize = 8;

/// The waking window that starts on `day`, even when it ends on the next one.
struct Window {
    day: Date,
    wake_min: u32,
    length_min: u32,
}

impl Window {
    fn on(day: Date, preferences: &Preferences) -> Option<Self> {
        let weekend = matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday);
        let (wake_min, sleep_min) = match preferences.weekend {
            Weekend::Off if weekend => return None,
            Weekend::Own {
                wake_min,
                sleep_min,
            } if weekend => (wake_min, sleep_min),
            _ => (preferences.wake_min, preferences.sleep_min),
        };
        let length_min = length_min(wake_min, sleep_min);
        (length_min > 0).then_some(Self {
            day,
            wake_min,
            length_min,
        })
    }

    /// The window as instants. A wake in a gap starts at the first existing minute inside it.
    fn span(&self, zone: &TimeZone) -> Option<Range<Timestamp>> {
        let sleep = self.wake_min + self.length_min;
        let start = first_wall_point(self.day, self.wake_min..sleep, zone)?;
        // A bedtime in a gap ends the window at the first existing minute.
        let end = first_wall_point(self.day, sleep..sleep + DAY_MIN + 1, zone)?;
        Some(start..end)
    }

    fn interval_min(&self, preferences: &Preferences, goal_ml: u32) -> u32 {
        spread(self.length_min, preferences, goal_ml)
    }
}

/// Length of a local waking window, including one that crosses midnight.
fn length_min(wake_min: u32, sleep_min: u32) -> u32 {
    if wake_min >= DAY_MIN || sleep_min >= DAY_MIN {
        return 0;
    }
    (DAY_MIN + sleep_min - wake_min) % DAY_MIN
}

/// Waking minutes of each kind of day that has reminders: weekdays, then the weekend.
pub fn waking_min(preferences: &Preferences) -> impl Iterator<Item = u32> {
    let weekend = match preferences.weekend {
        Weekend::Own {
            wake_min,
            sleep_min,
        } => Some(length_min(wake_min, sleep_min)),
        Weekend::Same | Weekend::Off => None,
    };
    std::iter::once(length_min(preferences.wake_min, preferences.sleep_min)).chain(weekend)
}

fn spread(length_min: u32, preferences: &Preferences, goal_ml: u32) -> u32 {
    let reminders = goal_ml.div_ceil(preferences.quick_ml.max(1)).max(1);
    length_min.div_ceil(reminders).max(30)
}

/// The interval on weekdays.
pub fn interval_min(preferences: &Preferences, goal_ml: u32) -> u32 {
    let length = length_min(preferences.wake_min, preferences.sleep_min);
    spread(length, preferences, goal_ml)
}

/// The interval of the window `at` is in, or of the next one.
pub fn interval_at(at: &ZonedDateTime, preferences: &Preferences, goal_ml: u32) -> u32 {
    let now = at.timestamp();
    let mut found = None;
    for (window, span) in windows(at, preferences) {
        if span.start <= now {
            // The hours of two days may overlap. The one that started last wins.
            if now < span.end {
                found = Some(window);
            }
        } else {
            found = found.or(Some(window));
            break;
        }
    }
    found.map_or_else(
        || interval_min(preferences, goal_ml),
        |window| window.interval_min(preferences, goal_ml),
    )
}

fn days_from_yesterday(day: Date) -> impl Iterator<Item = Date> {
    let first = day.yesterday().unwrap_or(day);
    std::iter::successors(Some(first), |day| day.tomorrow().ok()).take(LOOKAHEAD)
}

/// Windows from yesterday's on, in order.
fn windows(
    now: &ZonedDateTime,
    preferences: &Preferences,
) -> impl Iterator<Item = (Window, Range<Timestamp>)> {
    days_from_yesterday(now.date()).filter_map(|day| {
        let window = Window::on(day, preferences)?;
        let span = window.span(now.time_zone())?;
        Some((window, span))
    })
}

/// Whether now is in the resolved [wake, sleep) window.
pub fn is_awake(now: &ZonedDateTime, preferences: &Preferences) -> bool {
    windows(now, preferences)
        .take_while(|(_, span)| span.start <= now.timestamp())
        .any(|(_, span)| now.timestamp() < span.end)
}

/// Whether the silence outside waking hours belongs to a day with reminders off, and not to a
/// night: from the last bedtime before it until midnight at its end.
pub fn is_day_off(now: &ZonedDateTime, preferences: &Preferences) -> bool {
    let today = now.date();
    let off = |day| Window::on(day, preferences).is_none();
    let started = || {
        Window::on(today, preferences)
            .and_then(|window| window.span(now.time_zone()))
            .is_some_and(|span| span.start <= now.timestamp())
    };
    !is_awake(now, preferences) && (off(today) || (today.tomorrow().is_ok_and(off) && started()))
}

/// Whether a waking window starts on this day.
pub fn has_reminders(day: Date, preferences: &Preferences) -> bool {
    Window::on(day, preferences).is_some()
}

fn first_wall_point(day: Date, minutes: Range<u32>, zone: &TimeZone) -> Option<Timestamp> {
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
    windows(now, preferences)
        .map(|(_, span)| span.start)
        .find(|&start| start > now.timestamp())
        .unwrap_or(Timestamp::MAX)
}

/// First grid point strictly after now and at or after the optional lower bound.
pub fn next_point(
    now: &ZonedDateTime,
    preferences: &Preferences,
    goal_ml: u32,
    not_before: Option<Timestamp>,
) -> Option<Timestamp> {
    if goal_ml == 0 || preferences.quick_ml == 0 {
        return None;
    }
    let threshold = not_before.map_or(now.timestamp(), |bound| bound.max(now.timestamp()));
    let zone = now.time_zone();
    days_from_yesterday(zone.to_datetime(threshold).date())
        .filter_map(|day| Window::on(day, preferences))
        .flat_map(|window| {
            let interval = window.interval_min(preferences, goal_ml);
            (interval / 2..window.length_min)
                .step_by(interval as usize)
                .filter_map(move |offset| wall_point(window.day, window.wake_min + offset, zone))
        })
        .filter(|&point| point > now.timestamp() && point >= threshold)
        .min()
}

/// A snooze the user asked for keeps the cooldown but ignores the hourly cap.
pub fn may_attempt(now: Timestamp, kind: NoticeKind, attempts: &[Timestamp]) -> bool {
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
        if kind != NoticeKind::Snooze && recent >= MAX_ATTEMPTS_PER_HOUR {
            return false;
        }
    }
    true
}
