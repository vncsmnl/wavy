//! Start with the system. The system is the only place where the choice is stored.

/// Tells a start with the system from a start by the user.
pub const FLAG: &str = "--autostart";

pub use platform::{is_enabled, remove, set};

#[cfg(not(target_os = "linux"))]
mod platform {
    use auto_launch::{AutoLaunch, AutoLaunchBuilder, MacOSLaunchMode, WindowsEnableMode};

    use super::FLAG;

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

    /// Returns true only when nothing is registered any more. A state that cannot be read counts as
    /// a failure.
    pub fn remove() -> bool {
        let Some(launcher) = launcher() else {
            return false;
        };
        // macOS refuses to remove what is not there, so only the state counts. `is_enabled` would miss
        // an entry that still waits for the user's approval.
        #[cfg(target_os = "macos")]
        {
            use smappservice_rs::{AppService, ServiceStatus, ServiceType};
            let _ = launcher.disable();
            matches!(
                AppService::new(ServiceType::MainApp).status(),
                ServiceStatus::NotRegistered | ServiceStatus::NotFound
            )
        }
        // Windows reports an entry disabled in the Task Manager as off, so both must agree.
        #[cfg(not(target_os = "macos"))]
        {
            launcher.disable().is_ok() && matches!(launcher.is_enabled(), Ok(false))
        }
    }

    fn launcher() -> Option<AutoLaunch> {
        AutoLaunchBuilder::new()
            .set_app_name("Wavy")
            .set_app_path(std::env::current_exe().ok()?.to_str()?)
            .set_args(&[FLAG])
            .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
            // Registers the app itself and ignores the arguments, so `FLAG` never arrives on macOS.
            .set_macos_launch_mode(MacOSLaunchMode::SMAppService)
            .build()
            .ok()
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

    use super::FLAG;

    const ENTRY: &str = "Wavy.desktop";

    pub fn is_enabled() -> bool {
        directory().is_some_and(|dir| enabled_in(&dir))
    }

    pub fn set(enabled: bool) -> bool {
        let Some(dir) = directory() else {
            return false;
        };
        let result = if enabled {
            std::env::current_exe().and_then(|path| enable_in(&dir, &path))
        } else {
            remove_from(&dir)
        };
        if result.is_err() {
            tracing::warn!(enabled, "the system refused the autostart change");
        }
        enabled_in(&dir)
    }

    pub fn remove() -> bool {
        directory().is_some_and(|dir| remove_from(&dir).is_ok())
    }

    fn directory() -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::home_dir().map(|home| home.join(".config")))?;
        Some(config.join("autostart"))
    }

    fn enabled_in(dir: &Path) -> bool {
        fs::read_to_string(dir.join(ENTRY)).is_ok_and(|entry| {
            !entry
                .lines()
                .filter_map(|line| line.split_once('='))
                .any(|(key, value)| {
                    matches!(
                        (key.trim(), value.trim()),
                        ("Hidden", "true") | ("X-GNOME-Autostart-enabled", "false")
                    )
                })
        })
    }

    fn enable_in(dir: &Path, path: &Path) -> io::Result<()> {
        let path = path
            .to_str()
            .filter(|path| {
                !path
                    .contains(|c: char| c.is_control() || matches!(c, '"' | '`' | '$' | '\\' | '%'))
            })
            .ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(dir)?;
        fs::write(
            dir.join(ENTRY),
            format!("[Desktop Entry]\nType=Application\nName=Wavy\nExec=\"{path}\" {FLAG}\n"),
        )
    }

    fn remove_from(dir: &Path) -> io::Result<()> {
        match fs::remove_file(dir.join(ENTRY)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn enable_check_and_remove() {
            let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
            let path = Path::new("/opt/Wavy App/wavy");
            enable_in(&dir, path).unwrap();
            let entry = fs::read_to_string(dir.join(ENTRY)).unwrap();
            assert!(entry.contains("Exec=\"/opt/Wavy App/wavy\" --autostart\n"));
            assert!(enabled_in(&dir));

            for disabled in ["Hidden=true", "X-GNOME-Autostart-enabled=false"] {
                fs::write(dir.join(ENTRY), format!("{entry}{disabled}\n")).unwrap();
                assert!(!enabled_in(&dir));
            }

            remove_from(&dir).unwrap();
            remove_from(&dir).unwrap();
            assert!(!dir.join(ENTRY).exists());
            fs::remove_dir(dir).unwrap();
        }

        #[test]
        fn refuses_paths_that_need_escaping() {
            let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
            for character in ['"', '`', '$', '\\', '%', '\n'] {
                let path = format!("/opt/wavy{character}");
                let error = enable_in(&dir, Path::new(&path)).unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
            }
            assert!(!dir.exists());
        }
    }
}
