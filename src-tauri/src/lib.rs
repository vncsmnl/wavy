use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, RunEvent};

/// Runs Wavy until the user quits from the tray menu.
pub fn run() {
    tauri::Builder::default()
        .setup(|app| Ok(create_tray(app)?))
        .build(tauri::generate_context!())
        .expect("failed to start Wavy")
        .run(|_app, event| {
            // Without a code, the request comes from the last window closing, not from Quit.
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

fn create_tray(app: &mut App) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);

    let quit = MenuItem::with_id(app, "quit", "Quit Wavy", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("main")
        .menu(&Menu::with_items(app, &[&quit])?)
        .on_menu_event(|app, event| {
            if event.id() == "quit" {
                app.exit(0);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
