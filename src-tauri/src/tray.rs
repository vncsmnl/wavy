//! Tray icon and native menu. On Linux the menu is the only way in.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tauri::image::Image;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use tauri::menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Rect, Wry};
use wavy_core::i18n::{number, text};
use wavy_core::{Hold, Kind, Locale, Mode, Ms, NewEntry, PauseFor, Snapshot};

use crate::icon::{Icon, SIGN_FRAMES, Sign};
use crate::platform::motion;
use crate::windows::{self, Panel};
use crate::{Shell, act, lock, quit};

const AMOUNTS: [u32; 6] = [150, 250, 350, 500, 750, 1000];
const DURATIONS: [PauseFor; 5] = [
    PauseFor::HalfHour,
    PauseFor::OneHour,
    PauseFor::TwoHours,
    PauseFor::Tomorrow,
    PauseFor::Forever,
];
const LOG_OTHER_POSITION: usize = 5;
/// Where "Pause" or "Resume" sits in the menu.
const PAUSE_POSITION: usize = 7;

pub struct Tray {
    icon: Arc<TrayIcon>,
    animation: Animation,
    menu: Menu<Wry>,
    amount: MenuItem<Wry>,
    status: MenuItem<Wry>,
    open: MenuItem<Wry>,
    log: MenuItem<Wry>,
    snooze: MenuItem<Wry>,
    resume: MenuItem<Wry>,
    history: MenuItem<Wry>,
    settings: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    shown: Mutex<Shown>,
    /// The last update did not reach the system, and a thread is trying again.
    failing: AtomicBool,
}

/// What the system shows now, to change the icon and swap items only when needed.
struct Shown {
    icon: Icon,
    paused: bool,
    locale: Locale,
    submenus: Submenus,
    update: Option<MenuItem<Wry>>,
}

struct Submenus {
    log_other: Submenu<Wry>,
    amounts: Vec<(u32, MenuItem<Wry>)>,
    other: MenuItem<Wry>,
    pause: Submenu<Wry>,
    durations: Vec<(PauseFor, MenuItem<Wry>)>,
}

impl Submenus {
    // GTK cannot relabel a submenu whose label is inside a box.
    fn new(app: &AppHandle, locale: Locale) -> tauri::Result<Self> {
        let item = |id: &str| MenuItem::with_id(app, id, "", true, None::<&str>);
        let amounts = AMOUNTS
            .iter()
            .map(|ml| Ok((*ml, item(&format!("log:{ml}"))?)))
            .collect::<tauri::Result<Vec<_>>>()?;
        let durations = DURATIONS
            .iter()
            .map(|duration| Ok((*duration, item(&format!("pause:{}", duration.as_str()))?)))
            .collect::<tauri::Result<Vec<_>>>()?;

        let log_other = Submenu::with_id_and_items(
            app,
            "log-other",
            text(locale, "menu.logOther", &[]),
            true,
            &refs(&amounts),
        )?;
        // The widget has the form for any volume and drink.
        let other = item("open")?;
        log_other.append(&other)?;
        let pause = Submenu::with_id_and_items(
            app,
            "pause",
            text(locale, "menu.pause", &[]),
            true,
            &refs(&durations),
        )?;
        Ok(Self {
            log_other,
            amounts,
            other,
            pause,
            durations,
        })
    }
}

