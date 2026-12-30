//! Start with the system. The system is the only place where the choice is stored.

use auto_launch::{
    AutoLaunch, AutoLaunchBuilder, LinuxLaunchMode, MacOSLaunchMode, WindowsEnableMode,
};

/// Tells a start with the system from a start by the user.
pub const FLAG: &str = "--autostart";

pub fn is_enabled() -> bool {
    launcher().is_some_and(|launcher| launcher.is_enabled().unwrap_or(false))
}

/// Returns the state the system reports afterwards, which may differ from the request.
pub fn set(enabled: bool) -> bool {
    let Some(launcher) = launcher() else {
        return false;
    };
    let result = if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    };
    if result.is_err() {
        tracing::warn!(enabled, "the system refused the autostart change");
    }
    launcher.is_enabled().unwrap_or(false)
}

fn launcher() -> Option<AutoLaunch> {
    AutoLaunchBuilder::new()
        .set_app_name("Wavy")
        .set_app_path(&executable()?)
        .set_args(&[FLAG])
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        // Registers the app itself and ignores the arguments, so `FLAG` never arrives on macOS.
        .set_macos_launch_mode(MacOSLaunchMode::SMAppService)
        .set_linux_launch_mode(LinuxLaunchMode::XdgAutostart)
        .build()
        .ok()
}

fn executable() -> Option<String> {
    // Inside an AppImage the executable sits in a mount that disappears on exit.
    #[cfg(target_os = "linux")]
    if let Ok(image) = std::env::var("APPIMAGE") {
        return Some(image);
    }
    let path = std::env::current_exe().ok()?;
    Some(path.to_str()?.to_owned())
}
