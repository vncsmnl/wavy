use std::time::Duration;

use wavy_core::{
    Alert, BreakKind, BreakResponse, BreakSetting, Ms, NextBreak, NoticeStatus, OpenBreak,
    Preferences, pick_break, schedule,
};

use crate::storage;
use crate::work::{HOUR_MS, INPUT_LIMIT_MS, JITTER_MS, MINUTE_MS, SPACING_MS, TEST_PAUSE_MS, Work};
use crate::{Reminder, ReminderAction, Result};

const AWAY: Duration = Duration::from_secs(180);
const COMBINE: Ms = 5 * MINUTE_MS;
const BACKOFF: Ms = 2 * HOUR_MS;
pub(crate) const INPUT_GAP: Duration = Duration::from_secs(5);
const EXPIRE: Ms = 2 * MINUTE_MS;

#[derive(Clone, Copy)]
struct Due {
    at: Ms,
    snoozed: bool,
}

#[derive(Clone)]
struct Open {
    notice: OpenBreak,
    expires: Option<Ms>,
    accepted: bool,
}

#[derive(Clone)]
struct Sent {
    id: String,
    at: Ms,
}

#[derive(Clone, Default)]
pub(crate) struct Breaks {
    settings: [Option<BreakSetting>; 3],
    due: [Option<Due>; 3],
    last_message: [Option<String>; 3],
    active: Option<Open>,
    test: Option<Open>,
    pub(crate) away: bool,
    pub(crate) water_wait: Option<crate::work::WaterWait>,
    sent: [Option<Sent>; 2],
    // Releases share the budget but never delay water or extend break cooldowns.
    pub(crate) releases: [Option<Ms>; 2],
    unanswered: u8,
    pub(crate) idle: Option<Duration>,
    pub(crate) input_wait: bool,
    pub(crate) water_due: bool,
    pub(crate) last_test: Option<Ms>,
}

impl Breaks {
    pub(crate) fn interrupt(&mut self, dismissed: &mut Vec<String>) {
        self.due = [None; 3];
        self.water_due = false;
        close(&mut self.active, dismissed);
        close(&mut self.test, dismissed);
    }

    /// For another diary: nothing from the old one may stay open or count against it.
    pub(crate) fn reset(&mut self, dismissed: &mut Vec<String>) {
        self.interrupt(dismissed);
        *self = Self::default();
    }

    pub(crate) fn next(&self, now: Ms) -> Option<NextBreak> {
        self.candidates(now).min_by_key(|next| next.at_ms)
    }

    pub(crate) fn next_wake(&self, now: Ms) -> Option<Ms> {
        self.candidates(now)
            .map(|next| next.at_ms)
            .filter(|&at| at > now)
            .min()
    }

    fn candidates(&self, now: Ms) -> impl Iterator<Item = NextBreak> + '_ {
        // A blocked break keeps its past time. Following the clock would change every snapshot.
        let backoff = self.backoff_until(now);
        BreakKind::PRIORITY.into_iter().filter_map(move |kind| {
            self.due[kind.index()].map(|due| NextBreak {
                kind,
                at_ms: if self.settings[kind.index()]
                    .is_some_and(|setting| setting.alert == Alert::Notify)
                {
                    backoff.map_or(due.at, |until| until.max(due.at))
                } else {
                    due.at
                },
            })
        })
    }

    pub(crate) fn open(&self) -> Option<OpenBreak> {
        self.active
            .as_ref()
            .or(self.test.as_ref())
            .map(|open| open.notice.clone())
    }

    pub(crate) fn deadline(&self) -> Option<Ms> {
        self.active
            .iter()
            .chain(&self.test)
            .filter_map(|open| open.expires)
            .min()
    }

    pub(crate) fn contains(&self, id: &str) -> bool {
        self.active
            .iter()
            .chain(&self.test)
            .any(|open| open.notice.id == id)
    }

    pub(crate) fn protected_until(&self, now: Ms) -> Option<Ms> {
        self.sent
            .iter()
            .flatten()
            .map(|sent| sent.at.min(now) + SPACING_MS)
            .max()
    }

    fn backoff_until(&self, now: Ms) -> Option<Ms> {
        (self.unanswered >= 2)
            .then(|| {
                self.sent
                    .iter()
                    .flatten()
                    .map(|sent| sent.at.min(now) + BACKOFF)
                    .max()
            })
            .flatten()
    }

    pub(crate) fn new_day(&mut self) {
        self.unanswered = 0;
        self.water_due = false;
    }

    pub(crate) fn rewind(&mut self, now: Ms) {
        for at in self.releases.iter_mut().flatten() {
            *at = (*at).min(now);
        }
        for sent in self.sent.iter_mut().flatten() {
            sent.at = sent.at.min(now);
        }
    }

    fn restart(&mut self, kind: BreakKind, now: Ms, preferences: &Preferences) {
        let setting = preferences.breaks.get(kind);
        self.due[kind.index()] = (setting.alert != Alert::Off).then_some(Due {
            at: now + i64::from(setting.every_min) * MINUTE_MS,
            snoozed: false,
        });
    }
}

