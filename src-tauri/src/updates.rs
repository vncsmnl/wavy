use crate::{Shell, platform::notify::Message};
use std::{process::Command, thread, time::Duration};
use tauri::{AppHandle, Manager};
use wavy_core::{ErrorCode, Locale, i18n::text};
use wavy_engine::{ReminderAction, Result, version_number};

#[cfg(windows)]
fn windows_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("SystemRoot").map(Into::into)
}

/// Returns the address the page of the latest release leads to, without opening it. GitHub's API
/// would say more, but refuses after 60 questions an hour from everyone behind the same connection.
pub fn fetch(allowed: &dyn Fn() -> bool) -> Option<String> {
    if cfg!(any(debug_assertions, test)) || !allowed() {
        return None;
    }
    use std::{io::Read, process::Stdio};
    const LIMIT: u64 = 1024;
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let root = windows_dir()?;
        let native = root.join(r"Sysnative\curl.exe");
        let mut cmd = Command::new(if cfg!(target_arch = "x86") && native.exists() {
            native
        } else {
            root.join(r"System32\curl.exe")
        });
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("/usr/bin/curl");
    // Ignore personal curl settings. No redirects, retries, cookies or credentials.
    let mut child = cmd
        .args([
            "-q",
            "--silent",
            "--fail",
            "--proto",
            "=https",
            "--max-time",
            "8",
            "--head",
            "--output",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
            "--user-agent",
            "Wavy",
            "--write-out",
            "%{redirect_url}",
            "https://github.com/vncsmnl/wavy/releases/latest",
        ])
        .env_remove("SSLKEYLOGFILE")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let pipe = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut address = String::new();
        pipe.take(LIMIT).read_to_string(&mut address).ok()?;
        Some(address)
    });
    while child.try_wait().ok()?.is_none() {
        if !allowed() {
            let _ = child.kill();
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let status = child.wait().ok()?;
    let address = reader.join().ok()??;
    status.success().then_some(address)
}

pub fn open(version: &str) -> Result<()> {
    version_number(version).ok_or(ErrorCode::Unsupported)?;
    let url = format!("https://github.com/vncsmnl/wavy/releases/tag/v{version}");
    #[cfg(windows)]
    let mut command = Command::new(
        windows_dir()
            .ok_or(ErrorCode::Unsupported)?
            .join("explorer.exe"),
    );
    #[cfg(target_os = "macos")]
    let mut command = Command::new("/usr/bin/open");
    #[cfg(target_os = "linux")]
    let mut command = Command::new("/usr/bin/xdg-open");
    let mut child = command
        .arg(url)
        .spawn()
        .map_err(|_| ErrorCode::Unsupported)?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn label(locale: Locale, version: &str) -> String {
    text(locale, "menu.update", &[("version", version)])
}

fn notification_body(locale: Locale, version: &str) -> String {
    text(locale, "notification.update", &[("version", version)])
}

pub fn start(app: AppHandle) {
    if cfg!(any(debug_assertions, test)) {
        return;
    }
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(180));
        let shell = app.state::<Shell>();
        while !shell.quitting.load(std::sync::atomic::Ordering::Relaxed) {
            let engine = &shell.engine;
            let _ = engine.check_updates(false, fetch);
            if let Ok(Some((locale, version, previous))) = engine.claim_update() {
                let message = Message {
                    id: format!("update:{version}"),
                    body: notification_body(locale, &version),
                    main_label: text(locale, "notification.release", &[]),
                    main_action: ReminderAction::Done,
                    snooze_label: None,
                    sound: false,
                };
                if shell.reminders.notifications.show(&message).is_err() {
                    let _ = engine.retry_update(&version, previous.as_deref());
                }
            }
            thread::sleep(Duration::from_secs(60));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_in_tests() {
        assert!(fetch(&|| true).is_none());
    }
    #[test]
    fn notification_sentences() {
        assert_eq!(
            notification_body(Locale::En, "0.6.0"),
            "Version 0.6.0 is available."
        );
        assert_eq!(
            notification_body(Locale::PtBr, "0.6.0"),
            "A versão 0.6.0 está disponível."
        );
    }
    #[test]
    fn menu_lines() {
        assert_eq!(label(Locale::En, "0.5.1"), "Version 0.5.1 available…");
        assert_eq!(label(Locale::PtBr, "0.5.1"), "Versão 0.5.1 disponível…");
    }
}
