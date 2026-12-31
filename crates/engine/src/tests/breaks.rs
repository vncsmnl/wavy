use std::time::Duration;

use wavy_core::{
    Alert, BreakKind, BreakResponse, BreakSetting, GoalInput, Mode, PauseFor, Screening,
};

use super::*;
use crate::ReminderAction;

fn rig(start: &str, water: bool) -> Rig {
    let rig = Rig::empty(at(start));
    let goal = if water { manual(2000) } else { GoalInput::Off };
    rig.engine.save_profile(healthy(), goal).unwrap();
    rig
}

fn settings(rig: &Rig, eyes: Alert, posture: Alert, movement: Alert, water: Alert) -> Snapshot {
    let mut preferences = rig.engine.settings().unwrap().preferences;
    preferences.breaks.eyes.alert = eyes;
    preferences.breaks.posture.alert = posture;
    preferences.breaks.r#move.alert = movement;
    preferences.water_alert = water;
    rig.engine.save_preferences(preferences).unwrap()
}

#[test]
fn defaults_onboarding_and_first_due() {
    let rig = Rig::empty(at("2026-12-30 07:00"));
    let preferences = rig.engine.settings().unwrap().preferences;
    assert_eq!(preferences.breaks, Default::default());
    assert!(!preferences.break_sound);
    assert_eq!(preferences.water_alert, Alert::Notify);
    assert!(rig.snapshot().next_break.is_none());
    let enabled = settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Notify);
    assert!(enabled.next_break.is_none());
    let onboarded = rig.engine.save_profile(healthy(), GoalInput::Off).unwrap();
    assert_eq!(onboarded.mode, Mode::NoGoal);
    assert_eq!(onboarded.next_break.unwrap().at_ms, ms("2026-12-30 07:30"));
    rig.run_until("2026-12-30 07:29:59");
    assert_eq!(rig.notifier.count(), 0);
    rig.run_until("2026-12-30 07:30");
    let open = rig.snapshot().open_break.unwrap();
    assert_eq!(open.kind, BreakKind::Eyes);
    assert!(open.id.starts_with("break:"));
    assert!(!rig.notifier.last().sound);
    assert_eq!(rig.notifier.last().action, ReminderAction::Done);
    assert!(
        rig.engine
            .history(at("2026-12-30 07:30").date(), at("2026-12-30 07:30").date())
            .unwrap()
            .notices
            .is_empty()
    );
}

#[test]
fn passive_mode_and_per_kind_settings() {
    let rig = rig("2026-12-30 07:00", false);
    let mut profile = healthy();
    profile.screening = Some(Screening::Yes);
    assert_eq!(
        rig.engine
            .save_profile(profile, GoalInput::Off)
            .unwrap()
            .mode,
        Mode::Passive
    );
    settings(&rig, Alert::Notify, Alert::Notify, Alert::Off, Alert::Off);
    rig.run_until("2026-12-30 07:10");
    let mut prefs = rig.engine.settings().unwrap().preferences;
    prefs.breaks.eyes.every_min = 120;
    rig.engine.save_preferences(prefs.clone()).unwrap();
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-30 07:45")
    );
    prefs.breaks.eyes.every_min = 25;
    assert_eq!(
        rig.engine.save_preferences(prefs),
        Err(ErrorCode::InvalidInput)
    );
    rig.run_until("2026-12-30 07:45");
    assert_eq!(rig.snapshot().open_break.unwrap().kind, BreakKind::Posture);
}

