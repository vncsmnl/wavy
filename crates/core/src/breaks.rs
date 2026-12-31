use serde::{Deserialize, Serialize};

use crate::{Alert, Ms};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BreakKind {
    Eyes,
    Posture,
    Move,
}

impl BreakKind {
    pub const PRIORITY: [Self; 3] = [Self::Move, Self::Eyes, Self::Posture];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Eyes => "eyes",
            Self::Posture => "posture",
            Self::Move => "move",
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BreakSetting {
    pub alert: Alert,
    pub every_min: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BreakPreferences {
    pub eyes: BreakSetting,
    pub posture: BreakSetting,
    pub r#move: BreakSetting,
}

pub const BREAK_INTERVALS: [u32; 6] = [20, 30, 45, 60, 90, 120];

impl Default for BreakPreferences {
    fn default() -> Self {
        let off = |every_min| BreakSetting {
            alert: Alert::Off,
            every_min,
        };
        Self {
            eyes: off(30),
            posture: off(45),
            r#move: off(60),
        }
    }
}

impl BreakPreferences {
    pub fn get(self, kind: BreakKind) -> BreakSetting {
        match kind {
            BreakKind::Eyes => self.eyes,
            BreakKind::Posture => self.posture,
            BreakKind::Move => self.r#move,
        }
    }

    pub fn valid(self) -> bool {
        BreakKind::PRIORITY
            .into_iter()
            .all(|kind| BREAK_INTERVALS.contains(&self.get(kind).every_min))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BreakResponse {
    Done,
    Snoozed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NextBreak {
    pub kind: BreakKind,
    pub at_ms: Ms,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenBreak {
    pub id: String,
    pub kind: BreakKind,
    pub message_id: String,
    pub can_snooze: bool,
}

pub fn pick_break(
    kind: BreakKind,
    combined: bool,
    level: u8,
    last: Option<&str>,
    seed: usize,
) -> String {
    let tone = if level <= 2 { "soft" } else { "sharp" };
    let name = if combined { "moveEyes" } else { kind.as_str() };
    let prefix = format!("break.{name}.{tone}");
    for offset in 0..4 {
        let id = format!("{prefix}.{}", 1 + (seed % 4 + offset) % 4);
        if Some(id.as_str()) != last {
            return id;
        }
    }
    unreachable!("four choices and one excluded")
}
