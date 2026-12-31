//! Behaviour tests. Time is always set by the test; nothing here sleeps to wait for a reminder.

mod breaks;
mod data;
mod reminders;
mod rules;
mod threads;
mod updates;
mod weekend;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::{Timestamp, ZonedDateTime};
use tempfile::TempDir;
use wavy_core::{
    EntryEdit, ErrorCode, GoalInput, Heat, Kind, Ms, NewEntry, Notice, Preferences, Profile,
    Screening, Sex, Snapshot,
};

use crate::{Clock, Config, Engine, Notifier, OnChange, Reminder, Result, lock};

pub const ZONE: &str = "America/Sao_Paulo";
pub const MINUTE: Ms = 60_000;

/// `2026-12-30 08:00` or `2026-12-30 08:00:01`, in Sao Paulo.
pub fn at(text: &str) -> ZonedDateTime {
    at_zone(text, ZONE)
}

pub fn at_zone(text: &str, zone: &str) -> ZonedDateTime {
    format!("{text}[{zone}]").parse().unwrap()
}

pub fn ms(text: &str) -> Ms {
    at(text).timestamp().as_millisecond()
}

pub struct FakeClock(Mutex<ZonedDateTime>);

impl FakeClock {
    pub fn set(&self, now: ZonedDateTime) {
        *lock(&self.0) = now;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> ZonedDateTime {
        lock(&self.0).clone()
    }
}

type Hook = Box<dyn Fn(&Reminder) + Send + Sync>;

#[derive(Default)]
pub struct FakeNotifier {
    pub shown: Mutex<Vec<Reminder>>,
    pub dismissed: Mutex<Vec<String>>,
    pub refuse: Mutex<bool>,
    /// Runs while the reminder is being shown.
    pub during_show: Mutex<Option<Arc<Hook>>>,
}

impl FakeNotifier {
    pub fn count(&self) -> usize {
        lock(&self.shown).len()
    }

    pub fn last(&self) -> Reminder {
        lock(&self.shown).last().unwrap().clone()
    }

    pub fn on_show(&self, hook: impl Fn(&Reminder) + Send + Sync + 'static) {
        *lock(&self.during_show) = Some(Arc::new(Box::new(hook)));
    }
}

impl Notifier for FakeNotifier {
    fn show(&self, reminder: &Reminder) -> Result<()> {
        lock(&self.shown).push(reminder.clone());
        let hook = lock(&self.during_show).clone();
        if let Some(hook) = hook {
            hook(reminder);
        }
        if *lock(&self.refuse) {
            Err(ErrorCode::PermissionDenied)
        } else {
            Ok(())
        }
    }

    fn dismiss(&self, notice_id: &str) {
        lock(&self.dismissed).push(notice_id.to_owned());
    }
}

pub struct Rig {
    pub dir: Arc<TempDir>,
    pub clock: Arc<FakeClock>,
    pub notifier: Arc<FakeNotifier>,
    pub idle: Arc<Mutex<Option<Duration>>>,
    pub changes: Arc<Mutex<Vec<Snapshot>>>,
    pub engine: Arc<Engine>,
}

pub fn healthy() -> Profile {
    Profile {
        age: Some(30),
        sex: Some(Sex::Male),
        heat: Heat::Moderate,
        screening: Some(Screening::No),
        ..Profile::default()
    }
}

pub fn manual(pure_ml: u32) -> GoalInput {
    GoalInput::Manual { pure_ml }
}

impl Rig {
    /// A new, empty database.
    pub fn empty(now: ZonedDateTime) -> Self {
        Self::open(
            Arc::new(TempDir::new().unwrap()),
            Arc::new(FakeClock(Mutex::new(now))),
        )
    }

    /// Reminders on, 2000 ml, 07:00 to 23:00: points at 08:00, 10:00 … 22:00.
    pub fn ready(now: &str) -> Self {
        let rig = Self::empty(at(now));
        rig.engine.save_profile(healthy(), manual(2000)).unwrap();
        rig
    }

    fn open(dir: Arc<TempDir>, clock: Arc<FakeClock>) -> Self {
        let changes = Arc::new(Mutex::new(Vec::new()));
        let seen = changes.clone();
        let on_change: OnChange = Arc::new(move |snapshot| lock(&seen).push(snapshot.clone()));
        let notifier = Arc::new(FakeNotifier::default());
        let idle = Arc::new(Mutex::new(None));
        let sample = idle.clone();
        let engine = Engine::open_with_presence(
            config(&dir),
            clock.clone(),
            notifier.clone(),
            Arc::new(move || *lock(&sample)),
            on_change,
        );
        Self {
            engine: Arc::new(engine.unwrap()),
            dir,
            clock,
            notifier,
            idle,
            changes,
        }
    }

    /// Opens the same database again, as after a crash: the old engine never shuts down cleanly.
    pub fn restart(&self) -> Self {
        Self::open(self.dir.clone(), self.clock.clone())
    }

    /// Ticks every 30 s until `end`, as the loop does while the computer is awake.
    pub fn run_until(&self, end: &str) {
        self.run_to(at(end));
    }

    pub fn run_to(&self, end: ZonedDateTime) {
        let end_ms = end.timestamp().as_millisecond();
        loop {
            let now = self.clock.now();
            let left = end_ms - now.timestamp().as_millisecond();
            if left <= 0 {
                self.clock.set(end);
                self.engine.tick().unwrap();
                return;
            }
            let next = now.timestamp().as_millisecond() + left.min(30_000);
            self.clock.set(
                Timestamp::from_millisecond(next)
                    .unwrap()
                    .to_zoned_datetime(end.time_zone().clone()),
            );
            self.engine.tick().unwrap();
        }
    }

    /// Moves the clock without ticking, as suspend does.
    pub fn jump(&self, to: &str) {
        self.clock.set(at(to));
    }

    pub fn snapshot(&self) -> Snapshot {
        self.engine.snapshot().unwrap()
    }

    pub fn next(&self) -> Option<Ms> {
        self.snapshot().next_ms
    }

    pub fn log(&self, ml: u32) -> String {
        self.log_as(Kind::Water, ml)
    }

    pub fn log_as(&self, kind: Kind, ml: u32) -> String {
        let entry = entry(kind, ml, None);
        let id = entry.id.clone();
        self.engine.add_entry(entry).unwrap();
        id
    }

    /// Notices of the current day, newest first.
    pub fn notices(&self) -> Vec<Notice> {
        let day = self.clock.now().date();
        self.engine.history(day, day).unwrap().notices
    }

    pub fn database(&self) -> std::path::PathBuf {
        self.dir.path().join("data").join("wavy.db")
    }

    pub fn sql(&self, query: &str) {
        rusqlite::Connection::open(self.database())
            .unwrap()
            .execute_batch(query)
            .unwrap();
    }
}

pub fn config(dir: &TempDir) -> Config {
    Config {
        data_dir: dir.path().join("data"),
        system_languages: vec!["pt-PT".into()],
    }
}

pub fn entry(kind: Kind, ml: u32, occurred_ms: Option<Ms>) -> NewEntry {
    NewEntry {
        id: uuid::Uuid::new_v4().to_string(),
        kind,
        ml,
        label: None,
        occurred_ms,
    }
}

pub fn edit(id: &str, ml: u32, occurred_ms: Ms) -> EntryEdit {
    EntryEdit {
        id: id.to_owned(),
        kind: Kind::Water,
        ml,
        label: None,
        occurred_ms,
    }
}

pub fn hours(wake_min: u32, sleep_min: u32) -> Preferences {
    Preferences {
        wake_min,
        sleep_min,
        ..Preferences::default()
    }
}