#[test]
fn idle_suspend_pause_and_sleep_restart_clocks_without_idle_publications() {
    let rig = rig("2026-12-30 07:00", false);
    settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Off);
    rig.run_until("2026-12-30 07:30");
    let id = rig.snapshot().open_break.unwrap().id;
    *lock(&rig.idle) = Some(Duration::from_secs(180));
    rig.run_until("2026-12-30 07:30:30");
    assert!(rig.snapshot().next_break.is_none());
    assert!(rig.snapshot().open_break.is_none());
    assert!(lock(&rig.notifier.dismissed).contains(&id));
    let updates = lock(&rig.changes).len();
    rig.run_until("2026-12-30 08:30");
    assert_eq!(lock(&rig.changes).len(), updates);
    *lock(&rig.idle) = Some(Duration::ZERO);
    rig.engine.tick().unwrap();
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-30 09:00")
    );
    rig.jump("2026-12-30 10:00");
    rig.engine.tick().unwrap();
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-30 10:30")
    );
    assert_eq!(rig.notifier.count(), 1);
    assert!(
        rig.engine
            .pause(PauseFor::OneHour)
            .unwrap()
            .next_break
            .is_none()
    );
    rig.run_until("2026-12-30 11:00");
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-30 11:30")
    );
    rig.engine.pause(PauseFor::Forever).unwrap();
    assert!(
        rig.engine
            .pause(PauseFor::Off)
            .unwrap()
            .next_break
            .is_some()
    );
    rig.jump("2026-12-30 23:00");
    rig.engine.tick().unwrap();
    assert!(rig.snapshot().next_break.is_none());
    rig.jump("2026-12-31 07:00");
    rig.engine.tick().unwrap();
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-31 07:30")
    );
}

#[test]
fn move_only_restarts_posture_and_move_but_combined_restarts_eyes_too() {
    let rig = rig("2026-12-30 07:00", false);
    let mut prefs = rig.engine.settings().unwrap().preferences;
    prefs.breaks.r#move = BreakSetting {
        alert: Alert::Notify,
        every_min: 20,
    };
    prefs.breaks.posture = BreakSetting {
        alert: Alert::Notify,
        every_min: 20,
    };
    prefs.breaks.eyes = BreakSetting {
        alert: Alert::Notify,
        every_min: 30,
    };
    rig.engine.save_preferences(prefs.clone()).unwrap();
    rig.run_until("2026-12-30 07:20");
    assert!(rig.notifier.last().message_id.starts_with("break.move."));
    let next = rig.snapshot().next_break.unwrap();
    assert_eq!(
        (next.kind, next.at_ms),
        (BreakKind::Eyes, ms("2026-12-30 07:30"))
    );

    rig.jump("2026-12-30 08:00");
    prefs.breaks.eyes.every_min = 20;
    rig.engine.save_preferences(prefs).unwrap();
    rig.run_until("2026-12-30 08:20");
    assert!(
        rig.notifier
            .last()
            .message_id
            .starts_with("break.moveEyes.")
    );
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-30 08:40")
    );
    assert_eq!(rig.notifier.count(), 2);
}

#[test]
fn eyes_precede_posture_and_leave_it_waiting_for_spacing() {
    let rig = rig("2026-12-30 07:00", false);
    let mut prefs = rig.engine.settings().unwrap().preferences;
    prefs.breaks.eyes = BreakSetting {
        alert: Alert::Notify,
        every_min: 20,
    };
    prefs.breaks.posture = prefs.breaks.eyes;
    rig.engine.save_preferences(prefs).unwrap();
    rig.run_until("2026-12-30 07:20");
    assert_eq!(rig.snapshot().open_break.unwrap().kind, BreakKind::Eyes);
    assert_eq!(rig.snapshot().next_break.unwrap().kind, BreakKind::Posture);
    rig.run_until("2026-12-30 07:29:59");
    assert_eq!(rig.notifier.count(), 1);
    rig.run_until("2026-12-30 07:30");
    assert_eq!(rig.snapshot().open_break.unwrap().kind, BreakKind::Posture);
}

#[test]
fn water_preempts_breaks_and_open_water_blocks_them() {
    let rig = rig("2026-12-30 07:21", true);
    settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Notify);
    rig.run_until("2026-12-30 07:59:59");
    assert_eq!(rig.notifier.count(), 0);
    rig.run_until("2026-12-30 08:00");
    assert_eq!(rig.notifier.last().action, ReminderAction::Log(250));
    rig.run_until("2026-12-30 08:10");
    assert_eq!(rig.notifier.count(), 1);
    assert!(rig.snapshot().open_notice_id.is_some());
    rig.run_until("2026-12-30 08:10:30");
    assert_eq!(rig.notifier.last().action, ReminderAction::Done);
}

