//! Types shared by the backend and the interface.
//! `src/shared/contract.ts` mirrors this file; `tests/contract.rs` keeps both in step.

use crate::{BreakPreferences, NextBreak, OpenBreak};
use jiff::civil::Date;

use serde::{Deserialize, Serialize};

/// UTC milliseconds since the Unix epoch.
pub type Ms = i64;

macro_rules! text_enum {
    ($(#[$m:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name { $(#[serde(rename = $text)] $variant),+ }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            /// The text used in JSON and in the database.
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
        }

        impl std::str::FromStr for $name {
            type Err = crate::ErrorCode;
            fn from_str(text: &str) -> Result<Self, Self::Err> {
                match text { $($text => Ok(Self::$variant),)+ _ => Err(crate::ErrorCode::InvalidInput) }
            }
        }
    };
}

text_enum!(Alert { Off = "off", Quiet = "quiet", Notify = "notify" });
text_enum!(Kind { Water = "water", Other = "other" });
text_enum!(Sex { Male = "m", Female = "f" });
text_enum!(Activity { Low = "low", Moderate = "moderate", High = "high", Unknown = "unknown" });
text_enum!(Heat { Moderate = "moderate", Hot = "hot", Cold = "cold", Unknown = "unknown" });
text_enum!(Screening { Yes = "yes", No = "no", Unsure = "unsure" });
text_enum!(Language { System = "system", PtBr = "pt-BR", En = "en" });
text_enum!(Locale { En = "en", PtBr = "pt-BR" });
text_enum!(Theme { System = "system", Light = "light", Dark = "dark" });
text_enum!(Mode { Active = "active", NoGoal = "noGoal", Passive = "passive" });
text_enum!(
    /// Why no reminder will be sent right now.
    Hold {
        GoalMet = "goalMet", Paused = "paused", Asleep = "asleep", DayOff = "dayOff",
        TooFast = "tooFast",
    }
);
text_enum!(PauseFor {
    HalfHour = "30m", OneHour = "1h", TwoHours = "2h", Tomorrow = "tomorrow", Forever = "forever", Off = "off",
});
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum PauseRequest {
    Preset(PauseFor),
    Until { until_ms: Ms },
}

text_enum!(EvaluationStatus {
    Complete = "complete", Partial = "partial", Insufficient = "insufficient", Blocked = "blocked",
});
text_enum!(
    /// Explains an evaluation. The interface translates it with the key `evaluation.<reason>`.
    Reason {
        Ready = "ready", Health = "health", Underage = "underage", Unsure = "unsure",
        NotAsked = "notAsked", MissingData = "missingData", OutsideReference = "outsideReference",
        MissingDrinks = "missingDrinks", NothingLeft = "nothingLeft",
    }
);
text_enum!(Method { Off = "off", Manual = "manual", Efsa = "efsa2010-v1" });
text_enum!(NoticeKind { Normal = "normal", Snooze = "snooze", Test = "test" });
text_enum!(NoticeStatus {
    Reserved = "reserved", Accepted = "accepted", Failed = "failed", Unknown = "unknown",
});
text_enum!(NoticeResponse {
    Logged = "logged", Snoozed = "snoozed", Ignored = "ignored", Cancelled = "cancelled",
});

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub day: Date,
    pub pure_ml: u32,
    pub other_ml: u32,
    pub goal_ml: Option<u32>,
    pub mode: Mode,
    pub hold: Option<Hold>,
    pub next_ms: Option<Ms>,
    pub paused: Option<Paused>,
    pub level: u8,
    pub ignored: u8,
    /// Catalogue key of the line shown on the widget.
    pub message_id: String,
    pub open_notice_id: Option<String>,
    pub water_due_now: bool,
    pub next_break: Option<NextBreak>,
    pub open_break: Option<OpenBreak>,
    pub interval_min: Option<u32>,
    pub quick_ml: u32,
    pub snooze_min: u32,
    pub break_sound: bool,
    pub onboarded: bool,
    pub available_update: Option<String>,
    pub locale: Locale,
    pub theme: Theme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paused {
    /// `None` means until the user resumes.
    pub until_ms: Option<Ms>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    pub label: Option<String>,
    pub ml: u32,
    pub occurred_ms: Ms,
    pub zone: String,
    pub day: Date,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewEntry {
    /// Created by the caller, so a repeated request adds nothing.
    pub id: String,
    pub kind: Kind,
    pub ml: u32,
    pub label: Option<String>,
    /// `None` means now, which makes it a live entry.
    pub occurred_ms: Option<Ms>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryEdit {
    pub id: String,
    pub kind: Kind,
    pub ml: u32,
    pub label: Option<String>,
    pub occurred_ms: Ms,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub age: Option<u32>,
    pub sex: Option<Sex>,
    pub weight_g: Option<u32>,
    pub height_mm: Option<u32>,
    pub activity: Activity,
    pub heat: Heat,
    /// `None` means the question was not asked yet.
    pub screening: Option<Screening>,
    pub professional_ml: Option<u32>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            age: None,
            sex: None,
            weight_g: None,
            height_mm: None,
            activity: Activity::Moderate,
            heat: Heat::Unknown,
            screening: None,
            professional_ml: None,
        }
    }
}

