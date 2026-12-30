//! Streaks and averages over finished days.

use jiff::civil::Date;

use crate::DayStats;

/// Builds one day. A day without a goal is never met.
pub fn day_stats(_day: Date, _pure_ml: u32, _other_ml: u32, _goal_ml: Option<u32>) -> DayStats {
    todo!()
}

/// Consecutive met days ending today or yesterday. `days` is oldest first and ends today.
/// Days without a goal are skipped. An unfinished today never breaks the streak.
pub fn streak(_days: &[DayStats]) -> u32 {
    todo!()
}

/// Mean pure water of up to seven finished days, rounded to 10 ml. `days` ends today and starts when tracking started.
pub fn average_ml(_days: &[DayStats]) -> Option<u32> {
    todo!()
}
