//! What each system does differently. Nothing here knows about Tauri.

pub mod autostart;
pub mod notify;
#[cfg(target_os = "linux")]
pub mod tray_host;
