//! Shows reminders: a native notification or, when the system refuses it, Wavy's own widget.

use std::sync::Arc;

use tauri::AppHandle;
use wavy_core::i18n::{number, text};
use wavy_core::{BreakResponse, ErrorCode};
use wavy_engine::{Notifier, Reminder, ReminderAction};

use crate::platform::notify::{Answer, Message, Notifications};
use crate::{act, tray, windows};

pub struct Reminders {
    app: AppHandle,
    pub notifications: Notifications,
}

impl Reminders {
    pub fn new(app: &AppHandle) -> Self {
        let handle = app.clone();
        let on_answer = move |id: &str, answer: Answer| {
            if let Some(version) = id.strip_prefix("update:") {
                let _ = crate::updates::open(version);
                return;
            }
            if matches!(answer, Answer::Log(_) | Answer::Snooze) {
                tray::end_water_test(&handle, Some(id));
            }
            let id = id.to_owned();
            match answer {
                Answer::Log(ml) => {
                    act(&handle, move |engine| engine.add_quick(Some((&id, ml))));
                }
                Answer::Done => act(&handle, move |engine| {
                    engine.answer_break(&id, BreakResponse::Done)
                }),
                Answer::Snooze if id.starts_with("break:") => {
                    act(&handle, move |engine| {
                        engine.answer_break(&id, BreakResponse::Snoozed)
                    });
                }
                Answer::Snooze => act(&handle, move |engine| engine.snooze(Some(&id))),
                Answer::Open => windows::show_widget(&handle),
            }
        };
        Self {
            app: app.clone(),
            notifications: Notifications::new(app.config().identifier.clone(), Arc::new(on_answer)),
        }
    }
}

impl Notifier for Reminders {
    fn show(&self, reminder: &Reminder) -> wavy_engine::Result<()> {
        if self.notifications.show(&message(reminder)).is_ok() {
            return Ok(());
        }
        tracing::info!("the system refused the notification, showing the widget");
        match windows::open_as_reminder(&self.app, &reminder.notice_id) {
            Ok(true) => Ok(()),
            _ => {
                tracing::warn!("the widget could not replace the notification");
                Err(ErrorCode::Unsupported)
            }
        }
    }

    fn dismiss(&self, notice_id: &str) {
        self.notifications.dismiss(notice_id);
        windows::close_reminder(&self.app, notice_id);
    }
}

fn message(reminder: &Reminder) -> Message {
    let locale = reminder.locale;
    let main_label = match reminder.action {
        ReminderAction::Done => text(locale, "notification.done", &[]),
        ReminderAction::Log(ml) => {
            let amount = number(locale, ml);
            text(locale, "notification.log", &[("amount", &amount)])
        }
    };
    let minutes = reminder.snooze_min.to_string();
    Message {
        id: reminder.notice_id.clone(),
        body: text(locale, &reminder.message_id, &[]),
        main_label,
        main_action: reminder.action,
        snooze_label: reminder
            .can_snooze
            .then(|| text(locale, "notification.snooze", &[("minutes", &minutes)])),
        sound: reminder.sound,
    }
}
