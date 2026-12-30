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

/// Returns true only when nothing is registered any more. A state that cannot be read counts as
/// a failure.
pub fn remove() -> bool {
    let Some(launcher) = launcher() else {
        return false;
    };
    // macOS refuses to remove what is not there.
    let removed = launcher.disable().is_ok() || cfg!(target_os = "macos");
    // Windows reports an entry disabled in the Task Manager as off, so both must agree.
    removed && matches!(launcher.is_enabled(), Ok(false))
}

/// An AppImage that was moved or replaced leaves an entry that starts nothing. Only an enabled
/// one is rewritten: a missing or disabled one is the user's choice.
#[cfg(target_os = "linux")]
pub fn repair() {
    let entry = std::env::home_dir()
        .map(|home| home.join(".config/autostart/Wavy.desktop"))
        .and_then(|path| std::fs::read_to_string(path).ok());
    let (Some(entry), Some(path)) = (entry, executable()) else {
        return;
    };
    if is_outdated(&entry, &path) {
        set(true);
    }
}

/// Whether an enabled autostart entry starts something other than `path`.
#[cfg(any(target_os = "linux", test))]
fn is_outdated(entry: &str, path: &str) -> bool {
    let value = |key: &str| {
        entry.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim())
        })
    };
    let disabled =
        value("Hidden") == Some("true") || value("X-GNOME-Autostart-enabled") == Some("false");
    !disabled && value("Exec").is_some_and(|exec| program(exec) != path)
}

/// The first word of an `Exec` line. The file escapes backslashes once, and the quotes inside
/// the line once more.
#[cfg(any(target_os = "linux", test))]
fn program(exec: &str) -> String {
    let line = exec.replace("\\\\", "\\");
    let (quoted, line) = match line.strip_prefix('"') {
        Some(rest) => (true, rest),
        None => (false, line.as_str()),
    };
    let mut program = String::new();
    let mut letters = line.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' if quoted => break,
            ' ' if !quoted => break,
            '\\' if quoted => program.extend(letters.next()),
            // A percent sign is written twice.
            '%' => program.extend(letters.next()),
            _ => program.push(letter),
        }
    }
    program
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

#[cfg(test)]
mod tests {
    use super::*;

    /// As auto-launch writes it.
    fn entry(exec: &str, more: &str) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nVersion=1.0\nName=Wavy\nExec={exec} --autostart\n\
             StartupNotify=false\nTerminal=false{more}"
        )
    }

    #[test]
    fn a_moved_app_makes_an_enabled_entry_outdated() {
        let entry = entry("/home/a/Wavy.AppImage", "");
        assert!(!is_outdated(&entry, "/home/a/Wavy.AppImage"));
        assert!(is_outdated(&entry, "/home/a/apps/Wavy.AppImage"));
    }

    #[test]
    fn a_disabled_entry_is_left_alone() {
        for off in ["\nHidden=true", "\nX-GNOME-Autostart-enabled=false"] {
            assert!(!is_outdated(&entry("/old/Wavy", off), "/new/Wavy"), "{off}");
        }
        let on = entry("/old/Wavy", "\nX-GNOME-Autostart-enabled=true");
        assert!(is_outdated(&on, "/new/Wavy"));
    }

    #[test]
    fn special_characters_in_the_path_are_understood() {
        for (exec, path) in [
            (
                r#""/home/a b/Wavy (1).AppImage""#,
                "/home/a b/Wavy (1).AppImage",
            ),
            (r#""/a/\\$x \\\\ y""#, r"/a/$x \ y"),
            ("/a/100%%", "/a/100%"),
        ] {
            assert_eq!(program(&format!("{exec} --autostart")), path);
        }
    }
}
