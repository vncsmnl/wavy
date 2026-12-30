//! Escalation and choice of message.

use crate::Snapshot;

pub const MAX_IGNORED: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tone {
    pub level: u8,
    pub ignored: u8,
}

impl Tone {
    pub fn start_of_day(_initial_level: u8) -> Self {
        todo!()
    }

    /// +1 level up to 4. Only the first four of the day count.
    #[must_use]
    pub fn after_ignored(self) -> Self {
        todo!()
    }

    /// -1 level down to 1. Does not give back the ignored count.
    #[must_use]
    pub fn after_live_entry(self) -> Self {
        todo!()
    }
}

/// Catalogue key for a reminder, such as `notice.3.2` or `notice.3.4.missed`.
/// Keys ending in `.missed` need an ignored reminder today. Avoids `recent` when it can.
pub fn pick_notice(_level: u8, _ignored: u8, _recent: &[String], _seed: u64) -> &'static str {
    todo!()
}

/// Catalogue key for the widget line, `widget.<state>.<n>`. Reads everything but `message_id`.
/// The same day and state always give the same line, so the widget does not flicker.
pub fn pick_widget_line(_snapshot: &Snapshot) -> &'static str {
    todo!()
}

/// Every key the functions above can return.
pub fn all_keys() -> Vec<&'static str> {
    todo!()
}