/// Waking hours on Saturday and Sunday.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase", deny_unknown_fields)]
pub enum Weekend {
    /// The same hours as weekdays.
    #[default]
    Same,
    #[serde(rename_all = "camelCase")]
    Own { wake_min: u32, sleep_min: u32 },
    /// No reminders. The diary still works.
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    /// Minutes after local midnight.
    pub wake_min: u32,
    pub sleep_min: u32,
    pub weekend: Weekend,
    pub check_updates: bool,
    pub quick_ml: u32,
    pub snooze_min: u32,
    pub initial_level: u8,
    pub sound: bool,
    pub language: Language,
    pub theme: Theme,
    pub breaks: BreakPreferences,
    pub water_alert: Alert,
    pub break_sound: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            wake_min: 7 * 60,
            sleep_min: 23 * 60,
            weekend: Weekend::Same,
            check_updates: true,
            quick_ml: 250,
            snooze_min: 10,
            initial_level: 3,
            sound: true,
            language: Language::System,
            theme: Theme::System,
            breaks: BreakPreferences::default(),
            water_alert: Alert::Notify,
            break_sound: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    pub status: EvaluationStatus,
    pub reason: Reason,
    pub total_ml: Option<u32>,
    pub food_ml: Option<u32>,
    pub drinks_ml: Option<u32>,
    pub pure_ml: Option<u32>,
    pub interval_min: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "method")]
pub enum GoalInput {
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "manual", rename_all = "camelCase")]
    Manual { pure_ml: u32 },
    #[serde(rename = "efsa2010-v1", rename_all = "camelCase")]
    Efsa { food_ml: u32, drinks_ml: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub id: String,
    pub effective_day: Date,
    pub method: Method,
    pub pure_ml: Option<u32>,
    pub total_ml: Option<u32>,
    pub food_ml: Option<u32>,
    pub drinks_ml: Option<u32>,
    pub created_ms: Ms,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub profile: Profile,
    pub preferences: Preferences,
    pub goal: Option<Goal>,
    pub evaluation: Evaluation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayStats {
    pub day: Date,
    pub pure_ml: u32,
    pub other_ml: u32,
    pub goal_ml: Option<u32>,
    pub met: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub id: String,
    pub kind: NoticeKind,
    pub attempted_ms: Ms,
    pub level: u8,
    pub message_id: String,
    pub status: NoticeStatus,
    pub response: Option<NoticeResponse>,
    pub resolved_ms: Option<Ms>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    /// One item per day from `from` to `to`, oldest first, empty days included.
    pub days: Vec<DayStats>,
    /// Newest first.
    pub entries: Vec<Entry>,
    /// Newest first.
    pub notices: Vec<Notice>,
    pub streak: u32,
    /// Last seven finished days since tracking started.
    pub average_ml: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub token: String,
    pub schema_version: u32,
    pub entries: u32,
}
