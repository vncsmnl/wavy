//! Escalation and choice of message.
use crate::{Hold, Mode, Snapshot};

pub const MAX_IGNORED: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tone {
    pub level: u8,
    pub ignored: u8,
}

impl Tone {
    pub fn start_of_day(initial_level: u8) -> Self {
        Self {
            level: initial_level.clamp(1, 4),
            ignored: 0,
        }
    }

    #[must_use]
    /// Only the first four ignored reminders of the day affect tone.
    pub fn after_ignored(self) -> Self {
        if self.ignored >= MAX_IGNORED {
            return self;
        }
        Self {
            level: self.level.saturating_add(1).min(4),
            ignored: self.ignored + 1,
        }
    }

    #[must_use]
    pub fn after_live_entry(self) -> Self {
        Self {
            level: self.level.saturating_sub(1).max(1),
            ..self
        }
    }
}

const NOTICES: [&[&str]; 4] = [
    &[
        "notice.1.1",
        "notice.1.2",
        "notice.1.3",
        "notice.1.4",
        "notice.1.5",
        "notice.1.6",
        "notice.1.7.missed",
        "notice.1.8.missed",
    ],
    &[
        "notice.2.1.missed",
        "notice.2.2",
        "notice.2.3",
        "notice.2.4",
        "notice.2.5",
        "notice.2.6",
        "notice.2.7.missed",
        "notice.2.8.missed",
    ],
    &[
        "notice.3.1",
        "notice.3.2",
        "notice.3.3",
        "notice.3.4.missed",
        "notice.3.5",
        "notice.3.6",
        "notice.3.7.missed",
        "notice.3.8",
    ],
    &[
        "notice.4.1.missed",
        "notice.4.2",
        "notice.4.3",
        "notice.4.4",
        "notice.4.5",
        "notice.4.6",
        "notice.4.7.missed",
        "notice.4.8",
    ],
];
const NORMAL: &[&str] = &[
    "widget.normal.1",
    "widget.normal.2",
    "widget.normal.3",
    "widget.normal.4",
    "widget.normal.5",
    "widget.normal.6",
];
const IGNORED: &[&str] = &[
    "widget.ignored.1",
    "widget.ignored.2",
    "widget.ignored.3",
    "widget.ignored.4",
];
const GOAL_MET: &[&str] = &["widget.goalMet.1", "widget.goalMet.2"];
const PAUSED: &[&str] = &["widget.paused.1", "widget.paused.2"];
const ASLEEP: &[&str] = &["widget.asleep.1", "widget.asleep.2"];
const DAY_OFF: &[&str] = &["widget.dayOff.1", "widget.dayOff.2"];
const ZERO: &[&str] = &["widget.zero.1", "widget.zero.2"];
const NO_GOAL: &[&str] = &["widget.noGoal.1", "widget.noGoal.2"];
const PASSIVE: &[&str] = &["widget.passive.1", "widget.passive.2"];
const TOO_FAST: &[&str] = &["widget.tooFast.1", "widget.tooFast.2"];

/// Chooses a reminder key, excluding up to three recent keys in newest-first order.
pub fn pick_notice(level: u8, ignored: u8, recent: &[String], seed: u64) -> &'static str {
    let pool = NOTICES[usize::from(level.clamp(1, 4) - 1)];
    let eligible = pool
        .iter()
        .copied()
        .filter(|key| ignored > 0 || !key.ends_with(".missed"));
    let recent = &recent[..recent.len().min(3)];
    let fresh = eligible
        .clone()
        .filter(|key| !recent.iter().any(|shown| shown == key));
    let count = fresh.clone().count() as u64;
    if count > 0 {
        return fresh
            .into_iter()
            .nth((seed % count) as usize)
            .unwrap_or(pool[0]);
    }
    let count = eligible.clone().count() as u64;
    eligible
        .into_iter()
        .nth((seed % count) as usize)
        .unwrap_or(pool[0])
}

pub fn pick_widget_line(snapshot: &Snapshot) -> &'static str {
    let pool = match (snapshot.mode, snapshot.hold) {
        (Mode::Passive, _) => PASSIVE,
        (Mode::NoGoal, _) => NO_GOAL,
        (_, Some(Hold::GoalMet)) => GOAL_MET,
        (_, Some(Hold::Paused)) => PAUSED,
        (_, Some(Hold::Asleep)) => ASLEEP,
        (_, Some(Hold::DayOff)) => DAY_OFF,
        (_, Some(Hold::TooFast)) => TOO_FAST,
        _ if snapshot.ignored > 0 => IGNORED,
        _ if snapshot.pure_ml == 0 && snapshot.other_ml == 0 => ZERO,
        _ => NORMAL,
    };
    let day = i64::from(snapshot.day.year()) * 366 + i64::from(snapshot.day.day_of_year());
    // Use buckets of different sizes so repeated quick logs rotate the line.
    let seed = day
        + i64::from(snapshot.pure_ml / 10)
        + i64::from(snapshot.pure_ml / 100)
        + i64::from(snapshot.ignored);
    pool[seed.rem_euclid(pool.len() as i64) as usize]
}

pub fn all_keys() -> Vec<&'static str> {
    NOTICES
        .into_iter()
        .chain([
            NORMAL, IGNORED, GOAL_MET, PAUSED, ASLEEP, DAY_OFF, ZERO, NO_GOAL, PASSIVE, TOO_FAST,
        ])
        .flatten()
        .copied()
        .collect()
}
