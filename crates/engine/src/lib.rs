//! Everything Wavy does, behind one lock. The app crate adds windows, tray and system services.

mod backup;
mod breaks;
mod operations;
mod scheduler;
mod storage;
#[cfg(test)]
mod tests;
mod updates;
mod work;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jiff::ZonedDateTime;
use jiff::tz::TimeZone;
use rusqlite::Connection;
use wavy_core::{ErrorCode, Locale, Ms, Snapshot};

pub use operations::ExportFormat;
pub use scheduler::Scheduler;
pub use updates::version_number;

use storage::Everything;
use work::Work;

pub type Result<T> = std::result::Result<T, ErrorCode>;

/// Wall clock in the system time zone. Tests replace it.
pub trait Clock: Send + Sync {
    fn now(&self) -> ZonedDateTime;
}

/// Reads the system clock and forgets jiff's cached time zone first, so zone changes apply at once.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> ZonedDateTime {
        jiff::tz::reset_system_time_zone_cache();
        ZonedDateTime::now()
    }
}

pub trait Presence: Send + Sync {
    fn idle(&self) -> Option<Duration>;
}

impl<F: Fn() -> Option<Duration> + Send + Sync> Presence for F {
    fn idle(&self) -> Option<Duration> {
        self()
    }
}

struct UnknownPresence;

impl Presence for UnknownPresence {
    fn idle(&self) -> Option<Duration> {
        None
    }
}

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
    pub action: ReminderAction,
    pub quick_ml: u32,
    pub snooze_min: u32,
    /// False when this is already a snoozed return: snoozes do not chain.
    pub can_snooze: bool,
    pub sound: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderAction {
    Log(u32),
    Done,
}

pub struct Config {
    /// Private, local folder. Created if missing. Holds `wavy.db` and `backups/`.
    pub data_dir: PathBuf,
    /// Preferred system languages, best first.
    pub system_languages: Vec<String>,
}

impl Config {
    fn database(&self) -> PathBuf {
        self.data_dir.join("wavy.db")
    }

    fn backups(&self) -> PathBuf {
        self.data_dir.join("backups")
    }

    fn open_database(&self) -> Result<Connection> {
        storage::open(&self.database(), &self.backups(), storage::MIGRATIONS)
    }
}

/// Called after every commit, without the lock held.
/// Commits that happen while it runs are merged: it always gets the newest snapshot last.
pub type OnChange = Arc<dyn Fn(&Snapshot) + Send + Sync>;

/// Thread-safe. Share it as `Arc<Engine>`.
pub struct Engine {
    config: Config,
    clock: Arc<dyn Clock>,
    notifier: Arc<dyn Notifier>,
    presence: Arc<dyn Presence>,
    on_change: OnChange,
    state: Mutex<State>,
    outbox: Mutex<Outbox>,
    pending_import: Mutex<Imports>,
    waker: Mutex<Option<Sender<()>>>,
    /// The update check whose notice the system refused. Kept in memory: a restart may try again.
    refused_check: Mutex<Option<Ms>>,
}

struct State {
    /// `None` after an erase that could not open the database again. The next call retries.
    conn: Option<Connection>,
    /// When and in which zone the last pass ran. `None` right after opening. Kept in memory, so an
    /// idle tick does not write to disk every 30 s.
    seen: Option<(Ms, TimeZone)>,
    last_snapshot: Option<Snapshot>,
    breaks: breaks::Breaks,
    /// Orders snapshots that leave the lock at the same time.
    sequence: u64,
}

#[derive(Default)]
struct Outbox {
    newest: u64,
    waiting: Option<Snapshot>,
    delivering: bool,
}

#[derive(Default)]
struct Imports {
    generation: u64,
    pending: Option<PendingImport>,
}

struct PendingImport {
    token: String,
    data: Everything,
}

