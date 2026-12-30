//! One method per command. Each locks, loads, asks `wavy_core`, commits, then publishes.

use std::path::Path;
use std::sync::Arc;

use jiff::civil::Date;
use wavy_core::{
    Entry, EntryEdit, Evaluation, GoalInput, History, ImportPreview, NewEntry, Notice, PauseFor,
    Preferences, Profile, Settings, Snapshot,
};

use crate::{Clock, Config, Engine, Notifier, OnChange, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Json,
    Csv,
}

#[allow(unused_variables)]
impl Engine {
    /// Opens or creates the database. `NewerSchema` leaves the file untouched.
    pub fn open(
        config: Config,
        clock: Arc<dyn Clock>,
        notifier: Arc<dyn Notifier>,
        on_change: OnChange,
    ) -> Result<Self> {
        todo!()
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        todo!()
    }

    pub fn settings(&self) -> Result<Settings> {
        todo!()
    }

    pub fn add_entry(&self, entry: NewEntry) -> Result<Snapshot> {
        todo!()
    }

    /// Log from a notification or the menu: quick volume, water, now. `notice_id` marks it as answered.
    pub fn add_quick(&self, notice_id: Option<&str>) -> Result<Snapshot> {
        todo!()
    }

    pub fn edit_entry(&self, edit: EntryEdit) -> Result<Snapshot> {
        todo!()
    }

    pub fn delete_entry(&self, id: &str) -> Result<Snapshot> {
        todo!()
    }

    pub fn entry(&self, id: &str) -> Result<Entry> {
        todo!()
    }

    pub fn evaluate(
        &self,
        profile: &Profile,
        food_ml: Option<u32>,
        drinks_ml: Option<u32>,
    ) -> Result<Evaluation> {
        todo!()
    }

    /// Saves profile and goal together and finishes onboarding.
    pub fn save_profile(&self, profile: Profile, goal: GoalInput) -> Result<Snapshot> {
        todo!()
    }

    pub fn save_goal(&self, goal: GoalInput) -> Result<Snapshot> {
        todo!()
    }

    pub fn save_preferences(&self, preferences: Preferences) -> Result<Snapshot> {
        todo!()
    }

    /// At most 62 days, both ends included.
    pub fn history(&self, from: Date, to: Date) -> Result<History> {
        todo!()
    }

    pub fn pause(&self, duration: PauseFor) -> Result<Snapshot> {
        todo!()
    }

    /// Snoozes the open reminder, or delays the next one when none is open.
    pub fn snooze(&self, notice_id: Option<&str>) -> Result<Snapshot> {
        todo!()
    }

    /// Shows a real reminder now. Never changes tone. At most one every 3 seconds.
    pub fn test_notification(&self) -> Result<Notice> {
        todo!()
    }

    /// Consistent copy inside `backups/`. Returns its path.
    pub fn backup_now(&self) -> Result<std::path::PathBuf> {
        todo!()
    }

    /// Returns how many entries were written.
    pub fn export(&self, format: ExportFormat, path: &Path) -> Result<u32> {
        todo!()
    }

    /// Validates a JSON export and keeps it in memory under a token.
    pub fn preview_import(&self, path: &Path) -> Result<ImportPreview> {
        todo!()
    }

    /// Backs up, replaces everything in one transaction and pauses reminders.
    pub fn apply_import(&self, token: &str) -> Result<Snapshot> {
        todo!()
    }

    /// Removes the database, side files and backups, then starts an empty database.
    pub fn erase_all(&self) -> Result<Snapshot> {
        todo!()
    }
}