impl Tray {
    pub fn create(app: &AppHandle, locale: Locale) -> tauri::Result<Self> {
        let item = |id: &str| MenuItem::with_id(app, id, "", true, None::<&str>);
        let submenus = Submenus::new(app, locale)?;
        let amount = item("open")?;
        let status = MenuItem::with_id(app, "status", "", false, None::<&str>)?;
        let open = item("open")?;
        let log = item("log")?;
        let snooze = item("snooze")?;
        let resume = item("resume")?;
        let history = item("history")?;
        let settings = item("settings")?;
        let quit = item("quit")?;
        let menu = Menu::with_items(
            app,
            &[
                &amount,
                &status,
                &PredefinedMenuItem::separator(app)?,
                &open,
                &log,
                &submenus.log_other,
                &snooze,
                &submenus.pause,
                &PredefinedMenuItem::separator(app)?,
                &history,
                &settings,
                &quit,
            ],
        )?;

        let shown = Shown {
            icon: Icon::Water(0),
            paused: false,
            locale,
            submenus,
            update: None,
        };
        let icon = TrayIconBuilder::with_id("main")
            .icon_templated(shown.icon.image())
            .tooltip("Wavy")
            .menu(&menu)
            .show_menu_on_left_click(cfg!(target_os = "linux"))
            .on_menu_event(on_menu)
            .on_tray_icon_event(|tray, event| on_click(tray.app_handle(), &event))
            .build(app)?;

        let icon = Arc::new(icon);
        Ok(Self {
            animation: Animation::start(&icon),
            icon,
            menu,
            amount,
            status,
            open,
            log,
            snooze,
            resume,
            history,
            settings,
            quit,
            shown: Mutex::new(shown),
            failing: AtomicBool::new(false),
        })
    }

    /// Where the icon is. Linux never says.
    pub fn rect(&self) -> Option<Rect> {
        self.icon.rect().ok().flatten()
    }

    /// Call on the main thread, which owns the menu.
    pub fn update(&self, snapshot: &Snapshot) -> tauri::Result<()> {
        let locale = snapshot.locale;
        let say = |key: &str| text(locale, key, &[]);
        let ml = |key: &str, ml: u32| text(locale, key, &[("amount", &number(locale, ml))]);
        let minutes = snapshot.snooze_min.to_string();

        self.amount.set_text(amount_line(snapshot))?;
        self.status
            .set_text(status_line(snapshot, &TimeZone::system(), Timestamp::now()))?;
        self.open.set_text(say("menu.open"))?;
        self.log.set_text(ml("menu.log", snapshot.quick_ml))?;

        let mut shown = lock(&self.shown);
        match (&shown.update, &snapshot.available_update) {
            (Some(item), Some(version)) => item.set_text(crate::updates::label(locale, version))?,
            (None, Some(version)) => {
                let item = MenuItem::with_id(
                    self.menu.app_handle(),
                    "update",
                    crate::updates::label(locale, version),
                    true,
                    None::<&str>,
                )?;
                self.menu.insert(&item, 11)?;
                shown.update = Some(item);
            }
            (Some(item), None) => {
                self.menu.remove(item)?;
                shown.update = None;
            }
            _ => {}
        }
        if locale != shown.locale {
            let submenus = Submenus::new(self.menu.app_handle(), locale)?;
            self.menu.remove(&shown.submenus.log_other)?;
            self.menu.insert(&submenus.log_other, LOG_OTHER_POSITION)?;
            // Resume stays in place while paused. Keep the new Pause for later.
            if !shown.paused {
                self.menu.remove(&shown.submenus.pause)?;
                self.menu.insert(&submenus.pause, PAUSE_POSITION)?;
            }
            shown.submenus = submenus;
            shown.locale = locale;
        }
        let submenus = &shown.submenus;
        for (amount, item) in &submenus.amounts {
            item.set_text(ml("menu.amount", *amount))?;
        }
        submenus.other.set_text(say("menu.other"))?;
        self.snooze
            .set_text(text(locale, "menu.snooze", &[("minutes", &minutes)]))?;
        for (duration, item) in &submenus.durations {
            item.set_text(say(&format!("menu.pause.{}", duration.as_str())))?;
        }
        self.resume.set_text(say("menu.resume"))?;
        self.history.set_text(say("menu.history"))?;
        self.settings.set_text(say("menu.settings"))?;
        self.quit.set_text(say("menu.quit"))?;

        self.snooze.set_enabled(can_snooze(snapshot))?;
        submenus.pause.set_enabled(can_pause(snapshot))?;

        let paused = snapshot.paused.is_some();
        if paused != shown.paused {
            let (old, new): (&dyn IsMenuItem<Wry>, &dyn IsMenuItem<Wry>) = if paused {
                (&submenus.pause, &self.resume)
            } else {
                (&self.resume, &submenus.pause)
            };
            self.menu.remove(old)?;
            self.menu.insert(new, PAUSE_POSITION)?;
            shown.paused = paused;
        }
        let icon = Icon::of(snapshot);
        if icon != shown.icon {
            self.animation.change(&self.icon, icon)?;
            shown.icon = icon;
        }
        Ok(())
    }

