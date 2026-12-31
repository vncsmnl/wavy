/// Every command the windows may call. Declaring them closes them by default: each window gets
/// only what its file in `capabilities/` allows.
const COMMANDS: &[&str] = &[
    "get_snapshot",
    "add_entry",
    "edit_entry",
    "delete_entry",
    "get_settings",
    "save_preferences",
    "set_autostart",
    "evaluate_profile",
    "save_profile",
    "get_history",
    "snooze",
    "pause",
    "request_notifications",
    "test_notification",
    "answer_break",
    "test_break",
    "export_data",
    "backup_now",
    "preview_import",
    "apply_import",
    "discard_import",
    "erase_all",
    "check_updates",
    "open_update",
    "open_panel",
    "resize_widget",
    "start_dragging",
    "close_window",
    "quit",
];

fn main() {
    // Tauri does not watch the icons, so an old one would stay inside the executable.
    println!("cargo:rerun-if-changed=icons");
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    // A broken configuration must stop the build.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("the Tauri configuration is valid");
}
