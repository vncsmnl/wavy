//! Wavy's shell: tray, windows, notifications and commands around `wavy_engine`.

mod commands;
mod icon;
mod logging;
mod platform;
mod reminders;
mod tray;
mod updates;
mod windows;

use std::path::{Path, PathBuf};
use std::sync::atomic::{
    AtomicBool,
    Ordering::{AcqRel, Acquire, Relaxed},
};
use std::sync::{Arc, Mutex, PoisonError};

use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use wavy_core::i18n::{resolve_locale, text};
use wavy_core::{ErrorCode, Language, Locale, Snapshot, Theme};
use wavy_engine::{Config, Engine, Scheduler, SystemClock};

use crate::logging::Log;
use crate::platform::autostart;
use crate::reminders::Reminders;
use crate::tray::Tray;
use crate::windows::{Panel, Windows};

/// Exists once the database is open.
struct Shell {
    engine: Arc<Engine>,
    reminders: Arc<Reminders>,
    scheduler: Mutex<Option<Scheduler>>,
    /// `None` when the log could not be opened.
    log: Option<Log>,
    log_folder: PathBuf,
    quitting: AtomicBool,
    onboarded: AtomicBool,
    locale: Mutex<Locale>,
    theme: Mutex<Theme>,
}

/// The user opened Wavy since the start, or since the last window closed. Kept apart from `Shell`,
/// because a second launch may arrive before the database is open.
#[derive(Default)]
struct Opened(AtomicBool);

/// Runs Wavy until the user quits.
pub fn run() {
    let app = tauri::Builder::default()
        // First, so a second launch stops before it touches anything.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| open(app)))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::add_entry,
            commands::edit_entry,
            commands::delete_entry,
            commands::get_settings,
            commands::check_updates,
            commands::open_update,
            commands::save_preferences,
            commands::set_autostart,
            commands::evaluate_profile,
            commands::save_profile,
            commands::get_history,
            commands::snooze,
            commands::pause,
            commands::request_notifications,
            commands::test_notification,
            commands::answer_break,
            commands::test_break,
            commands::export_data,
            commands::backup_now,
            commands::preview_import,
            commands::apply_import,
            commands::discard_import,
            commands::erase_all,
            commands::open_panel,
            commands::resize_widget,
            commands::start_dragging,
            commands::close_window,
            commands::quit,
        ])
        .on_window_event(windows::on_event)
        .manage(Windows::default())
        .manage(Opened::default())
        .setup(|app| {
            start(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!());
    // No event loop means no window to explain it in, for example without a display on Linux.
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut app = match app {
        Ok(app) => app,
        // The error may name folders, and the output may end up in a system log.
        Err(_) => {
            eprintln!("Wavy could not start");
            std::process::exit(1);
        }
    };
    // Only the menu bar, never the Dock. `Info.plist` says so for the launch, but the event loop sets
    // its own policy as it starts, so `setup` would be too late to choose it.
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    app.run(|app, event| match event {
        // Without a code, the request comes from the last window closing, not from Quit.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => {
            api.prevent_exit();
            quit_if_unreachable(app);
        }
        // Opening the app again on macOS does not start a second process.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => open(app),
        _ => {}
    });
}

