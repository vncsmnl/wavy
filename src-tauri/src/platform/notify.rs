//! Native notifications. Reports refusals, so the caller can fall back.

use std::sync::Arc;
#[cfg(not(windows))]
use std::time::Duration;

#[cfg(target_os = "linux")]
use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

#[cfg(not(windows))]
use notify_rust::{Notification, NotificationResponse};
use serde::Serialize;

const LOG: &str = "log:";
const SNOOZE: &str = "snooze";

/// How long to wait for an answer. The system may lose a notification without a word, and a wait
/// without an end would keep its thread forever.
#[cfg(not(windows))]
const ANSWER_LIMIT: Duration = Duration::from_secs(60 * 60);

/// What the user did with a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The volume printed on the button.
    Log(u32),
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
    /// Not asked yet, or the system did not say.
    Unknown,
    Unsupported,
}

pub struct Message {
    pub id: String,
    pub body: String,
    pub log_label: String,
    pub log_ml: u32,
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
    /// Kept so a reminder that no longer applies can be closed.
    #[cfg(target_os = "linux")]
    shown: Arc<Mutex<HashMap<String, Arc<notify_rust::NotificationHandle>>>>,
}

impl Notifications {
    pub fn new(app_id: String, on_answer: OnAnswer) -> Self {
        Self {
            app_id,
            on_answer,
            #[cfg(target_os = "linux")]
            shown: Arc::default(),
        }
    }
}

/// The action and the label of each button.
fn buttons(message: &Message) -> Vec<(String, &str)> {
    // The volume travels with the button, because the quick volume may change before the press.
    let mut buttons = vec![(
        format!("{LOG}{}", message.log_ml),
        message.log_label.as_str(),
    )];
    if let Some(label) = &message.snooze_label {
        buttons.push((SNOOZE.to_owned(), label));
    }
    buttons
}

/// `None` as the action is a click on the notification itself.
fn answer(action: Option<&str>) -> Option<Answer> {
    match action {
        None => Some(Answer::Open),
        Some(SNOOZE) => Some(Answer::Snooze),
        Some(action) => {
            let ml = action.strip_prefix(LOG)?.parse().ok()?;
            Some(Answer::Log(ml))
        }
    }
}

#[cfg(not(windows))]
fn answer_to(response: &NotificationResponse) -> Option<Answer> {
    match response {
        NotificationResponse::Default => answer(None),
        NotificationResponse::Action(action) => answer(Some(action)),
        _ => None,
    }
}

#[cfg(not(windows))]
fn add_buttons(notification: &mut Notification, message: &Message) {
    for (action, label) in buttons(message) {
        notification.action(&action, label);
    }
}

#[cfg(windows)]
mod toast {
    use tauri_winrt_notification::{Duration, Sound, Toast};
    use windows::UI::Notifications::{NotificationSetting, ToastNotificationManager};
    use windows::core::HSTRING;

    use super::{Message, Notifications, Permission, Refused, answer, buttons};

    impl Notifications {
        /// `Ok` means the system took it. Do Not Disturb may still hide it.
        pub fn show(&self, message: &Message) -> Result<(), Refused> {
            // Windows accepts a toast from a blocked app and then drops it without an error.
            if self.permission() == Permission::Denied {
                return Err(Refused);
            }
            let id = message.id.clone();
            let on_answer = self.on_answer.clone();
            let mut toast = Toast::new(self.toast_id())
                .title("Wavy")
                .text1(&message.body)
                // `None` makes the toast silent.
                .sound(message.sound.then_some(Sound::Default))
                .duration(Duration::Long)
                .on_activated(move |action| {
                    if let Some(answer) = answer(action.as_deref()) {
                        on_answer(&id, answer);
                    }
                    Ok(())
                });
            for (action, label) in buttons(message) {
                toast = toast.add_button(label, &action);
            }
            toast.show().map_err(|_| Refused)
        }

        /// The crate gives its toasts no tag, so Windows cannot find one to remove. It leaves the
        /// screen after 25 s by itself.
        pub fn dismiss(&self, _id: &str) {}

        pub fn permission(&self) -> Permission {
            let id = HSTRING::from(self.toast_id());
            let setting = ToastNotificationManager::CreateToastNotifierWithId(&id)
                .and_then(|notifier| notifier.Setting());
            match setting {
                Ok(NotificationSetting::Enabled) => Permission::Granted,
                Ok(_) => Permission::Denied,
                // Windows does not know the app before its first toast.
                Err(_) => Permission::Unknown,
            }
        }

        /// Windows has no prompt for desktop apps.
        pub fn request_permission(&self) -> Permission {
            self.permission()
        }

        /// Only an installed app has a Start menu shortcut with Wavy's id, and Windows silently
        /// drops toasts from unknown ones. Development builds borrow the id of PowerShell.
        fn toast_id(&self) -> &str {
            if cfg!(debug_assertions) {
                Toast::POWERSHELL_APP_ID
            } else {
                &self.app_id
            }
        }
    }
}

