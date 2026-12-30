//! Everything Wavy does, behind one lock. The app crate adds windows, tray and system services.

mod backup;
mod operations;
mod scheduler;
mod storage;

use std::path::PathBuf;
use std::sync::Arc;

use jiff::ZonedDateTime;
use wavy_core::{ErrorCode, Locale, Snapshot};

pub use scheduler::Scheduler;

pub type Result<T> = std::result::Result<T, ErrorCode>;

/// Wall clock in the system time zone. Tests replace it.
pub trait Clock: Send + Sync {
    fn now(&self) -> ZonedDateTime;
}

/// Reads the system clock and forgets jiff's cached time zone first, so zone changes apply at once.
pub struct SystemClock;

/// Shows a reminder. Called without the engine lock held.
pub trait Notifier: Send + Sync {
    /// `Ok` means the system accepted it, not that anyone saw it.
    fn show(&self, reminder: &Reminder) -> Result<()>;
    /// Removes a reminder that no longer applies. Best effort.
    fn dismiss(&self, notice_id: &str);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub notice_id: String,
    pub locale: Locale,
    pub message_id: String,
    pub quick_ml: u32,
    pub snooze_min: u32,
    /// False when this is already a snoozed return: snoozes do not chain.
    pub can_snooze: bool,
    pub sound: bool,
}

pub struct Config {
    /// Private, local folder. Created if missing. Holds `wavy.db` and `backups/`.
    pub data_dir: PathBuf,
    /// Preferred system languages, best first.
    pub system_languages: Vec<String>,
}

/// Called after every commit, without the lock held.
pub type OnChange = Arc<dyn Fn(&Snapshot) + Send + Sync>;

/// Thread-safe. Share it as `Arc<Engine>`.
pub struct Engine {
    _todo: (),
}