fn start(app: &AppHandle) -> tauri::Result<()> {
    let folder = data_folder(app)?;
    create_private(&folder);
    let log_folder = folder.join("logs");
    let log = Log::open(&log_folder).ok();
    if let Some(log) = &log {
        log.install();
    }

    let system_languages: Vec<String> = sys_locale::get_locales().collect();
    let locale = resolve_locale(Language::System, &system_languages);
    let reminders = Arc::new(Reminders::new(app));
    let handle = app.clone();
    let opened = Engine::open_with_presence(
        Config {
            data_dir: folder,
            system_languages,
        },
        Arc::new(SystemClock),
        reminders.clone(),
        Arc::new(platform::presence::idle),
        Arc::new(move |snapshot| publish(&handle, snapshot)),
    )
    .and_then(|engine| Ok((engine.snapshot()?, Arc::new(engine))));
    let (snapshot, engine) = match opened {
        Ok(opened) => opened,
        Err(error) => {
            explain_and_exit(app, locale, error);
            return Ok(());
        }
    };

    app.manage(Shell {
        engine: engine.clone(),
        reminders,
        scheduler: Mutex::new(None),
        log,
        log_folder,
        quitting: AtomicBool::new(false),
        onboarded: AtomicBool::new(snapshot.onboarded),
        locale: Mutex::new(snapshot.locale),
        theme: Mutex::new(snapshot.theme),
    });
    // Only a choice is applied at the start: on Linux, `None` overrides the dark preference of a
    // desktop without the settings portal.
    if snapshot.theme != Theme::System {
        windows::apply_theme(app, snapshot.theme);
    }
    // Without a tray, a second launch still opens the widget.
    match Tray::create(app, snapshot.locale) {
        Ok(tray) => {
            app.manage(tray);
            tray::refresh(app, &snapshot);
        }
        Err(_) => tracing::error!("the tray icon could not be created"),
    }
    *lock(&app.state::<Shell>().scheduler) = Some(Scheduler::start(engine));
    updates::start(app.clone());
    tracing::info!(version = %app.package_info().version, "started");

    if !started_by_system() || app.state::<Opened>().0.load(Relaxed) {
        open(app);
    }
    Ok(())
}

/// What a launch by the user shows.
fn open(app: &AppHandle) {
    app.state::<Opened>().0.store(true, Relaxed);
    // Missing before the database is open, when `start` reads the line above, and while the error
    // message about it is on screen.
    let Some(shell) = app.try_state::<Shell>() else {
        return;
    };
    if shell.onboarded.load(Relaxed) {
        windows::show_widget(app);
    } else {
        windows::show_panel(app, Panel::Onboarding);
    }
}

fn started_by_system() -> bool {
    std::env::args().any(|argument| argument == autostart::FLAG)
        // macOS cannot pass the argument. A widget at every login would be worse than a click on
        // the icon after a start by hand.
        || (cfg!(target_os = "macos") && autostart::is_enabled())
}

/// Returns whether onboarding was just completed.
fn finish_onboarding(done: &AtomicBool, windows: &Windows, onboarded: bool) -> bool {
    // First, so whoever finds `done` set also finds the widget ready to open.
    if onboarded && !done.load(Acquire) {
        windows.onboarded();
    }
    !done.swap(onboarded, AcqRel) && onboarded
}

/// Called by the commands that change it: the end of setup, a restore and an erase. The snapshots in
/// `publish` cannot do it: one from before the command may still arrive after it.
fn note_onboarded(app: &AppHandle, shell: &Shell, onboarded: bool) {
    // Only here, never at start: repeating it would undo a choice made in the system's settings.
    // A development build must not register itself.
    if finish_onboarding(&shell.onboarded, &app.state::<Windows>(), onboarded)
        && !cfg!(debug_assertions)
    {
        autostart::set(true);
    }
}

/// Runs after every commit. While one snapshot is being delivered, its thread delivers the next too.
fn publish(app: &AppHandle, snapshot: &Snapshot) {
    let Some(shell) = app.try_state::<Shell>() else {
        return;
    };
    let old_locale = std::mem::replace(&mut *lock(&shell.locale), snapshot.locale);
    if old_locale != snapshot.locale {
        windows::retitle_panel(app, snapshot.locale);
    }
    let old_theme = std::mem::replace(&mut *lock(&shell.theme), snapshot.theme);
    if old_theme != snapshot.theme {
        windows::apply_theme(app, snapshot.theme);
    }
    tray::refresh(app, snapshot);
    let _ = app.emit("wavy://changed", snapshot);
}

/// Runs a menu or notification action. A failure opens the widget, because nothing else on
/// screen would show it.
fn act(
    app: &AppHandle,
    work: impl FnOnce(&Engine) -> wavy_engine::Result<Snapshot> + Send + 'static,
) {
    let app = app.clone();
    spawn_blocking(move || {
        if let Err(error) = work(&app.state::<Shell>().engine) {
            tracing::warn!(?error, "an action outside the windows failed");
            let _ = app.emit("wavy://fault", error);
            windows::show_widget(&app);
        }
    });
}

