//! Reads whether the user asked the system for less motion.

/// Call it on the main thread, which GTK requires. An unknown answer counts as no.
#[cfg(windows)]
pub fn is_reduced() -> bool {
    windows::UI::ViewManagement::UISettings::new()
        .and_then(|settings| settings.AnimationsEnabled())
        .is_ok_and(|enabled| !enabled)
}

#[cfg(target_os = "macos")]
pub fn is_reduced() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(target_os = "linux")]
pub fn is_reduced() -> bool {
    use gtk::prelude::GtkSettingsExt;
    gtk::is_initialized_main_thread()
        && gtk::Settings::default().is_some_and(|settings| !settings.is_gtk_enable_animations())
}