#[test]
fn newly_enabled_water_respects_spacing_from_a_break_already_sent() {
    let rig = rig("2026-12-30 07:25", true);
    settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Off);
    rig.run_until("2026-12-30 07:55");
    assert_eq!(rig.notifier.last().action, ReminderAction::Done);
    settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Notify);
    rig.run_until("2026-12-30 08:00");
    assert_eq!(rig.notifier.count(), 1);
    rig.run_until("2026-12-30 08:05");
    assert_eq!(rig.notifier.last().action, ReminderAction::Log(250));
}

#[test]
fn snooze_once_and_late_answers_leave_the_return_alone() {
    let rig = rig("2026-12-30 07:00", false);
    settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Off);
    rig.run_until("2026-12-30 07:30");
    let first = rig.snapshot().open_break.unwrap();
    let snoozed = rig
        .engine
        .answer_break(&first.id, BreakResponse::Snoozed)
        .unwrap();
    assert!(snoozed.open_break.is_none());
    assert_eq!(snoozed.next_break.unwrap().at_ms, ms("2026-12-30 07:40"));
    rig.run_until("2026-12-30 07:40");
    let second = rig.snapshot().open_break.unwrap();
    assert_ne!(first.message_id, second.message_id);
    assert!(!second.can_snooze);
    assert_eq!(
        rig.engine
            .answer_break(&first.id, BreakResponse::Done)
            .unwrap()
            .open_break,
        Some(second.clone())
    );
    assert_eq!(
        rig.engine
            .answer_break(&second.id, BreakResponse::Snoozed)
            .unwrap()
            .open_break,
        Some(second.clone())
    );
    let final_snapshot = rig
        .engine
        .answer_break(&second.id, BreakResponse::Done)
        .unwrap();
    assert!(final_snapshot.open_break.is_none());
    assert_eq!((final_snapshot.level, final_snapshot.ignored), (3, 0));
}

#[test]
fn quiet_water_and_breaks_need_no_window_and_do_not_charge_the_budget() {
    let rig = rig("2026-12-30 07:00", true);
    settings(&rig, Alert::Quiet, Alert::Quiet, Alert::Off, Alert::Quiet);
    rig.run_until("2026-12-30 07:35");
    assert_eq!(rig.snapshot().open_break.unwrap().kind, BreakKind::Eyes);
    rig.run_until("2026-12-30 08:00");
    assert!(rig.snapshot().water_due_now);
    assert_eq!(rig.snapshot().ignored, 0);
    assert_eq!(rig.notifier.count(), 0);
    rig.log(250);
    assert!(!rig.snapshot().water_due_now);
    let before = rig.snapshot().next_ms;
    settings(&rig, Alert::Off, Alert::Off, Alert::Off, Alert::Off);
    assert_eq!(rig.snapshot().next_ms, None, "nothing will be sent");
    settings(&rig, Alert::Off, Alert::Off, Alert::Off, Alert::Quiet);
    assert_eq!(rig.snapshot().next_ms, before);
    settings(&rig, Alert::Off, Alert::Off, Alert::Off, Alert::Off);
    rig.run_until("2026-12-30 12:00");
    assert_eq!(rig.notifier.count(), 0);
    assert!(!rig.snapshot().water_due_now);
    assert_eq!(rig.snapshot().goal_ml, Some(2000));
}

#[test]
fn typing_waits_for_input_gap_or_five_minutes() {
    let rig = rig("2026-12-30 07:00", false);
    settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Off);
    *lock(&rig.idle) = Some(Duration::from_secs(1));
    rig.run_until("2026-12-30 07:30");
    assert_eq!(rig.engine.tick().unwrap(), Duration::from_secs(2));
    assert_eq!(rig.notifier.count(), 0);
    *lock(&rig.idle) = Some(Duration::from_secs(5));
    rig.run_until("2026-12-30 07:30:02");
    assert_eq!(rig.notifier.count(), 1);
    let open = rig.snapshot().open_break.unwrap();
    rig.engine
        .answer_break(&open.id, BreakResponse::Done)
        .unwrap();
    *lock(&rig.idle) = Some(Duration::ZERO);
    rig.run_until("2026-12-30 08:05:01");
    assert_eq!(rig.notifier.count(), 1);
    rig.run_until("2026-12-30 08:05:02");
    assert_eq!(rig.notifier.count(), 2);
}

