//! What the windows may ask for. Names and arguments mirror `Commands` in `contract.ts`.

use std::path::PathBuf;

use jiff::ZonedDateTime;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};
use wavy_core::{
    BreakKind, BreakResponse, EntryEdit, ErrorCode, Evaluation, GoalInput, History, ImportPreview,
    NewEntry, Notice, NoticeStatus, PauseRequest, Preferences, Profile, Settings, Snapshot,
};
use wavy_engine::{Engine, ExportFormat, Result};

use crate::platform::autostart;
use crate::platform::notify::Permission;
use crate::windows::{self, Panel};
use crate::{Shell, logging, tray, tray_is_visible};

/// Stored settings plus what the system reports.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FullSettings {
    #[serde(flatten)]
    settings: Settings,
    autostart: bool,
    notifications: Permission,
    tray: bool,
    version: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileFormat {
    Json,
    Csv,
}

/// Storage, dialogs and system calls block, so they never run on the UI thread.
async fn blocking<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&AppHandle, &Shell) -> Result<T> + Send + 'static,
) -> Result<T> {
    spawn_blocking(move || work(&app, &app.state::<Shell>()))
        .await
        .unwrap_or(Err(ErrorCode::Internal))
}

async fn engine<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&Engine) -> Result<T> + Send + 'static,
) -> Result<T> {
    blocking(app, move |_, shell| work(&shell.engine)).await
}

#[tauri::command]
pub async fn check_updates(app: AppHandle) -> Result<Option<String>> {
    blocking(app, |_, shell| {
        shell.engine.check_updates(true, crate::updates::fetch)
    })
    .await
}

#[tauri::command]
pub async fn open_update(app: AppHandle) -> Result<()> {
    engine(app, |engine| {
        let version = engine
            .snapshot()?
            .available_update
            .ok_or(ErrorCode::Unsupported)?;
        crate::updates::open(&version)
    })
    .await
}

#[tauri::command]
pub async fn get_snapshot(app: AppHandle) -> Result<Snapshot> {
    engine(app, |engine| engine.snapshot()).await
}

#[tauri::command]
pub async fn add_entry(app: AppHandle, entry: NewEntry) -> Result<Snapshot> {
    engine(app, |engine| engine.add_entry(entry)).await
}

#[tauri::command]
pub async fn edit_entry(app: AppHandle, edit: EntryEdit) -> Result<Snapshot> {
    engine(app, |engine| engine.edit_entry(edit)).await
}

