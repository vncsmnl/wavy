//! Profile evaluation and goal rules. See docs/SCIENTIFIC_REFERENCES.md.
use crate::{
    Activity, ErrorCode, Evaluation, EvaluationStatus, Goal, GoalInput, Heat, Method, Mode,
    Preferences, Profile, Reason, Screening, Sex, schedule,
};

/// Logged volume in 60 minutes, or goal per waking hour, that stops reminders.
pub const MAX_ML_PER_HOUR: u32 = 700;
/// Largest volume accepted in one entry. A typing guard, not a safe amount.
pub const MAX_ENTRY_ML: u32 = 5_000;
/// Largest goal accepted. A typing guard, not a safe amount.
pub const MAX_GOAL_ML: u32 = 10_000;
const MAX_LABEL_CHARS: usize = 80;

fn blocked_reason(profile: &Profile) -> Option<Reason> {
    if profile.screening == Some(Screening::Yes) {
        Some(Reason::Health)
    } else if profile.age.is_some_and(|age| age < 18) {
        Some(Reason::Underage)
    } else if profile.screening == Some(Screening::Unsure) {
        Some(Reason::Unsure)
    } else {
        None
    }
}

/// Explains what can be estimated. An absent food deduction uses 20% of the total.
pub fn evaluate(
    profile: &Profile,
    preferences: &Preferences,
    food_ml: Option<u32>,
    drinks_ml: Option<u32>,
) -> Evaluation {
    use EvaluationStatus::{Blocked, Complete, Insufficient, Partial};
    let mut result = Evaluation {
        status: Insufficient,
        reason: Reason::MissingData,
        total_ml: None,
        food_ml: None,
        drinks_ml: None,
        pure_ml: None,
        interval_min: None,
    };
    if let Some(reason) = blocked_reason(profile) {
        result.reason = reason;
        if reason != Reason::Unsure {
            result.status = Blocked;
        }
        return result;
    }
    if profile.screening.is_none() {
        result.reason = Reason::NotAsked;
        return result;
    }
    let total: u32 = match profile.sex {
        Some(Sex::Male) => 2500,
        Some(Sex::Female) => 2000,
        None => return result,
    };
    if profile.age.is_none()
        || profile.heat == Heat::Unknown
        || profile.activity == Activity::Unknown
    {
        return result;
    }
    if profile.activity != Activity::Moderate || profile.heat != Heat::Moderate {
        result.reason = Reason::OutsideReference;
        return result;
    }
    let food = food_ml.unwrap_or(total / 5);
    result.total_ml = Some(total);
    result.food_ml = Some(food);
    result.drinks_ml = drinks_ml;
    let Some(drinks) = drinks_ml else {
        result.reason = Reason::MissingDrinks;
        return result;
    };
    let Some(rounded) = total
        .checked_sub(food)
        .and_then(|left| left.checked_sub(drinks))
        .map(|left| (left + 25) / 50 * 50)
        .filter(|&rounded| rounded > 0)
    else {
        result.reason = Reason::NothingLeft;
        return result;
    };
    result.status = if profile.weight_g.is_some() && profile.height_mm.is_some() {
        Complete
    } else {
        Partial
    };
    result.reason = Reason::Ready;
    result.pure_ml = Some(rounded);
    result.interval_min = Some(schedule::interval_min(preferences, rounded));
    result
}

/// Reminders require an affirmative completion of screening and an eligible profile.
pub fn may_remind(profile: &Profile) -> bool {
    profile.screening == Some(Screening::No) && blocked_reason(profile).is_none()
}

pub fn mode(profile: &Profile, goal_ml: Option<u32>) -> Mode {
    if blocked_reason(profile).is_some() {
        Mode::Passive
    } else if goal_ml.is_none() {
        Mode::NoGoal
    } else {
        Mode::Active
    }
}

/// Recomputes estimate inputs and checks the goal against the waking windows.
pub fn resolve_goal(
    profile: &Profile,
    preferences: &Preferences,
    input: &GoalInput,
) -> Result<ResolvedGoal, ErrorCode> {
    let goal = match *input {
        GoalInput::Off => return Ok(ResolvedGoal::default()),
        ref input
            if blocked_reason(profile).is_some()
                || (profile.screening.is_none() && matches!(input, GoalInput::Efsa { .. })) =>
        {
            return Err(ErrorCode::HealthBlocked);
        }
        GoalInput::Manual { pure_ml } => ResolvedGoal {
            pure_ml: Some(pure_ml),
            ..ResolvedGoal::default()
        },
        GoalInput::Efsa { food_ml, drinks_ml } => {
            let result = evaluate(profile, preferences, Some(food_ml), Some(drinks_ml));
            ResolvedGoal {
                total_ml: result.total_ml,
                food_ml: result.food_ml,
                drinks_ml: result.drinks_ml,
                pure_ml: result.pure_ml,
            }
        }
    };
    validate_preferences(preferences)?;
    let pure = goal
        .pure_ml
        .filter(|ml| (1..=MAX_GOAL_ML).contains(ml))
        .ok_or(ErrorCode::InvalidInput)?;
    // The same goal applies every day, so the shortest day decides.
    if schedule::waking_min(preferences).any(|minutes| pure * 60 >= MAX_ML_PER_HOUR * minutes) {
        return Err(ErrorCode::UnsafeGoal);
    }
    Ok(goal)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResolvedGoal {
    pub total_ml: Option<u32>,
    pub food_ml: Option<u32>,
    pub drinks_ml: Option<u32>,
    pub pure_ml: Option<u32>,
}

pub fn validate_profile(profile: &Profile) -> Result<(), ErrorCode> {
    if profile.age.is_some_and(|age| !(1..=120).contains(&age))
        || profile
            .weight_g
            .is_some_and(|weight| !(20_000..=400_000).contains(&weight))
        || profile
            .height_mm
            .is_some_and(|height| !(500..=2600).contains(&height))
        || profile
            .professional_ml
            .is_some_and(|ml| !(1..=MAX_GOAL_ML).contains(&ml))
    {
        return Err(ErrorCode::InvalidInput);
    }
    Ok(())
}

pub fn validate_preferences(preferences: &Preferences) -> Result<(), ErrorCode> {
    if !schedule::waking_min(preferences).all(|minutes| (120..=1320).contains(&minutes))
        || !matches!(preferences.snooze_min, 10 | 15 | 20 | 30)
        || !(1..=4).contains(&preferences.initial_level)
    {
        return Err(ErrorCode::InvalidInput);
    }
    if !preferences.breaks.valid() {
        return Err(ErrorCode::InvalidInput);
    }
    validate_volume(preferences.quick_ml)
}

/// Accepts 1..=MAX_ENTRY_ML.
pub fn validate_volume(ml: u32) -> Result<(), ErrorCode> {
    if (1..=MAX_ENTRY_ML).contains(&ml) {
        Ok(())
    } else {
        Err(ErrorCode::InvalidInput)
    }
}

pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// Trims, and turns an empty label into none.
pub fn clean_label(label: Option<String>) -> Result<Option<String>, ErrorCode> {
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