#[test]
fn two_ignores_back_off_and_done_restores_the_normal_pace() {
    let rig = rig("2026-12-30 07:00", false);
    settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Off);
    rig.run_until("2026-12-30 08:02");
    assert_eq!(rig.notifier.count(), 2);
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-30 10:00")
    );
    rig.run_until("2026-12-30 10:00");
    let open = rig.snapshot().open_break.unwrap();
    let done = rig
        .engine
        .answer_break(&open.id, BreakResponse::Done)
        .unwrap();
    assert_eq!(done.next_break.unwrap().at_ms, ms("2026-12-30 10:30"));
    assert_eq!(done.ignored, 0);
    rig.run_until("2026-12-30 10:30");
    assert_eq!(rig.notifier.count(), 4);
}

#[test]
fn different_kinds_share_backoff_and_the_tick_wakes_once_at_release() {
    let rig = rig("2026-12-30 07:00", false);
    settings(
        &rig,
        Alert::Notify,
        Alert::Notify,
        Alert::Notify,
        Alert::Off,
    );
    rig.run_until("2026-12-30 07:30");
    assert_eq!(rig.snapshot().open_break.unwrap().kind, BreakKind::Eyes);
    rig.run_until("2026-12-30 07:45");
    assert_eq!(rig.snapshot().open_break.unwrap().kind, BreakKind::Posture);
    rig.run_until("2026-12-30 09:44:50");
    let mut prefs = rig.engine.settings().unwrap().preferences;
    prefs.breaks.eyes.every_min = 45;
    rig.engine.save_preferences(prefs).unwrap();
    assert_eq!(rig.notifier.count(), 2);
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-30 09:45")
    );
    assert_eq!(rig.engine.tick().unwrap(), Duration::from_secs(10));
    rig.run_until("2026-12-30 09:45");
    assert_eq!(rig.notifier.count(), 3);
    assert_eq!(rig.snapshot().open_break.unwrap().kind, BreakKind::Move);
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-30 11:45")
    );
}

#[test]
fn away_closes_an_open_break_without_incrementing_backoff() {
    let rig = rig("2026-12-30 07:00", false);
    settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Off);
    rig.run_until("2026-12-30 08:00");
    assert_eq!(rig.notifier.count(), 2);
    *lock(&rig.idle) = Some(Duration::from_secs(180));
    rig.run_until("2026-12-30 08:02");
    assert!(rig.snapshot().open_break.is_none());
    *lock(&rig.idle) = None;
    rig.engine.tick().unwrap();
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-30 08:32")
    );
    rig.run_until("2026-12-30 08:34");
    assert_eq!(rig.notifier.count(), 3);
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-30 10:32")
    );
}

#[test]
fn backoff_is_cleared_on_the_next_local_day() {
    let rig = rig("2026-12-30 23:00", false);
    let mut prefs = rig.engine.settings().unwrap().preferences;
    prefs.wake_min = 20 * 60;
    prefs.sleep_min = 2 * 60;
    prefs.breaks.eyes = BreakSetting {
        alert: Alert::Notify,
        every_min: 20,
    };
    rig.engine.save_preferences(prefs).unwrap();
    rig.run_until("2026-12-30 23:42");
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-31 01:40")
    );
    rig.run_until("2026-12-31 00:00");
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2026-12-31 00:00")
    );
    rig.run_until("2026-12-31 00:20");
    assert_eq!(rig.notifier.count(), 3);
}