    /// Shows the water sign until the next update.
    fn play_water(&self) -> tauri::Result<()> {
        let mut shown = lock(&self.shown);
        let icon = shown.icon.with_sign(Sign::Water);
        self.animation.change(&self.icon, icon)?;
        shown.icon = icon;
        Ok(())
    }
}

/// A water test leaves no trace in the snapshot, so its sign is played here and then taken away.
pub fn show_water_test(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(tray) = handle.try_state::<Tray>() {
            let _ = tray.play_water();
        }
    });
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(FRAME_TIME * (SIGN_FRAMES * REMINDER_LOOPS) as u32);
        if let Ok(snapshot) = app.state::<Shell>().engine.snapshot() {
            refresh(&app, &snapshot);
        }
    });
}

// On Linux each icon change writes a temporary PNG for AppIndicator.
#[cfg(target_os = "linux")]
const FRAME_TIME: Duration = Duration::from_millis(120);
#[cfg(not(target_os = "linux"))]
const FRAME_TIME: Duration = Duration::from_millis(100);

const RETRY_TIME: Duration = Duration::from_secs(2);

/// A reminder may wait for hours. Its sign moves for about ten seconds and then holds still.
const REMINDER_LOOPS: usize = 3;

#[derive(Default)]
struct AnimState {
    /// Loops still to play. `None` never stops.
    loops: Option<usize>,
    frames: Vec<Image<'static>>,
    /// Replace `frames` after the last loop.
    resting: Vec<Image<'static>>,
    generation: u64,
    index: usize,
    pending: bool,
    stopped: bool,
}

type Shared = Arc<(Mutex<AnimState>, Condvar)>;

