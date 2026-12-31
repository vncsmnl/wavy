//! Native notifications. Reports refusals, so the caller can fall back.

use std::collections::HashMap;
use std::sync::Arc;
#[cfg(not(windows))]
use std::time::Duration;

#[cfg(any(windows, target_os = "linux"))]
use std::sync::Mutex;

#[cfg(target_os = "linux")]
use std::sync::PoisonError;

#[cfg(target_os = "macos")]
use mac_usernotifications::AuthorizationStatus;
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
    Done,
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
    pub main_label: String,
    pub main_action: wavy_engine::ReminderAction,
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
    /// The server's number of each notification, to close a reminder that no longer applies.
    /// Kept after an action answer because a server may leave the notification on screen until
    /// `dismiss`; removed when the notification closes or its wait ends without an answer.
    #[cfg(target_os = "linux")]
    shown: Arc<Mutex<HashMap<String, u32>>>,
    #[cfg(windows)]
    toasts: Mutex<HashMap<String, windows::UI::Notifications::ToastNotification>>,
}

impl Notifications {
    pub fn new(app_id: String, on_answer: OnAnswer) -> Self {
        let notifications = Self {
            app_id,
            on_answer,
            #[cfg(target_os = "linux")]
            shown: Arc::default(),
            #[cfg(windows)]
            toasts: Mutex::default(),
        };
        #[cfg(windows)]
        notifications.clear_breaks();
        notifications
    }
}

/// The action and the label of each button.
fn buttons(message: &Message) -> Vec<(String, &str)> {
    if message.id.starts_with("update:") {
        return vec![("release".into(), &message.main_label)];
    }
    // The volume travels with the button, because the quick volume may change before the press.
    let action = match message.main_action {
        wavy_engine::ReminderAction::Log(ml) => format!("{LOG}{ml}"),
        wavy_engine::ReminderAction::Done => "done".to_owned(),
    };
    let mut buttons = vec![(action, message.main_label.as_str())];
    if let Some(label) = &message.snooze_label {
        buttons.push((SNOOZE.to_owned(), label));
    }
    buttons
}

