//! Profile evaluation and goal rules. See docs/SCIENTIFIC_REFERENCES.md.

use crate::{ErrorCode, Evaluation, GoalInput, Mode, Preferences, Profile};

/// Logged volume in 60 minutes, or goal per waking hour, that stops reminders.
pub const MAX_ML_PER_HOUR: u32 = 700;
/// Largest volume accepted in one entry. A typing guard, not a safe amount.
pub const MAX_ENTRY_ML: u32 = 5_000;
/// Largest goal accepted. A typing guard, not a safe amount.
pub const MAX_GOAL_ML: u32 = 10_000;

/// Explains what can be estimated. `food_ml: None` uses 20% of the total.
pub fn evaluate(
    _profile: &Profile,
    _preferences: &Preferences,
    _food_ml: Option<u32>,
    _drinks_ml: Option<u32>,
) -> Evaluation {
    todo!()
}

/// Whether reminders may ever be sent for this profile: "none of these" answered, and no known age under 18.
pub fn may_remind(_profile: &Profile) -> bool {
    todo!()
}

/// `Passive` when a goal is not allowed, `NoGoal` when none is set.
pub fn mode(_profile: &Profile, _goal_ml: Option<u32>) -> Mode {
    todo!()
}

/// Checks a goal and returns its evaluation figures: (total, food, drinks, pure). `Off` returns all `None`.
pub fn resolve_goal(
    _profile: &Profile,
    _preferences: &Preferences,
    _input: &GoalInput,
) -> Result<ResolvedGoal, ErrorCode> {
    todo!()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResolvedGoal {
    pub total_ml: Option<u32>,
    pub food_ml: Option<u32>,
    pub drinks_ml: Option<u32>,
    pub pure_ml: Option<u32>,
}

pub fn validate_profile(_profile: &Profile) -> Result<(), ErrorCode> {
    todo!()
}

pub fn validate_preferences(_preferences: &Preferences) -> Result<(), ErrorCode> {
    todo!()
}

/// Accepts 1..=MAX_ENTRY_ML.
pub fn validate_volume(_ml: u32) -> Result<(), ErrorCode> {
    todo!()
}