/// Without a tray, nobody would know that Wavy is still running after its first window closes.
/// Once onboarding is done, the reminders are the reason to stay.
fn quit_if_unreachable(app: &AppHandle) {
    // A new launch sets it again, and its window may take longer than the check below.
    app.state::<Opened>().0.store(false, Relaxed);
    let app = app.clone();
    // Asking for the tray may take a while, and this comes from the main thread.
    spawn_blocking(move || {
        let onboarding = app
            .try_state::<Shell>()
            .is_some_and(|shell| !shell.onboarded.load(Relaxed));
        if onboarding && !tray_is_visible(&app) && !app.state::<Opened>().0.load(Relaxed) {
            quit(&app);
        }
    });
}

/// Stops the reminders, then the process. The wait happens off the main thread, because a
/// reminder being shown may need it.
fn quit(app: &AppHandle) {
    let app = app.clone();
    spawn_blocking(move || {
        if let Some(shell) = app.try_state::<Shell>() {
            // A second Quit would find no scheduler and exit while the first still waits for it.
            if shell.quitting.swap(true, Relaxed) {
                return;
            }
            let scheduler = lock(&shell.scheduler).take();
            drop(scheduler);
        }
        tray::stop(&app);
        tracing::info!("stopped");
        app.exit(0);
    });
}

fn explain_and_exit(app: &AppHandle, locale: Locale, error: ErrorCode) {
    tracing::error!(?error, "the database could not be opened");
    let key = match error {
        ErrorCode::NewerSchema => "startup.newerSchema",
        _ => "startup.failed",
    };
    let handle = app.clone();
    app.dialog()
        .message(text(locale, key, &[]))
        .title("Wavy")
        .kind(MessageDialogKind::Error)
        .show(move |_| handle.exit(1));
}

fn locale(app: &AppHandle) -> Locale {
    *lock(&app.state::<Shell>().locale)
}

fn theme(app: &AppHandle) -> Theme {
    *lock(&app.state::<Shell>().theme)
}

/// Whether the user can see the tray icon.
fn tray_is_visible(app: &AppHandle) -> bool {
    #[cfg(target_os = "linux")]
    if !platform::tray_host::is_present() {
        return false;
    }
    app.try_state::<Tray>().is_some()
}

/// Local, not roaming: a database must not travel between computers while it is open.
fn data_folder(app: &AppHandle) -> tauri::Result<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("WAVY_DATA_DIR") {
        return Ok(folder.into());
    }
    app.path().app_local_data_dir()
}

/// The log is created before the engine runs, so the folder must be private from the start. A
/// failure shows up right after, when the engine opens the database.
fn create_private(folder: &Path) {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    let _ = builder.create(folder);
}

/// The guarded values are plain data, so a panic elsewhere cannot leave them half written.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
fn test_snapshot() -> Snapshot {
    Snapshot {
        day: jiff::civil::date(2026, 12, 30),
        pure_ml: 0,
        other_ml: 0,
        goal_ml: Some(2000),
        mode: wavy_core::Mode::Active,
        hold: None,
        next_ms: None,
        paused: None,
        level: 3,
        ignored: 0,
        message_id: String::new(),
        open_notice_id: None,
        water_due_now: false,
        next_break: None,
        open_break: None,
        interval_min: None,
        quick_ml: 250,
        snooze_min: 10,
        break_sound: false,
        onboarded: true,
        available_update: None,
        locale: Locale::PtBr,
        theme: wavy_core::Theme::System,
    }
}

#[cfg(test)]
mod tests {
    /// A command missing from either list compiles, and then every call to it is refused.
    #[test]
    fn every_command_is_declared_and_allowed() {
        let source = include_str!("lib.rs");
        let (_, list) = source.split_once("generate_handler![").unwrap();
        let (list, _) = list.split_once(']').unwrap();
        let build = include_str!("../build.rs");
        let allowed = concat!(
            include_str!("../capabilities/panel.json"),
            include_str!("../capabilities/widget.json")
        );
        let names: Vec<_> = list
            .split(',')
            .filter_map(|item| item.trim().strip_prefix("commands::"))
            .collect();
        assert!(names.len() > 20);
        for name in names {
            assert!(build.contains(&format!("\"{name}\"")), "{name} in build.rs");
            let permission = format!("\"allow-{}\"", name.replace('_', "-"));
            assert!(allowed.contains(&permission), "{name} in capabilities");
        }
    }
}