/// `None` as the action is a click on the notification itself.
fn answer(action: Option<&str>) -> Option<Answer> {
    match action {
        None | Some("release") => Some(Answer::Open),
        Some("done") => Some(Answer::Done),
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

/// Removes a Linux notification id once its wait ends without an answer, unless a newer entry
/// replaced the same key. Answered notifications stay for `dismiss` to close them.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn forget_shown(shown: &mut HashMap<String, u32>, id: &str, number: u32, answered: bool) {
    if !answered && shown.get(id) == Some(&number) {
        shown.remove(id);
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
    use std::fmt::Write;
    use std::sync::PoisonError;

    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::{
        NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
    };
    use windows::core::{HSTRING, IInspectable, Interface, h};

    const WATER_GROUP: &HSTRING = h!("wavywater");
    const BREAK_GROUP: &HSTRING = h!("wavybreak");

    use super::{Message, Notifications, Permission, Refused, answer, buttons};

    impl Notifications {
        /// `Ok` means the system took it. Do Not Disturb may still hide it.
        pub fn show(&self, message: &Message) -> Result<(), Refused> {
            // Windows accepts a toast from a blocked app and then drops it without an error.
            if self.permission() == Permission::Denied {
                return Err(Refused);
            }
            self.show_toast(message).map_err(|_| Refused)
        }

        fn show_toast(&self, message: &Message) -> windows::core::Result<()> {
            let (group, tag) = toast_key(&message.id);
            let xml = XmlDocument::new()?;
            xml.LoadXml(&HSTRING::from(toast_xml(message)))?;
            let toast = ToastNotification::CreateToastNotification(&xml)?;
            toast.SetTag(&tag)?;
            toast.SetGroup(group)?;
            let id = message.id.clone();
            let callback = self.on_answer.clone();
            toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
                move |_, args| {
                    let action = args
                        .as_ref()
                        .and_then(|args| args.cast::<ToastActivatedEventArgs>().ok())
                        .and_then(|args| args.Arguments().ok())
                        .filter(|args| !args.is_empty())
                        .map(|args| args.to_string());
                    if let Some(answer) = answer(action.as_deref()) {
                        callback(&id, answer);
                    }
                    Ok(())
                },
            ))?;
            let app_id = HSTRING::from(self.toast_id());
            let notifier = ToastNotificationManager::CreateToastNotifierWithId(&app_id)?;
            notifier.Show(&toast)?;
            self.toasts
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(message.id.clone(), toast);
            Ok(())
        }

        pub fn dismiss(&self, id: &str) {
            let (group, tag) = toast_key(id);
            let app_id = HSTRING::from(self.toast_id());
            let toast = self
                .toasts
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(id);
            if let Some(toast) = toast
                && let Ok(notifier) = ToastNotificationManager::CreateToastNotifierWithId(&app_id)
            {
                let _ = notifier.Hide(&toast);
            }
            if let Ok(history) = ToastNotificationManager::History() {
                let _ = history.RemoveGroupedTagWithId(&tag, group, &app_id);
            }
        }

        pub fn permission(&self) -> Permission {
            let id = HSTRING::from(self.toast_id());
            let setting = ToastNotificationManager::CreateToastNotifierWithId(&id)
                .and_then(|notifier| notifier.Setting());
            match setting {
                Ok(setting) if setting != NotificationSetting::Enabled => Permission::Denied,
                // The lookup fails before the first toast of a new install, when nothing can have
                // been blocked yet.
                _ => Permission::Granted,
            }
        }

        /// Windows has no prompt for desktop apps.
        pub fn request_permission(&self) -> Permission {
            self.permission()
        }

        /// Buttons of a break left by an earlier run would answer nothing.
        pub fn clear_breaks(&self) {
            let app_id = HSTRING::from(self.toast_id());
            if let Ok(history) = ToastNotificationManager::History() {
                let _ = history.RemoveGroupWithId(BREAK_GROUP, &app_id);
            }
        }

        /// Only an installed app has a Start menu shortcut with Wavy's id, and Windows silently
        /// drops toasts from unknown ones. Development builds borrow the id of PowerShell.
        fn toast_id(&self) -> &str {
            if cfg!(debug_assertions) {
                r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe"
            } else {
                &self.app_id
            }
        }
    }

    fn toast_key(id: &str) -> (&'static HSTRING, HSTRING) {
        let (group, uuid) = match id.strip_prefix("break:") {
            Some(uuid) => (BREAK_GROUP, uuid),
            None => (WATER_GROUP, id),
        };
        let tag: String = uuid
            .chars()
            .filter(|character| character.is_ascii_alphanumeric())
            .take(16)
            .collect();
        (group, HSTRING::from(tag))
    }

    fn xml_escape(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }

    fn toast_xml(message: &Message) -> String {
        let mut xml = format!(
            r#"<toast duration="long"><visual><binding template="ToastGeneric"><text>Wavy</text><text>{}</text></binding></visual><actions>"#,
            xml_escape(&message.body),
        );
        for (action, label) in buttons(message) {
            write!(
                xml,
                r#"<action content="{}" arguments="{}"/>"#,
                xml_escape(label),
                xml_escape(&action)
            )
            .expect("writing XML to a string");
        }
        xml.push_str(if message.sound {
            "</actions></toast>"
        } else {
            r#"</actions><audio silent="true"/></toast>"#
        });
        xml
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn water_and_breaks_have_separate_history_keys() {
            let id = "01234567-89ab-4cde-8012-3456789abcde";
            let (group, tag) = toast_key(id);
            assert_eq!(group, WATER_GROUP);
            assert_eq!(&tag, h!("0123456789ab4cde"));
            assert_ne!(group, BREAK_GROUP);
            assert_eq!(toast_key(&format!("break:{id}")), (BREAK_GROUP, tag));
        }

        #[test]
        fn water_xml_preserves_actions_and_sound() {
            let mut message = Message {
                id: "water".into(),
                body: "Drink <water> & rest".into(),
                main_label: "Log & go".into(),
                main_action: wavy_engine::ReminderAction::Log(350),
                snooze_label: Some("Later".into()),
                sound: true,
            };
            assert_eq!(
                toast_xml(&message),
                concat!(
                    r#"<toast duration="long"><visual><binding template="ToastGeneric">"#,
                    "<text>Wavy</text><text>Drink &lt;water&gt; &amp; rest</text>",
                    "</binding></visual><actions>",
                    r#"<action content="Log &amp; go" arguments="log:350"/>"#,
                    r#"<action content="Later" arguments="snooze"/></actions></toast>"#,
                )
            );
            message.sound = false;
            message.snooze_label = None;
            let xml = toast_xml(&message);
            assert!(xml.ends_with(r#"</actions><audio silent="true"/></toast>"#));
            assert!(!xml.contains("snooze"));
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
        // Wavy's main thread already pumps AppKit. The dependency's blocking wrappers can
        // reject calls when that thread is handling an event instead of waiting for one.
        let native = mac_usernotifications::Notification::from(&notification);
        let handle = mac_usernotifications::block_on(native.send()).map_err(|_| Refused)?;

        let id = message.id.clone();
        let on_answer = self.on_answer.clone();
        std::thread::spawn(move || {
            let response = mac_usernotifications::block_on(handle.response());
            match response {
                Ok(response) => {
                    if let Some(answer) = answer_to(&response.into()) {
                        on_answer(&id, answer);
                    }
                }
                Err(error) => tracing::warn!(%error, "could not read a notification answer"),
            }
        });
        Ok(())
    }

    pub fn dismiss(&self, id: &str) {
        // Outside an app bundle there is no notification centre, and asking for it aborts.
        if notify_rust::check_bundle().is_ok() {
            mac_usernotifications::blocking::cancel_pending(id);
            mac_usernotifications::blocking::close_delivered(id);
        }
    }

    pub fn permission(&self) -> Permission {
        let Ok(settings) = notify_rust::get_notification_settings_blocking() else {
            return Permission::Unsupported;
        };
        match settings.authorization_status {
            AuthorizationStatus::Authorized | AuthorizationStatus::Provisional => {
                Permission::Granted
            }
            AuthorizationStatus::Denied => Permission::Denied,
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
    use zbus::DynamicType;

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
            lock_shown(&self.shown).insert(message.id.clone(), handle.id());
            // Always wait so `shown` drops closed or expired ids even on servers without actions.
            self.wait(message.id.clone(), handle, has_buttons);
            Ok(())
        }

        fn wait(&self, id: String, handle: NotificationHandle, has_buttons: bool) {
            let number = handle.id();
            let on_answer = self.on_answer.clone();
            let shown = self.shown.clone();
            std::thread::spawn(move || {
                let mut answered = false;
                let wait = handle.wait_for_action_async(|response: &NotificationResponse| {
                    if has_buttons && let Some(answer) = answer_to(response) {
                        answered = true;
                        on_answer(&id, answer);
                    }
                });
                within(ANSWER_LIMIT, wait);
                forget_shown(&mut lock_shown(&shown), &id, number, answered);
            });
        }

        pub fn dismiss(&self, id: &str) {
            let number = lock_shown(&self.shown).remove(id);
            if let Some(number) = number {
                within(CALL_LIMIT, ask("CloseNotification", &(number,)));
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
    }

    fn lock_shown(shown: &Mutex<HashMap<String, u32>>) -> MutexGuard<'_, HashMap<String, u32>> {
        shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the notification server can do. `None` without a server.
    fn abilities() -> Option<Vec<String>> {
        let reply = within(CALL_LIMIT, ask("GetCapabilities", &()))?.ok()?;
        reply.body().deserialize().ok()
    }

    async fn ask(
        method: &str,
        body: &(impl Serialize + DynamicType),
    ) -> zbus::Result<zbus::Message> {
        let path = "/org/freedesktop/Notifications";
        call(SERVICE, path, SERVICE, method, body).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_deliberate_action_counts_as_an_answer() {
        assert_eq!(answer(Some("log:250")), Some(Answer::Log(250)));
        assert_eq!(answer(Some("done")), Some(Answer::Done));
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
            main_label: "Log 350".into(),
            main_action: wavy_engine::ReminderAction::Log(350),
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

    #[test]
    fn closed_notification_is_forgotten_without_touching_newer_or_answered_entries() {
        let mut shown = HashMap::from([("a".to_owned(), 10), ("b".to_owned(), 20)]);

        // An answered notification stays in `shown` so `dismiss` can still close it.
        forget_shown(&mut shown, "a", 10, true);
        assert_eq!(shown.get("a"), Some(&10));

        // Closing an older notification for the same key does not remove the newer entry.
        forget_shown(&mut shown, "a", 9, false);
        assert_eq!(shown.get("a"), Some(&10));

        // Closing the matching notification without an answer removes it.
        forget_shown(&mut shown, "a", 10, false);
        assert!(!shown.contains_key("a"));
        assert_eq!(shown.get("b"), Some(&20));

        // Closing after `dismiss` already removed the key is a no-op.
        forget_shown(&mut shown, "a", 10, false);
        assert_eq!(shown.get("b"), Some(&20));
    }
}