struct Animation {
    shared: Shared,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Animation {
    fn start(icon: &Arc<TrayIcon>) -> Self {
        let shared = Shared::default();
        let state = shared.clone();
        let icon = Arc::downgrade(icon);
        let worker = thread::spawn(move || animate(state, icon));
        Self {
            shared,
            worker: Mutex::new(Some(worker)),
        }
    }

    fn change(&self, tray: &TrayIcon, icon: Icon) -> tauri::Result<()> {
        let (frames, resting) = if motion::is_reduced() {
            (Vec::new(), Vec::new())
        } else {
            (icon.frames(), icon.resting_frames())
        };
        let first = frames.first().cloned().unwrap_or_else(|| icon.image());
        let (mutex, wake) = &*self.shared;
        let mut state = lock(mutex);
        if state.stopped {
            return Ok(());
        }
        tray.set_icon_templated(Some(first))?;
        state.generation += 1;
        state.frames = frames;
        state.resting = resting;
        state.loops = matches!(icon, Icon::Reminder(..)).then_some(REMINDER_LOOPS);
        state.index = 0;
        state.pending = false;
        drop(state);
        wake.notify_one();
        Ok(())
    }

    fn stop(&self) {
        lock(&self.shared.0).stopped = true;
        self.shared.1.notify_one();
        let worker = lock(&self.worker).take();
        if let Some(worker) = worker
            && worker.thread().id() != thread::current().id()
        {
            let _ = worker.join();
        }
    }
}

impl Drop for Animation {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn stop(app: &AppHandle) {
    if let Some(tray) = app.try_state::<Tray>() {
        tray.animation.stop();
    }
}

fn animate(shared: Shared, icon: Weak<TrayIcon>) {
    let (mutex, wake) = &*shared;
    let mut state = lock(mutex);
    while !state.stopped {
        // Wait for the last callback too, so a busy UI cannot build up a backlog.
        if state.frames.is_empty() || state.pending {
            state = wake.wait(state).unwrap_or_else(|err| err.into_inner());
            continue;
        }
        let generation = state.generation;
        let (next, timeout) = wake
            .wait_timeout(state, FRAME_TIME)
            .unwrap_or_else(|err| err.into_inner());
        state = next;
        if !timeout.timed_out() || state.stopped || state.generation != generation {
            continue;
        }
        state.pending = true;
        drop(state);

        // Only enqueue work. Never wait synchronously for the UI during shutdown.
        let Some(tray) = icon.upgrade() else { return };
        let callback = shared.clone();
        let target = icon.clone();
        let result = tray.app_handle().run_on_main_thread(move || {
            let (mutex, wake) = &*callback;
            let mut state = lock(mutex);
            if state.stopped || state.generation != generation {
                return;
            }
            if let Some(tray) = target.upgrade() {
                let next = (state.index + 1) % state.frames.len();
                let frame = state.frames[next].clone();
                // A refused frame is tried again: the last one stays on screen for hours.
                let accepted = tray.set_icon_templated(Some(frame)).is_ok();
                if accepted {
                    state.index = next;
                }
                // Checked once per cycle. Without frames the thread sleeps on the first image
                // until the icon changes.
                if accepted && next == 0 {
                    state.loops = state.loops.map(|left| left.saturating_sub(1));
                    if motion::is_reduced() {
                        state.frames.clear();
                    } else if state.loops == Some(0) {
                        state.loops = None;
                        state.frames = std::mem::take(&mut state.resting);
                    }
                }
            }
            state.pending = false;
            drop(state);
            wake.notify_one();
        });
        drop(tray);
        if result.is_err() {
            return;
        }
        state = lock(mutex);
    }
}

fn refs<T>(items: &[(T, MenuItem<Wry>)]) -> Vec<&dyn IsMenuItem<Wry>> {
    items
        .iter()
        .map(|(_, item)| item as &dyn IsMenuItem<Wry>)
        .collect()
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    match id {
        "open" => windows::show_widget(app),
        "log" => act(app, |engine| engine.add_quick(None)),
        "snooze" => act(app, |engine| engine.snooze(None)),
        "resume" => act(app, |engine| engine.pause(PauseFor::Off)),
        "history" => windows::show_panel(app, Panel::History),
        "settings" => windows::show_panel(app, Panel::Settings),
        "update" => {
            tauri::async_runtime::spawn(crate::commands::open_update(app.clone()));
        }
        "quit" => quit(app),
        _ => {
            if let Some(ml) = id.strip_prefix("log:").and_then(|ml| ml.parse().ok()) {
                act(app, move |engine| engine.add_entry(water(ml)));
            } else if let Some(Ok(duration)) = id.strip_prefix("pause:").map(str::parse) {
                act(app, move |engine| engine.pause(duration));
            }
        }
    }
}

fn water(ml: u32) -> NewEntry {
    NewEntry {
        id: uuid::Uuid::new_v4().to_string(),
        kind: Kind::Water,
        ml,
        label: None,
        occurred_ms: None,
    }
}

fn on_click(app: &AppHandle, event: &TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state,
        ..
    } = event
    {
        match button_state {
            MouseButtonState::Down => windows::icon_pressed(app),
            MouseButtonState::Up => windows::icon_released(app),
        }
    }
}

/// Sends a snapshot to the menu, from any thread.
pub fn refresh(app: &AppHandle, snapshot: &Snapshot) {
    let handle = app.clone();
    let snapshot = snapshot.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(tray) = handle.try_state::<Tray>() else {
            return;
        };
        if tray.update(&snapshot).is_ok() {
            tray.failing.store(false, Relaxed);
        } else if !tray.failing.swap(true, Relaxed) {
            tracing::warn!("the tray menu could not be updated");
            keep_trying(&handle);
        }
    });
}

/// At a login, Wavy may start before the Windows taskbar, which refuses every change until then
/// and would later show an empty icon until the next entry.
fn keep_trying(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(RETRY_TIME);
            if !app.state::<Tray>().failing.load(Relaxed) {
                return;
            }
            if let Ok(snapshot) = app.state::<Shell>().engine.snapshot() {
                refresh(&app, &snapshot);
            }
        }
    });
}