fn close(open: &mut Option<Open>, dismissed: &mut Vec<String>) {
    dismissed.extend(
        open.take()
            .filter(|open| open.expires.is_some())
            .map(|open| open.notice.id),
    );
}

impl Work<'_> {
    pub(crate) fn sample_presence(&mut self, sampled: Option<Option<Duration>>) {
        if let Some(idle) = sampled {
            self.breaks.away = idle.is_some_and(|idle| idle >= AWAY);
            self.breaks.idle = idle;
        }
    }

    pub(crate) fn refresh_breaks(&mut self) -> Result<()> {
        let (preferences, flags) = storage::preferences(self.conn)?;
        let enabled = flags.onboarded
            && !flags.paused_forever
            && flags.paused_until_ms.is_none()
            && !self.breaks.away
            && schedule::is_awake(&self.now, &preferences);

        for kind in BreakKind::PRIORITY {
            let index = kind.index();
            let setting = preferences.breaks.get(kind);
            let changed = self.breaks.settings[index].replace(setting) != Some(setting);
            if enabled && setting.alert != Alert::Off {
                if changed || self.breaks.due[index].is_none() {
                    self.breaks.restart(kind, self.now_ms, &preferences);
                }
            } else {
                self.breaks.due[index] = None;
            }
        }

        if self.breaks.water_due
            && (preferences.water_alert != Alert::Quiet || self.hold()?.is_some())
        {
            self.breaks.water_due = false;
        }

        if let Some(open) = self.breaks.active.as_ref() {
            let kind = open.notice.kind;
            let alert = preferences.breaks.get(kind).alert;
            let sent_as = if open.expires.is_some() {
                Alert::Notify
            } else {
                Alert::Quiet
            };
            if !enabled || alert != sent_as {
                close(&mut self.breaks.active, &mut self.dismissed);
            } else if open.expires.is_some_and(|at| at <= self.now_ms) {
                if open.accepted {
                    self.breaks.unanswered = self.breaks.unanswered.saturating_add(1);
                }
                close(&mut self.breaks.active, &mut self.dismissed);
            }
        }

        if self
            .breaks
            .test
            .as_ref()
            .is_some_and(|open| open.expires.is_some_and(|at| at <= self.now_ms))
        {
            close(&mut self.breaks.test, &mut self.dismissed);
        }
        Ok(())
    }

    pub(crate) fn take_break(&mut self) -> Result<Option<Reminder>> {
        self.breaks.input_wait = false;
        let now = self.now_ms;
        if !self.breaks.due.iter().flatten().any(|due| due.at <= now)
            || self
                .breaks
                .active
                .as_ref()
                .is_some_and(|open| open.expires.is_some())
        {
            return Ok(None);
        }

        let preferences = self.preferences()?;
        let can_notify = self.break_budget(&preferences)?;
        let eligible = |kind: BreakKind, due: Due| match preferences.breaks.get(kind).alert {
            Alert::Off => false,
            Alert::Quiet => true,
            Alert::Notify => {
                can_notify
                    && (self.breaks.idle.is_none_or(|idle| idle >= INPUT_GAP)
                        || now >= due.at + INPUT_LIMIT_MS)
            }
        };
        let has_due = BreakKind::PRIORITY.into_iter().any(|kind| {
            self.breaks.due[kind.index()].is_some_and(|due| due.at <= now && eligible(kind, due))
        });
        if !has_due {
            self.breaks.input_wait = can_notify
                && self.breaks.idle.is_some_and(|idle| idle < INPUT_GAP)
                && BreakKind::PRIORITY.into_iter().any(|kind| {
                    preferences.breaks.get(kind).alert == Alert::Notify
                        && self.breaks.due[kind.index()].is_some_and(|due| due.at <= now)
                });
            return Ok(None);
        }

        let near = |kind: BreakKind| {
            self.breaks.due[kind.index()].is_some_and(|due| due.at <= now + COMBINE)
        };
        let Some(kind) = BreakKind::PRIORITY.into_iter().find(|kind| {
            near(*kind) && self.breaks.due[kind.index()].is_some_and(|due| eligible(*kind, due))
        }) else {
            return Ok(None);
        };
        let can_snooze = self.breaks.due[kind.index()].is_some_and(|due| !due.snoozed);
        let notify = preferences.breaks.get(kind).alert == Alert::Notify;
        // A quiet break may go unseen, so it never stands in for one that notifies.
        let covers =
            |kind: BreakKind| notify || preferences.breaks.get(kind).alert != Alert::Notify;
        let combined = kind == BreakKind::Move && near(BreakKind::Eyes) && covers(BreakKind::Eyes);
        for covered in BreakKind::PRIORITY {
            if covered == kind
                || (kind == BreakKind::Move
                    && covers(covered)
                    && (combined || covered == BreakKind::Posture))
            {
                self.breaks.restart(covered, now, &preferences);
            }
        }
        let (open, reminder) = self.new_break(kind, combined, &preferences, can_snooze, notify);
        self.breaks.last_message[kind.index()] = Some(reminder.message_id.clone());
        close(&mut self.breaks.active, &mut self.dismissed);
        self.breaks.active = Some(open);
        if notify {
            let recent = self.breaks.sent.iter_mut().find_map(Option::take);
            self.breaks.sent = [
                Some(Sent {
                    id: reminder.notice_id.clone(),
                    at: now,
                }),
                recent,
            ];
        }
        Ok(notify.then_some(reminder))
    }

    fn break_budget(&self, preferences: &Preferences) -> Result<bool> {
        let now = self.now_ms;
        if self
            .breaks
            .backoff_until(now)
            .is_some_and(|until| now < until)
            || storage::open_notice(self.conn)?.is_some()
        {
            return Ok(false);
        }
        self.notification_budget(preferences)
    }

    pub(crate) fn notification_budget(&self, preferences: &Preferences) -> Result<bool> {
        let now = self.now_ms;
        let water = storage::sent_water(self.conn, now - HOUR_MS, now + SPACING_MS)?;
        let recent = water
            .iter()
            .copied()
            .chain(self.breaks.sent.iter().flatten().map(|sent| sent.at))
            .chain(self.breaks.releases.iter().flatten().copied());
        let count_at = |at: Ms| recent.clone().filter(|&sent| sent > at - HOUR_MS).count();
        if recent.clone().any(|sent| sent > now - SPACING_MS)
            || count_at(now) >= schedule::MAX_ATTEMPTS_PER_HOUR
        {
            return Ok(false);
        }
        if let Some(next) = self
            .schedule
            .due_ms
            .filter(|_| preferences.water_alert == Alert::Notify)
        {
            if next < now + SPACING_MS
                || (next < now + HOUR_MS
                    && count_at(next + JITTER_MS) + 1 >= schedule::MAX_ATTEMPTS_PER_HOUR)
            {
                return Ok(false);
            }
            if next < now + HOUR_MS
                && let Some((_, goal_ml)) = self.reminder_goal()?
                && next
                    + i64::from(schedule::interval_at(
                        &self.zoned(next)?,
                        preferences,
                        goal_ml,
                    )) * MINUTE_MS
                    < now + HOUR_MS
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(crate) fn reserve_break_test(&mut self, kind: BreakKind) -> Result<Reminder> {
        if self
            .breaks
            .last_test
            .is_some_and(|at| at <= self.now_ms && self.now_ms - at < TEST_PAUSE_MS)
        {
            return Err(wavy_core::ErrorCode::InvalidInput);
        }
        let (open, reminder) = self.new_break(kind, false, &self.preferences()?, true, true);
        close(&mut self.breaks.test, &mut self.dismissed);
        self.breaks.test = Some(open);
        self.breaks.last_test = Some(self.now_ms);
        self.breaks.last_message[kind.index()] = Some(reminder.message_id.clone());
        Ok(reminder)
    }

    fn new_break(
        &self,
        kind: BreakKind,
        combined: bool,
        preferences: &Preferences,
        can_snooze: bool,
        notify: bool,
    ) -> (Open, Reminder) {
        let uuid = uuid::Uuid::new_v4();
        let id = format!("break:{uuid}");
        let message_id = pick_break(
            kind,
            combined,
            preferences.initial_level,
            self.breaks.last_message[kind.index()].as_deref(),
            usize::from(uuid.as_bytes()[0]),
        );
        let open = Open {
            notice: OpenBreak {
                id: id.clone(),
                kind,
                message_id: message_id.clone(),
                can_snooze,
            },
            expires: notify.then_some(self.now_ms + EXPIRE),
            accepted: false,
        };
        let reminder = Reminder {
            notice_id: id,
            message_id,
            action: ReminderAction::Done,
            locale: self.locale(preferences),
            snooze_min: preferences.snooze_min,
            can_snooze,
            sound: preferences.break_sound,
        };
        (open, reminder)
    }

    pub(crate) fn answer_break(&mut self, id: &str, response: BreakResponse) -> Result<()> {
        if self
            .breaks
            .test
            .as_ref()
            .is_some_and(|test| test.notice.id == id)
        {
            close(&mut self.breaks.test, &mut self.dismissed);
            return Ok(());
        }
        let Some(open) = self
            .breaks
            .active
            .as_ref()
            .filter(|open| open.notice.id == id)
        else {
            return Ok(());
        };
        let kind = open.notice.kind;
        let snooze = response == BreakResponse::Snoozed;
        if snooze && !open.notice.can_snooze {
            return Ok(());
        }
        self.breaks.unanswered = 0;
        if snooze {
            self.breaks.due[kind.index()] = Some(Due {
                at: self.now_ms + i64::from(self.preferences()?.snooze_min) * MINUTE_MS,
                snoozed: true,
            });
        }
        close(&mut self.breaks.active, &mut self.dismissed);
        Ok(())
    }

    pub(crate) fn record_break_shown(&mut self, id: &str, status: NoticeStatus) {
        if status != NoticeStatus::Accepted {
            for sent in &mut self.breaks.sent {
                if sent.as_ref().is_some_and(|sent| sent.id == id) {
                    *sent = None;
                }
            }
            if self
                .breaks
                .active
                .as_ref()
                .is_some_and(|open| open.notice.id == id)
            {
                close(&mut self.breaks.active, &mut self.dismissed);
            }
            if self
                .breaks
                .test
                .as_ref()
                .is_some_and(|open| open.notice.id == id)
            {
                close(&mut self.breaks.test, &mut self.dismissed);
            }
        } else if let Some(open) = self
            .breaks
            .active
            .as_mut()
            .filter(|open| open.notice.id == id)
        {
            open.accepted = true;
        } else if !self.breaks.contains(id) {
            self.dismissed.push(id.to_owned());
        }
    }
}