#[test]
fn a_blocked_break_publishes_nothing_while_it_waits() {
    let rig = rig("2026-12-30 07:00", false);
    settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Off);
    *lock(&rig.idle) = Some(Duration::ZERO);
    rig.run_until("2026-12-30 07:30");
    let updates = lock(&rig.changes).len();
    rig.run_until("2026-12-30 07:34");
    assert_eq!(rig.notifier.count(), 0);
    assert_eq!(lock(&rig.changes).len(), updates);
}

#[test]
fn hourly_water_a_few_milliseconds_late_leaves_room_for_breaks() {
    let count = |late: i32| {
        let rig = Rig::empty(at("2026-12-30 07:00"));
        rig.engine.save_profile(healthy(), manual(2000)).unwrap();
        let mut prefs = rig.engine.settings().unwrap().preferences;
        prefs.quick_ml = 125;
        prefs.breaks.eyes.alert = Alert::Notify;
        rig.engine.save_preferences(prefs).unwrap();
        let start = rig.clock.now();
        let mut breaks = 0;
        for step in 1..=7 * 60 * 2 {
            let shift = if step % 4 == 0 { late } else { 0 };
            rig.clock.set(
                start
                    .checked_add(jiff::Span::new().seconds(step * 30).milliseconds(shift))
                    .unwrap(),
            );
            let before = rig.notifier.count();
            rig.engine.tick().unwrap();
            if rig.notifier.count() > before && rig.notifier.last().action == ReminderAction::Done {
                breaks += 1;
                let id = rig.snapshot().open_break.unwrap().id;
                rig.engine.answer_break(&id, BreakResponse::Done).unwrap();
            }
        }
        breaks
    };
    let on_time = count(0);
    assert!(on_time >= 4, "{on_time}");
    assert!(count(5) >= on_time - 1);
}

#[test]
fn a_quiet_movement_break_leaves_the_ones_that_notify_alone() {
    let rig = rig("2026-12-30 07:00", false);
    settings(&rig, Alert::Notify, Alert::Notify, Alert::Quiet, Alert::Off);
    let mut prefs = rig.engine.settings().unwrap().preferences;
    prefs.breaks.r#move.every_min = 30;
    rig.engine.save_preferences(prefs).unwrap();
    rig.run_until("2026-12-30 07:30:30");
    assert_eq!(rig.notifier.count(), 1);
    assert_eq!(rig.snapshot().open_break.unwrap().kind, BreakKind::Eyes);
    rig.run_until("2026-12-30 07:45");
    assert_eq!(rig.notifier.count(), 2);
    assert_eq!(rig.snapshot().open_break.unwrap().kind, BreakKind::Posture);
}

#[test]
fn notification_tests_skip_schedule_budget_and_use_break_sound() {
    let rig = rig("2026-12-30 07:00", false);
    let mut prefs = rig.engine.settings().unwrap().preferences;
    prefs.break_sound = true;
    prefs.sound = false;
    prefs.initial_level = 2;
    assert!(rig.engine.save_preferences(prefs).unwrap().break_sound);
    let test = rig.engine.test_break(BreakKind::Move).unwrap();
    assert!(test.message_id.starts_with("break.move.soft."));
    assert!(rig.notifier.last().sound);
    assert_eq!(test.level, 2);
    assert_eq!(rig.engine.test_notification(), Err(ErrorCode::InvalidInput));
    rig.engine
        .answer_break(&test.id, BreakResponse::Done)
        .unwrap();
    assert!(rig.snapshot().open_break.is_none());
    assert!(rig.snapshot().next_break.is_none());
}