fn amount_line(snapshot: &Snapshot) -> String {
    let locale = snapshot.locale;
    let amount = number(locale, snapshot.pure_ml);
    match (snapshot.mode, snapshot.goal_ml) {
        (Mode::Active, Some(goal)) => text(
            locale,
            "menu.amountOfGoal",
            &[("amount", &amount), ("goal", &number(locale, goal))],
        ),
        _ => text(locale, "menu.amount", &[("amount", &amount)]),
    }
}

/// A pause without an end leaves nothing to snooze.
fn can_snooze(snapshot: &Snapshot) -> bool {
    snapshot.mode == Mode::Active
        && (snapshot.next_ms.is_some() || snapshot.open_notice_id.is_some())
}

/// Breaks work without a water goal, and share its pause.
fn can_pause(snapshot: &Snapshot) -> bool {
    snapshot.mode == Mode::Active || snapshot.next_break.is_some() || snapshot.open_break.is_some()
}

fn status_line(snapshot: &Snapshot, zone: &TimeZone, now: Timestamp) -> String {
    let locale = snapshot.locale;
    let next = snapshot.next_ms;
    let paused = snapshot
        .paused
        .filter(|_| snapshot.mode == Mode::Active || snapshot.hold == Some(Hold::Paused));
    match (snapshot.mode, paused, snapshot.hold) {
        (_, Some(paused), _) => timed(
            snapshot,
            zone,
            now,
            paused.until_ms,
            "menu.pausedUntil",
            "menu.paused",
        ),
        (Mode::Passive, ..) => text(locale, "menu.passive", &[]),
        (Mode::NoGoal, ..) => text(locale, "menu.noGoal", &[]),
        (_, _, Some(Hold::GoalMet)) => {
            timed(snapshot, zone, now, next, "menu.goalMet", "menu.goalMet")
        }
        (_, _, Some(Hold::Asleep)) => {
            timed(snapshot, zone, now, next, "menu.asleepNext", "menu.asleep")
        }
        (_, _, Some(Hold::DayOff)) => {
            timed(snapshot, zone, now, next, "menu.dayOffNext", "menu.dayOff")
        }
        _ => timed(snapshot, zone, now, next, "menu.next", "menu.noNext"),
    }
}

/// The text with a 24-hour time, or the plain one when there is no time to show. The key ending in
/// `.day` adds the weekday when the time could be taken for an earlier one: 24 hours or more ahead,
/// past tomorrow, or tomorrow on a day off.
fn timed(
    snapshot: &Snapshot,
    zone: &TimeZone,
    now: Timestamp,
    at: Option<Ms>,
    with: &str,
    without: &str,
) -> String {
    let locale = snapshot.locale;
    let Some(at) = at.and_then(|ms| Timestamp::from_millisecond(ms).ok()) else {
        return text(locale, without, &[]);
    };
    let far = at.duration_since(now) >= jiff::SignedDuration::from_hours(24);
    let at = at.to_zoned_datetime(zone.clone());
    let time = at.strftime("%H:%M").to_string();
    let near = if snapshot.hold == Some(Hold::DayOff) {
        Ok(snapshot.day)
    } else {
        snapshot.day.tomorrow()
    };
    if far || near.is_ok_and(|near| at.date() > near) {
        let weekday = at.weekday().to_monday_one_offset();
        let day = text(locale, &format!("menu.weekday.{weekday}"), &[]);
        text(
            locale,
            &format!("{with}.day"),
            &[("day", &day), ("time", &time)],
        )
    } else {
        text(locale, with, &[("time", &time)])
    }
}

#[cfg(test)]
mod tests {
    use wavy_core::Paused;

    use super::*;
    use crate::test_snapshot;

    /// 2026-12-30 21:00 UTC.
    const AT: Ms = 1_798_664_400_000;

    fn now() -> Timestamp {
        Timestamp::from_millisecond(AT - 3_600_000).unwrap()
    }

    fn sao_paulo() -> TimeZone {
        TimeZone::fixed(jiff::tz::offset(-3))
    }