/// What a committed transaction leaves to do after unlocking.
struct Done<T> {
    value: T,
    snapshot: Snapshot,
    sequence: u64,
    changed: bool,
    dismissed: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Caller {
    /// Always published: history changes even when the snapshot does not.
    Operation,
    Read,
    /// Never wakes the scheduler, which is the one calling.
    Tick,
}

/// Transactions keep the data consistent, so a panic elsewhere does not spoil what the lock protects.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    fn new(conn: Connection) -> Self {
        Self {
            conn: Some(conn),
            seen: None,
            last_snapshot: None,
            breaks: breaks::Breaks::default(),
            sequence: 0,
        }
    }

    fn conn(&self) -> Result<&Connection> {
        self.conn.as_ref().ok_or(ErrorCode::Storage)
    }

    /// One transaction: catch up with the clock, do the work, build the snapshot, commit.
    fn run<T>(
        &mut self,
        clock: &dyn Clock,
        languages: &[String],
        presence: &dyn Presence,
        sampled: Option<Option<Duration>>,
        action: impl FnOnce(&mut Work) -> Result<T>,
    ) -> Result<Done<T>> {
        // Read inside the lock: a time taken before waiting could look like a clock moving back.
        let now = clock.now();
        let zone = now.time_zone().clone();
        let transaction = storage::begin(self.conn.as_mut().ok_or(ErrorCode::Storage)?)?;
        let mut work = Work::load(&transaction, now, languages)?;
        work.breaks = self.breaks.clone();
        work.sample_presence(sampled);
        work.catch_up(self.seen.as_ref(), || {
            sampled.unwrap_or_else(|| presence.idle())
        })?;
        work.refresh_breaks()?;
        let value = action(&mut work)?;
        work.refresh_breaks()?;
        let snapshot = work.snapshot()?;
        let breaks = std::mem::take(&mut work.breaks);
        let now_ms = work.now_ms;
        let dismissed = work.finish()?;
        storage::commit(transaction)?;

        self.breaks = breaks;
        self.seen = Some((now_ms, zone));
        self.sequence += 1;
        let changed = self.last_snapshot.as_ref() != Some(&snapshot);
        self.last_snapshot = Some(snapshot.clone());
        Ok(Done {
            value,
            snapshot,
            sequence: self.sequence,
            changed,
            dismissed,
        })
    }
}

impl Engine {
    fn run<T>(
        &self,
        caller: Caller,
        action: impl FnOnce(&mut Work) -> Result<T>,
    ) -> Result<(T, Snapshot)> {
        self.run_sampled(caller, None, action)
    }

    fn run_sampled<T>(
        &self,
        caller: Caller,
        sampled: Option<Option<Duration>>,
        action: impl FnOnce(&mut Work) -> Result<T>,
    ) -> Result<(T, Snapshot)> {
        let done = self.state()?.run(
            &*self.clock,
            &self.config.system_languages,
            &*self.presence,
            sampled,
            action,
        )?;
        Ok(self.after(caller, done))
    }

    /// The locked state, always with an open database.
    fn state(&self) -> Result<MutexGuard<'_, State>> {
        let mut state = lock(&self.state);
        if state.conn.is_none() {
            state.conn = Some(
                self.config
                    .open_database()
                    .map_err(|_| ErrorCode::Storage)?,
            );
        }
        Ok(state)
    }

    /// Runs with the state lock released: these calls may come back into the engine.
    fn after<T>(&self, caller: Caller, done: Done<T>) -> (T, Snapshot) {
        for id in &done.dismissed {
            self.notifier.dismiss(id);
        }
        if done.changed || caller == Caller::Operation {
            self.publish(done.sequence, &done.snapshot);
            if caller != Caller::Tick {
                self.wake();
            }
        }
        (done.value, done.snapshot)
    }

    /// Whoever is already delivering also delivers what arrives meanwhile. Nobody waits for the
    /// callback, so it may call the engine or block on another thread that does.
    fn publish(&self, sequence: u64, snapshot: &Snapshot) {
        let mut outbox = lock(&self.outbox);
        if sequence <= outbox.newest {
            return;
        }
        outbox.newest = sequence;
        outbox.waiting = Some(snapshot.clone());
        if outbox.delivering {
            return;
        }
        outbox.delivering = true;
        while let Some(next) = outbox.waiting.take() {
            drop(outbox);
            if catch_unwind(AssertUnwindSafe(|| (self.on_change)(&next))).is_err() {
                tracing::error!("on_change panicked");
            }
            outbox = lock(&self.outbox);
        }
        outbox.delivering = false;
    }

    fn wake(&self) {
        if let Some(waker) = &*lock(&self.waker) {
            // Fails only when the scheduler has stopped, and then there is nothing to wake.
            let _ = waker.send(());
        }
    }
}