#[tauri::command]
pub async fn delete_entry(app: AppHandle, id: String) -> Result<Snapshot> {
    engine(app, move |engine| engine.delete_entry(&id)).await
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Result<FullSettings> {
    blocking(app, |app, shell| {
        Ok(FullSettings {
            settings: shell.engine.settings()?,
            autostart: autostart::is_enabled(),
            notifications: shell.reminders.notifications.permission(),
            tray: tray_is_visible(app),
            version: app.package_info().version.to_string(),
        })
    })
    .await
}

#[tauri::command]
pub async fn save_preferences(app: AppHandle, preferences: Preferences) -> Result<Snapshot> {
    engine(app, |engine| engine.save_preferences(preferences)).await
}

#[tauri::command]
pub async fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool> {
    blocking(app, move |_, _| Ok(autostart::set(enabled))).await
}

#[tauri::command]
pub async fn evaluate_profile(
    app: AppHandle,
    profile: Profile,
    food_ml: Option<u32>,
    drinks_ml: Option<u32>,
) -> Result<Evaluation> {
    engine(app, move |engine| {
        engine.evaluate(&profile, food_ml, drinks_ml)
    })
    .await
}

#[tauri::command]
pub async fn save_profile(app: AppHandle, profile: Profile, goal: GoalInput) -> Result<Snapshot> {
    blocking(app, |app, shell| {
        let snapshot = shell.engine.save_profile(profile, goal)?;
        crate::note_onboarded(app, shell, snapshot.onboarded);
        Ok(snapshot)
    })
    .await
}

#[tauri::command]
pub async fn get_history(app: AppHandle, from: Date, to: Date) -> Result<History> {
    engine(app, move |engine| engine.history(from, to)).await
}

#[tauri::command]
pub async fn snooze(app: AppHandle, notice_id: Option<String>) -> Result<Snapshot> {
    engine(app, move |engine| engine.snooze(notice_id.as_deref())).await
}

#[tauri::command]
pub async fn pause(app: AppHandle, duration: PauseRequest) -> Result<Snapshot> {
    engine(app, move |engine| engine.set_pause(duration)).await
}

#[tauri::command]
pub async fn request_notifications(app: AppHandle) -> Result<Permission> {
    blocking(app, |_, shell| {
        Ok(shell.reminders.notifications.request_permission())
    })
    .await
}

#[tauri::command]
pub async fn test_notification(app: AppHandle) -> Result<Notice> {
    let notice = engine(app.clone(), |engine| engine.test_notification()).await?;
    // Without a notification there is nothing to answer, and a quick answer may have come already.
    if notice.status == NoticeStatus::Accepted && notice.response.is_none() {
        tray::begin_water_test(&app, notice.id.clone());
    }
    Ok(notice)
}

#[tauri::command]
pub async fn answer_break(app: AppHandle, id: String, response: BreakResponse) -> Result<Snapshot> {
    engine(app, move |engine| engine.answer_break(&id, response)).await
}

#[tauri::command]
pub async fn test_break(app: AppHandle, kind: BreakKind) -> Result<Notice> {
    engine(app, move |engine| engine.test_break(kind)).await
}

#[tauri::command]
pub async fn export_data(window: WebviewWindow, format: FileFormat) -> Result<u32> {
    let app = window.app_handle().clone();
    blocking(app, move |_, shell| {
        let (name, extension, format) = match format {
            FileFormat::Json => ("JSON", "json", ExportFormat::Json),
            FileFormat::Csv => ("CSV", "csv", ExportFormat::Csv),
        };
        let today = ZonedDateTime::now().date();
        let path = chosen(
            file_dialog(&window)
                .add_filter(name, &[extension])
                .set_file_name(format!("wavy-{today}.{extension}"))
                .blocking_save_file(),
        )?;
        shell.engine.export(format, &path)
    })
    .await
}

#[tauri::command]
pub async fn backup_now(app: AppHandle) -> Result<()> {
    engine(app, |engine| engine.backup_now().map(drop)).await
}

#[tauri::command]
pub async fn preview_import(window: WebviewWindow) -> Result<ImportPreview> {
    let app = window.app_handle().clone();
    blocking(app, move |_, shell| {
        let path = chosen(
            file_dialog(&window)
                .add_filter("JSON", &["json"])
                .blocking_pick_file(),
        )?;
        shell.engine.preview_import(&path)
    })
    .await
}

#[tauri::command]
pub async fn discard_import(app: AppHandle, token: String) -> Result<()> {
    engine(app, move |engine| {
        engine.discard_import(&token);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn apply_import(app: AppHandle, token: String) -> Result<Snapshot> {
    blocking(app, move |app, shell| {
        let snapshot = shell.engine.apply_import(&token)?;
        crate::note_onboarded(app, shell, snapshot.onboarded);
        Ok(snapshot)
    })
    .await
}

#[tauri::command]
pub async fn erase_all(app: AppHandle, confirmed: bool) -> Result<Snapshot> {
    if !confirmed {
        return Err(ErrorCode::InvalidInput);
    }
    blocking(app, |app, shell| {
        // Each part runs even when another fails. After a failure the panel stays where it is,
        // so the user can try again.
        let erased = shell.engine.erase_all();
        // Asked again, because a failed erase may still have left an empty diary.
        if shell.engine.snapshot().is_ok_and(|now| !now.onboarded) {
            crate::note_onboarded(app, shell, false);
        }
        let unregistered = autostart::remove();
        // Last, because the other parts may log.
        let forgotten = match &shell.log {
            Some(log) => log.clear(),
            None => logging::remove_files(&shell.log_folder),
        };
        let snapshot = erased?;
        if !unregistered || forgotten.is_err() {
            return Err(ErrorCode::Storage);
        }
        windows::show_panel(app, Panel::Onboarding);
        Ok(snapshot)
    })
    .await
}

#[tauri::command]
pub async fn open_panel(app: AppHandle, panel: Panel) -> Result<()> {
    blocking(app, move |app, _| {
        windows::open_panel(app, panel).map_err(|_| ErrorCode::Internal)
    })
    .await
}

#[tauri::command]
pub async fn resize_widget(window: WebviewWindow, height: f64, form: bool) -> Result<()> {
    windows::resize_widget(&window, height, form).map_err(|_| ErrorCode::Internal)
}

#[tauri::command]
pub async fn start_dragging(window: WebviewWindow) -> Result<()> {
    windows::start_dragging(&window).map_err(|_| ErrorCode::Internal)
}

#[tauri::command]
pub async fn close_window(window: WebviewWindow) -> Result<()> {
    windows::close(&window).map_err(|_| ErrorCode::Internal)
}

#[tauri::command]
pub async fn quit(app: AppHandle) -> Result<()> {
    crate::quit(&app);
    Ok(())
}

fn file_dialog(window: &WebviewWindow) -> FileDialogBuilder<tauri::Wry> {
    window.dialog().file().set_parent(window)
}

/// `None` is what a closed dialog returns.
fn chosen(file: Option<FilePath>) -> Result<PathBuf> {
    file.ok_or(ErrorCode::Cancelled)?
        .into_path()
        .map_err(|_| ErrorCode::InvalidInput)
}