    #[test]
    fn lines_follow_the_language_and_the_system_zone() {
        let mut snapshot = Snapshot {
            pure_ml: 1000,
            goal_ml: Some(2000),
            next_ms: Some(AT),
            ..test_snapshot()
        };
        assert_eq!(amount_line(&snapshot), "1.000 de 2.000 ml");
        assert_eq!(
            status_line(&snapshot, &sao_paulo(), now()),
            "Próximo lembrete às 18:00"
        );
        snapshot.locale = Locale::En;
        assert_eq!(amount_line(&snapshot), "1,000 of 2,000 ml");
        assert_eq!(
            status_line(&snapshot, &TimeZone::UTC, now()),
            "Next reminder at 21:00"
        );
    }

    #[test]
    fn a_passive_diary_never_shows_a_goal_or_a_reminder() {
        let snapshot = Snapshot {
            mode: Mode::Passive,
            pure_ml: 500,
            goal_ml: Some(2000),
            next_ms: Some(AT),
            ..test_snapshot()
        };
        assert_eq!(amount_line(&snapshot), "500 ml");
        assert_eq!(
            status_line(&snapshot, &sao_paulo(), now()),
            "Só diário, sem lembretes"
        );
    }

    #[test]
    fn a_pause_wins_over_the_next_reminder() {
        let mut snapshot = Snapshot {
            paused: Some(Paused { until_ms: Some(AT) }),
            hold: Some(Hold::Paused),
            next_ms: Some(AT + 3_600_000),
            ..test_snapshot()
        };
        assert_eq!(
            status_line(&snapshot, &sao_paulo(), now()),
            "Pausado até 18:00"
        );
        snapshot.paused = Some(Paused { until_ms: None });
        assert_eq!(status_line(&snapshot, &sao_paulo(), now()), "Pausado");
        // Breaks can be paused without a water goal.
        snapshot.mode = Mode::NoGoal;
        assert_eq!(status_line(&snapshot, &sao_paulo(), now()), "Pausado");
        snapshot.hold = None;
        assert_ne!(status_line(&snapshot, &sao_paulo(), now()), "Pausado");
    }

    #[test]
    fn a_time_past_tomorrow_names_its_day() {
        // Friday evening, and Monday 2027-01-04 at 08:00 in Sao Paulo.
        let monday = 1_799_060_400_000;
        let evening = |day: i8| {
            let civil = jiff::civil::date(2027, 1, day).at(20, 0, 0, 0);
            sao_paulo().to_timestamp(civil).unwrap()
        };
        let line = |hold, locale, day: i8, next| {
            let snapshot = Snapshot {
                day: jiff::civil::date(2027, 1, day),
                next_ms: Some(next),
                hold,
                locale,
                ..test_snapshot()
            };
            status_line(&snapshot, &sao_paulo(), evening(day))
        };
        for (hold, en, pt) in [
            (
                None,
                "Next reminder on Monday at 08:00",
                "Próximo lembrete: segunda-feira às 08:00",
            ),
            (
                Some(Hold::GoalMet),
                "Goal met. Back on Monday at 08:00",
                "Meta batida. Volto segunda-feira às 08:00",
            ),
            (
                Some(Hold::DayOff),
                "Weekend off. Next reminder on Monday at 08:00",
                "Folga de fim de semana. Próximo lembrete: segunda-feira às 08:00",
            ),
        ] {
            assert_eq!(line(hold, Locale::En, 1, monday), en);
            assert_eq!(line(hold, Locale::PtBr, 1, monday), pt);
        }
        // On Sunday, 08:00 alone could be taken for the same morning.
        let sunday = line(Some(Hold::DayOff), Locale::En, 3, monday);
        assert_eq!(sunday, "Weekend off. Next reminder on Monday at 08:00");
        // An ordinary night and a met goal read as before.
        let asleep = line(Some(Hold::Asleep), Locale::En, 3, monday);
        assert_eq!(asleep, "Asleep. Next reminder at 08:00");
        let met = line(Some(Hold::GoalMet), Locale::En, 3, monday);
        assert_eq!(met, "Goal met. Back tomorrow");
        let snapshot = Snapshot {
            day: jiff::civil::date(2027, 1, 1),
            paused: Some(Paused {
                until_ms: Some(monday - 3_600_000),
            }),
            hold: Some(Hold::Paused),
            locale: Locale::En,
            ..test_snapshot()
        };
        assert_eq!(
            status_line(&snapshot, &sao_paulo(), evening(1)),
            "Paused until Monday at 07:00"
        );
    }

