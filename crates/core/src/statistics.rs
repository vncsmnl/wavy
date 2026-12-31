//! Streaks and averages over finished days.
use crate::{DayStats, Preferences, schedule};
use jiff::civil::Date;

pub fn day_stats(day: Date, pure_ml: u32, other_ml: u32, goal_ml: Option<u32>) -> DayStats {
    DayStats {
        day,
        pure_ml,
        other_ml,
        goal_ml,
        met: goal_ml.is_some_and(|goal| pure_ml >= goal),
    }
}

/// An unfinished today never breaks the streak. Days without a goal are skipped, and so are unmet
/// days with reminders off.
pub fn streak(days: &[DayStats], preferences: &Preferences) -> u32 {
    let rested = |day: &DayStats| !day.met && !schedule::has_reminders(day.day, preferences);
    days.iter()
        .rev()
        .skip(usize::from(days.last().is_some_and(|today| !today.met)))
        .filter(|day| day.goal_ml.is_some() && !rested(day))
        .take_while(|day| day.met)
        .count() as u32
}

/// Mean logged water across up to seven finished days, rounded to 10 ml.
pub fn average_ml(days: &[DayStats]) -> Option<u32> {
    let count = days.len().saturating_sub(1).min(7) as u64;
    if count == 0 {
        return None;
    }
    let sum: u64 = days
        .iter()
        .rev()
        .skip(1)
        .take(count as usize)
        .map(|day| u64::from(day.pure_ml))
        .sum();
    let rounded = (sum + 5 * count) / (10 * count) * 10;
    Some(u32::try_from(rounded).unwrap_or(u32::MAX / 10 * 10))
}
