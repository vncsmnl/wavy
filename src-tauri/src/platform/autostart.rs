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

/// An AppImage that was moved leaves an entry that starts nothing. Everything else in the entry
/// is kept: the user may have edited it.
#[cfg(target_os = "linux")]
pub fn repair() {
    let Some(home) = std::env::home_dir() else {
        return;
    };
    let file = home.join(".config/autostart/Wavy.desktop");
    let (Ok(entry), Some(path)) = (std::fs::read_to_string(&file), executable()) else {
        return;
    };
    let is_gone = |program: &str| matches!(std::fs::exists(program), Ok(false));
    if let Some(entry) = repaired(&entry, &path, is_gone)
        && std::fs::write(file, entry).is_err()
    {
        tracing::warn!("the autostart entry could not be repaired");
    }
}

/// The entry with `path` as its program. `None` when it is disabled or its program still exists.
#[cfg(any(target_os = "linux", test))]
fn repaired(entry: &str, path: &str, is_gone: impl Fn(&str) -> bool) -> Option<String> {
    let value = |key: &str| {
        entry.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim())
        })
    };
    if value("Hidden") == Some("true") || value("X-GNOME-Autostart-enabled") == Some("false") {
        return None;
    }
    let exec = value("Exec")?;
    let (program, arguments) = split_program(exec)?;
    // A bare name is looked up elsewhere, so it was not written by Wavy.
    if !program.starts_with('/') || !is_gone(&program) {
        return None;
    }
    let fixed = format!("\nExec={}{arguments}", quoted(path));
    // With the line break, because `TryExec` may hold the same path.
    Some(entry.replacen(&format!("\nExec={exec}"), &fixed, 1))
}

/// Splits an `Exec` line into the program and the raw rest. The file escapes backslashes once,
/// and the quotes inside the line once more. `None` when an escape is unknown.
#[cfg(any(target_os = "linux", test))]
fn split_program(exec: &str) -> Option<(String, &str)> {
    let (quoted, line) = match exec.strip_prefix('"') {
        Some(line) => (true, line),
        None => (false, exec),
    };
    let mut program = String::new();
    let mut letters = line.chars();
    loop {
        match letters.next() {
            Some('"') if quoted => break,
            Some(' ') if !quoted => {
                return Some((program, &line[line.len() - letters.as_str().len() - 1..]));
            }
            None if !quoted => break,
            None => return None,
            Some('\\') => match letters.next()? {
                's' => program.push(' '),
                't' => program.push('\t'),
                'n' => program.push('\n'),
                'r' => program.push('\r'),
                // One backslash after the first step, which escapes the letter that follows.
                '\\' => match letters.next()? {
                    '\\' if letters.next()? == '\\' => program.push('\\'),
                    letter @ ('"' | '`' | '$') => program.push(letter),
                    _ => return None,
                },
                _ => return None,
            },
            // A percent sign is written twice.
            Some('%') if letters.next()? == '%' => program.push('%'),
            Some('%') => return None,
            Some(letter) => program.push(letter),
        }
    }
    Some((program, letters.as_str()))
}

#[cfg(any(target_os = "linux", test))]
fn quoted(path: &str) -> String {
    let mut quoted = String::from('"');
    for letter in path.chars() {
        match letter {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => quoted.extend(['\\', '\\', letter]),
            '%' => quoted.push_str("%%"),
            '\t' => quoted.push_str(r"\t"),
            '\n' => quoted.push_str(r"\n"),
            '\r' => quoted.push_str(r"\r"),
            _ => quoted.push(letter),
        }
    }
    quoted.push('"');
    quoted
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

    #[test]
    fn a_moved_app_changes_only_its_own_path() {
        let entry = |exec: &str| {
            format!("[Desktop Entry]\nTryExec=/old dir/Wavy\nExec={exec} --mine\nOnlyShowIn=KDE;\n")
        };
        let old = entry(r#""/old dir/Wavy""#);
        assert_eq!(
            repaired(&old, "/new dir/100%/Wavy", |program| program
                == "/old dir/Wavy"),
            Some(entry(r#""/new dir/100%%/Wavy""#))
        );
        assert_eq!(repaired(&old, "/new/Wavy", |_| false), None, "still there");
    }

    #[test]
    fn a_disabled_or_foreign_entry_is_left_alone() {
        for entry in [
            "Exec=/old/Wavy --autostart\nHidden=true",
            "Exec=/old/Wavy --autostart\nX-GNOME-Autostart-enabled=false",
            "Exec=wavy --autostart",
            "Exec=\"/old/Wavy",
            "Name=Wavy",
        ] {
            assert_eq!(repaired(entry, "/new/Wavy", |_| true), None, "{entry}");
        }
    }

    #[test]
    fn any_path_survives_being_written_and_read() {
        for path in [
            "/a/Wavy",
            "/a b/Wavy (1).AppImage",
            "/a/$x `y` \"z\"",
            r"/a/\ \\b\t",
            "/a/100% \t\n\r",
        ] {
            let exec = format!("{} --autostart", quoted(path));
            assert_eq!(
                split_program(&exec),
                Some((path.to_owned(), " --autostart"))
            );
        }
        assert_eq!(
            split_program("/a/100%% --autostart"),
            Some(("/a/100%".to_owned(), " --autostart"))
        );
        // As auto-launch 0.6.1 writes it.
        assert_eq!(
            split_program(r#""/a/\\$x \\\\\t y" --autostart"#),
            Some(("/a/$x \\\t y".to_owned(), " --autostart"))
        );
    }
}