    #[test]
    fn a_time_24_hours_ahead_names_its_day() {
        // A silent Sunday at 01:00, paused until Monday 2027-01-04 at 07:00 in Sao Paulo.
        let monday = 1_799_056_800_000;
        let line = |locale, hours: i64, minutes: i64| {
            let snapshot = Snapshot {
                day: jiff::civil::date(2027, 1, 3),
                paused: Some(Paused {
                    until_ms: Some(monday),
                }),
                hold: Some(Hold::Paused),
                locale,
                ..test_snapshot()
            };
            let ahead = (hours * 60 + minutes) * 60_000;
            let now = Timestamp::from_millisecond(monday - ahead).unwrap();
            status_line(&snapshot, &sao_paulo(), now)
        };
        assert_eq!(line(Locale::En, 30, 0), "Paused until Monday at 07:00");
        assert_eq!(
            line(Locale::PtBr, 30, 0),
            "Pausado até segunda-feira às 07:00"
        );
        assert_eq!(line(Locale::En, 24, 0), "Paused until Monday at 07:00");
        assert_eq!(line(Locale::En, 23, 59), "Paused until 07:00");
        assert_eq!(line(Locale::PtBr, 23, 59), "Pausado até 07:00");
    }

    #[test]
    fn snooze_needs_a_water_reminder() {
        let mut s = Snapshot {
            mode: Mode::Active,
            paused: Some(Paused { until_ms: None }),
            next_ms: None,
            open_notice_id: None,
            ..test_snapshot()
        };
        assert!(!can_snooze(&s));
        s.paused = None;
        s.next_ms = Some(AT);
        assert!(can_snooze(&s));
        s.next_ms = None;
        s.open_notice_id = Some("water".into());
        assert!(can_snooze(&s));
        s.mode = Mode::Passive;
        assert!(!can_snooze(&s));
    }

    #[test]
    fn breaks_alone_can_be_paused() {
        let mut snapshot = Snapshot {
            mode: Mode::NoGoal,
            next_break: None,
            open_break: None,
            ..test_snapshot()
        };
        assert!(!can_pause(&snapshot));
        snapshot.next_break = Some(wavy_core::NextBreak {
            kind: wavy_core::BreakKind::Eyes,
            at_ms: AT,
        });
        assert!(can_pause(&snapshot));
    }

    #[test]
    fn every_catalogue_has_every_system_text() {
        let parse = |json: &str| -> std::collections::BTreeMap<String, String> {
            serde_json::from_str(json).unwrap()
        };
        let en = parse(include_str!("../../locales/en/system.json"));
        let pt = parse(include_str!("../../locales/pt-BR/system.json"));
        assert!(en.keys().eq(pt.keys()));
        let parameters = |text: &str| -> Vec<String> {
            let mut found: Vec<_> = text
                .split('{')
                .skip(1)
                .filter_map(|rest| rest.split_once('}').map(|(name, _)| name.to_owned()))
                .collect();
            found.sort();
            found
        };
        for (key, text) in &en {
            assert!(!text.is_empty() && !pt[key].is_empty(), "{key}");
            assert_eq!(parameters(text), parameters(&pt[key]), "{key}");
        }
        for weekday in 1..=7 {
            assert!(en.contains_key(&format!("menu.weekday.{weekday}")));
        }
        for duration in DURATIONS {
            assert!(en.contains_key(&format!("menu.pause.{}", duration.as_str())));
        }
        for panel in [Panel::Onboarding, Panel::History, Panel::Settings] {
            assert!(en.contains_key(&format!("window.{}", panel.as_str())));
        }
    }
}
