//! Native notifications through notify-rust. Reports refusals, so the caller can fall back.

use std::sync::Arc;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "linux")]
use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

use notify_rust::{Notification, NotificationResponse};
use serde::Serialize;

const LOG: &str = "log";
const SNOOZE: &str = "snooze";

/// What the user did with a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Log,
    Snooze,
    Open,
}

/// Mirrors `PermissionState` in `src/shared/contract.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Permission {
    Granted,
    Denied,
    /// Not asked yet, or this system offers no way to know.
    Unknown,
    Unsupported,
}

pub struct Message {
    pub id: String,
    pub body: String,
    pub log_label: String,
    /// `None` when this reminder may not be snoozed again.
    pub snooze_label: Option<String>,
    pub sound: bool,
}

#[derive(Debug)]
pub struct Refused;

type OnAnswer = Arc<dyn Fn(&str, Answer) + Send + Sync>;

pub struct Notifications {
    #[cfg_attr(not(windows), allow(dead_code))]
    app_id: String,
    on_answer: OnAnswer,
    /// Whether the last attempt failed.
    #[cfg(windows)]
    refused: AtomicBool,
    /// Kept so a reminder that no longer applies can be closed while its thread waits for an answer.
    #[cfg(target_os = "linux")]
    shown: Arc<Mutex<HashMap<String, Arc<notify_rust::NotificationHandle>>>>,
}

impl Notifications {
    pub fn new(app_id: String, on_answer: OnAnswer) -> Self {
        Self {
            app_id,
            on_answer,
            #[cfg(windows)]
            refused: AtomicBool::new(false),
            #[cfg(target_os = "linux")]
            shown: Arc::default(),
        }
    }

    /// `Ok` means the system took it. Do Not Disturb may still hide it.
    pub fn show(&self, message: &Message) -> Result<(), Refused> {
        let mut notification = Notification::new();
        notification.summary("Wavy");
        self.fill(&mut notification, message)?;
        let shown = notification.show();
        #[cfg(windows)]
        self.refused.store(shown.is_err(), Ordering::Relaxed);
        let handle = shown.map_err(|_| Refused)?;
        self.wait(message.id.clone(), handle);
        Ok(())
    }
}

fn add_buttons(notification: &mut Notification, message: &Message) {
    notification.action(LOG, &message.log_label);
    if let Some(label) = &message.snooze_label {
        notification.action(SNOOZE, label);
    }
}

fn answer(response: &NotificationResponse) -> Option<Answer> {
    match response {
        NotificationResponse::Default => Some(Answer::Open),
        NotificationResponse::Action(id) if id == LOG => Some(Answer::Log),
        NotificationResponse::Action(id) if id == SNOOZE => Some(Answer::Snooze),
        _ => None,
    }
}

#[cfg(windows)]
impl Notifications {
    fn fill(&self, notification: &mut Notification, message: &Message) -> Result<(), Refused> {
        // The subtitle is the second line. An empty one would leave a gap above the text.
        notification
            .subtitle(&message.body)
            // The buttons stop working once the toast leaves the screen, so keep it there longer.
            .timeout(notify_rust::Timeout::Never);
        // Only an installed app has a Start menu shortcut with this id. Development builds use
        // notify-rust's default id, because Windows silently drops toasts from unknown ones.
        if !cfg!(debug_assertions) {
            notification.app_id(&self.app_id);
        }
        // Without a name the toast is silent.
        if message.sound {
            notification.sound_name("Default");
        }
        add_buttons(notification, message);
        Ok(())
    }

    fn wait(&self, id: String, handle: notify_rust::NotificationHandle) {
        spawn_wait(id, handle, self.on_answer.clone());
    }

    /// notify-rust cannot remove a toast on Windows. It leaves the screen after 25 s by itself.
    pub fn dismiss(&self, _id: &str) {}

    /// Desktop apps need no permission on Windows. notify-rust cannot ask whether the user turned
    /// them off, so the only sign is a refusal.
    pub fn permission(&self) -> Permission {
        if self.refused.load(Ordering::Relaxed) {
            Permission::Denied
        } else {
            Permission::Granted
        }
    }

    /// Windows has no prompt for desktop apps.
    pub fn request_permission(&self) -> Permission {
        self.permission()
    }
}

#[cfg(target_os = "macos")]
impl Notifications {
    fn fill(&self, notification: &mut Notification, message: &Message) -> Result<(), Refused> {
        // Asking here would block the reminder loop until the user answers the system prompt.
        if self.permission() != Permission::Granted {
            return Err(Refused);
        }
        notification
            .id(message.id.as_str())
            .body(&message.body)
            // The reminder closes after 10 minutes. "Clear All" sends no event, so without a
            // limit the waiting thread would stay forever.
            .timeout(notify_rust::Timeout::Milliseconds(10 * 60 * 1000));
        if message.sound {
            notification.sound_name("Glass");
        }
        add_buttons(notification, message);
        Ok(())
    }

