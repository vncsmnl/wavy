//! What each system does differently. Nothing here knows about Tauri.

pub mod autostart;
#[cfg(target_os = "linux")]
mod bus;
pub mod motion;
pub mod notify;
#[cfg(target_os = "linux")]
pub mod tray_host;