#[cfg(target_os = "macos")]
impl Notifications {
    /// `Ok` means the system took it. A Focus may still hide it.
    pub fn show(&self, message: &Message) -> Result<(), Refused> {
        // Asking here would block the reminder loop until the user answers the system prompt.
        if self.permission() != Permission::Granted {
            return Err(Refused);
        }
        let mut notification = Notification::new();
        notification
            .summary("Wavy")
            .id(message.id.as_str())
            .body(&message.body)
            // "Clear All" sends no event.
            .timeout(ANSWER_LIMIT);
        if message.sound {
            notification.sound_name("Glass");
        }
        add_buttons(&mut notification, message);
        let handle = notification.show().map_err(|_| Refused)?;

        let id = message.id.clone();
        let on_answer = self.on_answer.clone();
        std::thread::spawn(move || {
            // An error means the system closed the notification without an answer.
            let _ = handle.wait_for_response(|response: &NotificationResponse| {
                if let Some(answer) = answer_to(response) {
                    on_answer(&id, answer);
                }
            });
        });
        Ok(())
    }

    pub fn dismiss(&self, id: &str) {
        // Outside an app bundle there is no notification centre, and asking for it aborts.
        if self.permission() == Permission::Granted {
            mac_usernotifications::blocking::cancel_pending(id);
            mac_usernotifications::blocking::close_delivered(id);
        }
    }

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

#[cfg(target_os = "linux")]
mod desktop {
    use std::sync::MutexGuard;

    use notify_rust::NotificationHandle;

    use super::*;
    use crate::platform::bus::{CALL_LIMIT, call, within};

    const SERVICE: &str = "org.freedesktop.Notifications";

    impl Notifications {
        /// `Ok` means the system took it. Do Not Disturb may still hide it.
        pub fn show(&self, message: &Message) -> Result<(), Refused> {
            let has_buttons = abilities()
                .ok_or(Refused)?
                .iter()
                .any(|ability| ability == "actions");
            let mut notification = Notification::new();
            notification
                .summary("Wavy")
                .appname("Wavy")
                .icon("wavy")
                .body(&message.body);
            if message.sound {
                notification.sound_name("message-new-instant");
            } else {
                notification.hint(notify_rust::Hint::SuppressSound(true));
            }
            if has_buttons {
                // This id makes a click on the body count as an answer. It needs no label.
                notification.action("default", "");
                add_buttons(&mut notification, message);
            }
            let handle = within(CALL_LIMIT, notification.show_async())
                .and_then(Result::ok)
                .ok_or(Refused)?;
            self.keep(message.id.clone(), Arc::new(handle), has_buttons);
            Ok(())
        }

        fn keep(&self, id: String, handle: Arc<NotificationHandle>, has_buttons: bool) {
            if !has_buttons {
                // Nothing to wait for, so nothing would ever remove the older ones.
                self.lock_shown().clear();
            }
            self.lock_shown().insert(id.clone(), handle.clone());
            if !has_buttons {
                return;
            }
            let on_answer = self.on_answer.clone();
            let shown = self.shown.clone();
            std::thread::spawn(move || {
                let wait = handle.wait_for_action_async(|response: &NotificationResponse| {
                    if let Some(answer) = answer_to(response) {
                        on_answer(&id, answer);
                    }
                });
                within(ANSWER_LIMIT, wait);
                lock(&shown).remove(&id);
            });
        }

        pub fn dismiss(&self, id: &str) {
            let handle = self.lock_shown().remove(id);
            if let Some(handle) = handle {
                within(CALL_LIMIT, handle.close_async());
            }
        }

        /// There is no permission on Linux, only a notification server that is there or not.
        pub fn permission(&self) -> Permission {
            match abilities() {
                Some(_) => Permission::Granted,
                None => Permission::Unsupported,
            }
        }

        pub fn request_permission(&self) -> Permission {
            self.permission()
        }

        fn lock_shown(&self) -> MutexGuard<'_, HashMap<String, Arc<NotificationHandle>>> {
            lock(&self.shown)
        }
    }

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the notification server can do. `None` without a server.
    fn abilities() -> Option<Vec<String>> {
        let path = "/org/freedesktop/Notifications";
        let ask = call(SERVICE, path, SERVICE, "GetCapabilities", &());
        within(CALL_LIMIT, ask)?.ok()?.body().deserialize().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_deliberate_action_counts_as_an_answer() {
        assert_eq!(answer(Some("log:250")), Some(Answer::Log(250)));
        assert_eq!(answer(Some("snooze")), Some(Answer::Snooze));
        assert_eq!(answer(None), Some(Answer::Open));
        for other in ["log", "log:", "log:a lot", "something else"] {
            assert_eq!(answer(Some(other)), None, "{other}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn a_closed_notification_is_no_answer() {
        use notify_rust::CloseReason;
        for reason in [CloseReason::Expired, CloseReason::Dismissed] {
            assert_eq!(answer_to(&NotificationResponse::Closed(reason)), None);
        }
    }

    #[test]
    fn every_button_leads_to_its_answer() {
        let mut message = Message {
            id: "n".into(),
            body: "text".into(),
            log_label: "Log 350".into(),
            log_ml: 350,
            snooze_label: Some("Snooze".into()),
            sound: false,
        };
        let answers = |message: &Message| -> Vec<_> {
            let buttons = buttons(message);
            let answers = buttons.iter().map(|(action, _)| answer(Some(action)));
            answers.collect()
        };
        assert_eq!(
            answers(&message),
            [Some(Answer::Log(350)), Some(Answer::Snooze)]
        );
        // One that cannot be snoozed again.
        message.snooze_label = None;
        assert_eq!(answers(&message), [Some(Answer::Log(350))]);
    }
}