    fn wait(&self, id: String, handle: notify_rust::NotificationHandle) {
        spawn_wait(id, handle, self.on_answer.clone());
    }

    /// Waiting for the answer consumes the only handle that can close the notification, so an
    /// outdated one stays until its 10-minute limit. A late answer still logs, at most once.
    pub fn dismiss(&self, _id: &str) {}

    pub fn permission(&self) -> Permission {
        let Ok(settings) = notify_rust::get_notification_settings_blocking() else {
            return Permission::Unsupported;
        };
        // notify-rust does not export the enum's type, only its values.
        match format!("{:?}", settings.authorization_status).as_str() {
            "Authorized" | "Provisional" => Permission::Granted,
            "Denied" => Permission::Denied,
            _ => Permission::Unknown,
        }
    }

    /// Shows the system prompt the first time. Blocks until the user answers.
    pub fn request_permission(&self) -> Permission {
        match notify_rust::request_auth_blocking() {
            Ok(true) => Permission::Granted,
            Ok(false) => Permission::Denied,
            Err(_) => Permission::Unsupported,
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn spawn_wait(id: String, handle: notify_rust::NotificationHandle, on_answer: OnAnswer) {
    std::thread::spawn(move || {
        // An error means the system closed the notification without an answer.
        let _ = handle.wait_for_response(|response: &NotificationResponse| {
            if let Some(answer) = answer(response) {
                on_answer(&id, answer);
            }
        });
    });
}

#[cfg(target_os = "linux")]
impl Notifications {
    fn fill(&self, notification: &mut Notification, message: &Message) -> Result<(), Refused> {
        let abilities = notify_rust::get_capabilities().map_err(|_| Refused)?;
        notification
            .appname("Wavy")
            .icon("wavy")
            .body(&message.body);
        if message.sound {
            notification.sound_name("message-new-instant");
        } else {
            notification.hint(notify_rust::Hint::SuppressSound(true));
        }
        if abilities.iter().any(|ability| ability == "actions") {
            // This id makes a click on the body count as an answer. It needs no label.
            notification.action("default", "");
            add_buttons(notification, message);
        }
        Ok(())
    }

    fn wait(&self, id: String, handle: notify_rust::NotificationHandle) {
        let handle = Arc::new(handle);
        self.lock_shown().insert(id.clone(), handle.clone());
        let on_answer = self.on_answer.clone();
        let shown = self.shown.clone();
        std::thread::spawn(move || {
            zbus::block_on(
                handle.wait_for_action_async(|response: &NotificationResponse| {
                    if let Some(answer) = answer(response) {
                        on_answer(&id, answer);
                    }
                }),
            );
            shown
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&id);
        });
    }

    pub fn dismiss(&self, id: &str) {
        let handle = self.lock_shown().remove(id);
        if let Some(handle) = handle {
            zbus::block_on(handle.close_async());
        }
    }

    /// There is no permission on Linux, only a notification server that is there or not.
    pub fn permission(&self) -> Permission {
        match notify_rust::get_capabilities() {
            Ok(_) => Permission::Granted,
            Err(_) => Permission::Unsupported,
        }
    }

    pub fn request_permission(&self) -> Permission {
        self.permission()
    }

    fn lock_shown(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<String, Arc<notify_rust::NotificationHandle>>> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use notify_rust::CloseReason;

    use super::*;

    #[test]
    fn only_a_deliberate_action_counts_as_an_answer() {
        let action = |id: &str| answer(&NotificationResponse::Action(id.into()));
        assert_eq!(action("log"), Some(Answer::Log));
        assert_eq!(action("snooze"), Some(Answer::Snooze));
        assert_eq!(action("something else"), None);
        assert_eq!(answer(&NotificationResponse::Default), Some(Answer::Open));
        for reason in [CloseReason::Expired, CloseReason::Dismissed] {
            assert_eq!(answer(&NotificationResponse::Closed(reason)), None);
        }
    }

    #[test]
    fn a_reminder_that_cannot_be_snoozed_has_one_button() {
        let mut message = Message {
            id: "n".into(),
            body: "text".into(),
            log_label: "Log".into(),
            snooze_label: Some("Snooze".into()),
            sound: false,
        };
        let buttons = |message: &Message| {
            let mut notification = Notification::new();
            add_buttons(&mut notification, message);
            notification.actions
        };
        assert_eq!(buttons(&message), ["log", "Log", "snooze", "Snooze"]);
        message.snooze_label = None;
        assert_eq!(buttons(&message), ["log", "Log"]);
    }
}