#[test]
fn notifications_over_24_hours() {
    for (name, alert, water, answer) in [
        ("water only", Alert::Off, Alert::Notify, false),
        ("with answers", Alert::Notify, Alert::Notify, true),
        ("no answers", Alert::Notify, Alert::Notify, false),
        ("all quiet", Alert::Quiet, Alert::Quiet, false),
    ] {
        let rig = rig("2026-12-30 07:00", true);
        settings(&rig, alert, alert, alert, water);
        let start = rig.clock.now();
        let mut counts = [[0; 4]; 24];
        let mut times = Vec::new();
        let mut water_slots = Vec::new();
        let mut break_times = Vec::new();
        for step in 1..=24 * 60 * 2 {
            let now = start
                .checked_add(jiff::Span::new().seconds(step * 30))
                .unwrap();
            let at = now.timestamp().as_millisecond();
            rig.clock.set(now);
            rig.engine.tick().unwrap();
            if times.len() == rig.notifier.count() {
                continue;
            }
            assert_eq!(rig.notifier.count(), times.len() + 1);
            assert!(times.last().is_none_or(|last| at - last >= 10 * MINUTE));
            assert!(
                times
                    .iter()
                    .filter(|&&last| at - last < 60 * MINUTE)
                    .count()
                    < 2
            );
            times.push(at);
            let shown = rig.notifier.last();
            let column = match shown.action {
                ReminderAction::Log(_) => {
                    water_slots.push(at);
                    0
                }
                ReminderAction::Done => {
                    break_times.push(at);
                    let open = rig.snapshot().open_break.unwrap();
                    if answer {
                        rig.engine
                            .answer_break(&open.id, BreakResponse::Done)
                            .unwrap();
                    }
                    open.kind.index() + 1
                }
            };
            let hour = ((at - start.timestamp().as_millisecond()) / (60 * MINUTE)) as usize;
            counts[hour][column] += 1;
        }
        let totals = counts.iter().fold([0; 4], |mut total, hour| {
            for index in 0..4 {
                total[index] += hour[index];
            }
            total
        });
        assert_eq!(totals[0], if water == Alert::Notify { 8 } else { 0 });
        if water == Alert::Notify {
            let expected: Vec<_> = (1..16)
                .step_by(2)
                .map(|hour| start.timestamp().as_millisecond() + hour * 60 * MINUTE)
                .collect();
            assert_eq!(water_slots, expected);
        }
        if alert == Alert::Notify && !answer {
            // Two initial notices, then at most seven two-hour turns before sleep.
            assert!(break_times.len() <= 9, "{totals:?}");
            assert!(
                break_times[1..]
                    .windows(2)
                    .all(|pair| pair[1] - pair[0] >= 120 * MINUTE)
            );
        }
        assert_eq!(
            totals.iter().sum::<usize>() == totals[0],
            alert != Alert::Notify
        );
        println!(
            "{name} (water, eyes, posture, move), 07:00 onward: {counts:?}, totals {totals:?}"
        );
    }
}

#[test]
fn a_pause_shows_without_a_water_goal() {
    let rig = rig("2026-12-30 07:00", false);
    settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Notify);
    let paused = rig.engine.pause(PauseFor::Forever).unwrap();
    assert_eq!(paused.hold, Some(wavy_core::Hold::Paused));
    assert!(paused.next_break.is_none());
    // With nothing to hold back there is nothing to say.
    let none = settings(&rig, Alert::Off, Alert::Off, Alert::Off, Alert::Notify);
    assert_eq!(none.hold, None);
}

#[test]
fn another_diary_starts_without_the_breaks_of_the_old_one() {
    for erase in [true, false] {
        let rig = rig("2026-12-30 07:00", false);
        settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Off);
        let file = rig.dir.path().join("mine.json");
        rig.engine.export(crate::ExportFormat::Json, &file).unwrap();
        // Two without an answer slow the next ones down.
        rig.run_until("2026-12-30 08:05");
        assert_eq!(rig.notifier.count(), 2);
        let test = rig.engine.test_break(BreakKind::Move).unwrap();

        let after = if erase {
            rig.engine.erase_all().unwrap()
        } else {
            let token = rig.engine.preview_import(&file).unwrap().token;
            rig.engine.apply_import(&token).unwrap()
        };
        assert_eq!(after.open_break, None);
        assert!(lock(&rig.notifier.dismissed).contains(&test.id));

        rig.engine.save_profile(healthy(), GoalInput::Off).unwrap();
        rig.engine.pause(PauseFor::Off).unwrap();
        let next = settings(&rig, Alert::Notify, Alert::Off, Alert::Off, Alert::Off).next_break;
        assert_eq!(next.unwrap().at_ms, ms("2026-12-30 08:35"));
    }
}
