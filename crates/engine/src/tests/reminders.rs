//! Acceptance rows 7 to 11 and 15.

use wavy_core::{Hold, NoticeKind, NoticeResponse, NoticeStatus, PauseFor, Preferences};

use super::*;

fn dismissed(rig: &Rig, id: &str) -> bool {
    lock(&rig.notifier.dismissed).iter().any(|seen| seen == id)
}

/// Makes a reminder due now, to test the gates away from the grid.
fn force_due(rig: &Rig) {
    let now = rig.clock.now().timestamp().as_millisecond();
    rig.sql(&format!("UPDATE schedule SET due_ms = {now}"));
}

#[test]
fn next_reminder_after_an_entry() {
    for (logged, next) in [("14:03", "16:00"), ("17:10", "20:00")] {
        let rig = Rig::ready("2026-12-30 07:00");
        rig.jump(&format!("2026-12-30 {logged}"));
        rig.log(250);
        assert_eq!(
            rig.next(),
            Some(ms(&format!("2026-12-30 {next}"))),
            "{logged}"
        );
    }
}

#[test]
fn undoing_an_entry_restores_the_next_reminder() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:30");
    let id = rig.log(250);
    assert_eq!(rig.next(), Some(ms("2026-12-30 10:00")));
    rig.engine.delete_entry(&id).unwrap();
    assert_eq!(rig.next(), Some(ms("2026-12-30 08:00")));
}

#[test]
fn tone_follows_the_accepted_sequence() {
    let rig = Rig::ready("2026-12-30 07:00");
    assert_eq!(rig.snapshot().level, 3);
    rig.run_until("2026-12-30 14:10:30");
    let after_four = rig.snapshot();
    assert_eq!((after_four.level, after_four.ignored), (4, 4));
    rig.log(250);
    assert_eq!(rig.snapshot().level, 3);
    rig.run_until("2026-12-30 16:10:30");
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Ignored));
    assert_eq!(
        rig.snapshot().level,
        3,
        "a fifth ignored reminder changes nothing"
    );
    rig.log(250);
    rig.log(250);
    assert_eq!(rig.snapshot().level, 1);
    rig.run_until("2026-12-31 00:00");
    let next_day = rig.snapshot();
    assert_eq!((next_day.level, next_day.ignored), (3, 0));
}

#[test]
fn refused_reminder_never_changes_tone_but_counts_for_the_cooldown() {
    let rig = Rig::ready("2026-12-30 07:00");
    *lock(&rig.notifier.refuse) = true;
    rig.run_until("2026-12-30 08:05");
    assert_eq!(rig.notices()[0].status, NoticeStatus::Failed);
    assert_eq!(rig.snapshot().open_notice_id, None);
    force_due(&rig);
    rig.engine.tick().unwrap();
    assert_eq!(rig.notifier.count(), 1);
    rig.run_until("2026-12-30 09:00");
    assert_eq!((rig.snapshot().level, rig.snapshot().ignored), (3, 0));
}

#[test]
fn repeated_ticks_and_double_clicks_do_nothing_twice() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:00");
    for _ in 0..5 {
        rig.engine.tick().unwrap();
    }
    assert_eq!(rig.notifier.count(), 1);

    let id = rig.notifier.last().notice_id;
    rig.engine.add_quick(Some((&id, 250))).unwrap();
    let twice = rig.engine.add_quick(Some((&id, 250))).unwrap();
    assert_eq!(twice.pure_ml, 250);
    assert_eq!(
        twice.level, 2,
        "the repeated click must not soften the tone again"
    );
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Logged));

    let same = entry(Kind::Water, 100, None);
    rig.engine.add_entry(same.clone()).unwrap();
    assert_eq!(rig.engine.add_entry(same).unwrap().pure_ml, 350);
}

#[test]
fn repeated_clock_hour_reminds_once() {
    let zone = "America/New_York";
    let rig = Rig::empty(at_zone("2026-10-31 21:59", zone));
    rig.engine.save_preferences(hours(22 * 60, 6 * 60)).unwrap();
    rig.engine.save_profile(healthy(), manual(2000)).unwrap();
    rig.run_to(at_zone("2026-11-01 06:00", zone));
    let shown: Vec<_> = lock(&rig.notifier.shown)
        .iter()
        .map(|r| r.notice_id.clone())
        .collect();
    let at_half_past_one = rig
        .notices()
        .iter()
        .filter(|notice| {
            let local = Timestamp::from_millisecond(notice.attempted_ms)
                .unwrap()
                .to_zoned_datetime(rig.clock.now().time_zone().clone());
            (local.hour(), local.minute()) == (1, 30)
        })
        .count();
    assert_eq!(at_half_past_one, 1);
    assert!(
        shown.len() >= 6,
        "the night goes on after the repeated hour"
    );
}

#[test]
fn crash_before_the_result_is_stored_never_repeats_the_reminder() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.notifier.on_show(|_| panic!("crash"));
    rig.run_until("2026-12-30 07:59:59");
    rig.jump("2026-12-30 08:00");
    let engine = rig.engine.clone();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.tick())).unwrap_err();

    let again = rig.restart();
    again.engine.tick().unwrap();
    assert_eq!(again.notifier.count(), 0);
    let notice = &again.notices()[0];
    assert_eq!(
        (notice.status, notice.response),
        (NoticeStatus::Unknown, None)
    );
    assert_eq!(again.next(), Some(ms("2026-12-30 10:00")));
    again.run_until("2026-12-30 09:00");
    assert_eq!(again.snapshot().ignored, 0);
}

#[test]
fn restart_with_a_reminder_on_screen_cancels_it() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:00");
    let id = rig.notifier.last().notice_id;
    rig.jump("2026-12-30 08:11");
    let again = rig.restart();
    assert_eq!(again.notices()[0].response, Some(NoticeResponse::Cancelled));
    assert_eq!(again.snapshot().ignored, 0);
    assert!(dismissed(&again, &id));
}

#[test]
fn reminders_continue_after_a_panic_while_showing() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:59:59");
    rig.notifier.on_show(|_| panic!("crash"));
    rig.jump("2026-12-30 08:00");
    let engine = rig.engine.clone();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.tick())).unwrap_err();
    *lock(&rig.notifier.during_show) = None;
    rig.run_until("2026-12-30 10:00");
    assert_eq!(rig.notifier.count(), 2);
    assert_eq!(rig.notices()[1].status, NoticeStatus::Unknown);
    assert_eq!(rig.snapshot().ignored, 0);
}

#[test]
fn silent_outside_waking_hours() {
    for (time, allowed) in [
        ("06:59", false),
        ("07:00", true),
        ("22:59", true),
        ("23:00", false),
    ] {
        let rig = Rig::ready("2026-12-30 05:00");
        rig.jump(&format!("2026-12-30 {time}"));
        rig.engine.tick().unwrap();
        force_due(&rig);
        rig.engine.tick().unwrap();
        assert_eq!(rig.notifier.count() == 1, allowed, "{time}");
        let hold = (!allowed).then_some(Hold::Asleep);
        assert_eq!(rig.snapshot().hold, hold, "{time}");
    }
}

#[test]
fn night_workers_are_reminded_across_midnight() {
    let rig = Rig::empty(at("2026-12-30 21:00"));
    rig.engine.save_preferences(hours(22 * 60, 6 * 60)).unwrap();
    // 480 min and 8 glasses: every 60 min from 22:30.
    rig.engine.save_profile(healthy(), manual(2000)).unwrap();
    assert_eq!(rig.next(), Some(ms("2026-12-30 22:30")));
    rig.run_until("2026-12-31 05:59");
    assert_eq!(rig.notifier.count(), 8);
    assert_eq!(rig.next(), Some(ms("2026-12-31 22:30")));
}

#[test]
fn hour_skipped_by_the_clock_change_gives_no_reminder() {
    let zone = "America/New_York";
    let rig = Rig::empty(at_zone("2026-03-07 21:59", zone));
    rig.engine.save_preferences(hours(22 * 60, 6 * 60)).unwrap();
    rig.engine.save_profile(healthy(), manual(2000)).unwrap();
    rig.run_to(at_zone("2026-03-08 06:00", zone));
    // 22:30 to 05:30 is eight points, and 02:30 does not exist that night.
    assert_eq!(rig.notifier.count(), 7);
}

#[test]
fn new_zone_moves_the_plan_to_local_time() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:30");
    // 08:30 in Sao Paulo is 11:30 in Lisbon.
    rig.clock.set(at_zone("2026-12-30 11:30", "Europe/Lisbon"));
    rig.engine.tick().unwrap();
    let expected = at_zone("2026-12-30 14:00", "Europe/Lisbon");
    assert_eq!(rig.next(), Some(expected.timestamp().as_millisecond()));
}

#[test]
fn snooze_returns_once() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:02");
    let id = rig.notifier.last().notice_id;
    assert!(rig.notifier.last().can_snooze);
    rig.engine.snooze(Some(&id)).unwrap();
    rig.engine.snooze(Some(&id)).unwrap();
    assert_eq!(
        rig.next(),
        Some(ms("2026-12-30 08:12")),
        "a second press changes nothing"
    );
    assert!(dismissed(&rig, &id));

    rig.run_until("2026-12-30 08:11:59");
    assert_eq!(rig.notifier.count(), 1);
    rig.run_until("2026-12-30 08:12");
    assert_eq!(rig.notifier.count(), 2);
    assert!(!rig.notifier.last().can_snooze);
    let notices = rig.notices();
    assert_eq!(notices[0].kind, NoticeKind::Snooze);
    assert_eq!(notices[1].response, Some(NoticeResponse::Snoozed));
    assert_eq!(rig.snapshot().ignored, 0);

    // The widget still has a snooze button, but the returned reminder must not come back again.
    let after = rig.engine.snooze(None).unwrap();
    assert_eq!(after.next_ms, Some(ms("2026-12-30 10:00")));
    assert_eq!(after.open_notice_id, None);
}

#[test]
fn entry_cancels_a_pending_snooze() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:02");
    rig.engine.snooze(None).unwrap();
    rig.run_until("2026-12-30 08:11");
    rig.log(250);
    rig.run_until("2026-12-30 09:59");
    assert_eq!(rig.notifier.count(), 1);
}

#[test]
fn snooze_into_sleep_time_is_dropped() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 22:54:30");
    rig.jump("2026-12-30 22:55");
    force_due(&rig);
    rig.engine.tick().unwrap();
    let before = rig.notifier.count();
    let after = rig.engine.snooze(None).unwrap();
    assert_eq!(after.next_ms, Some(ms("2026-12-31 08:00")));
    rig.run_until("2026-12-30 23:10");
    assert_eq!(rig.notifier.count(), before);
}

#[test]
fn delaying_the_last_point_of_the_day_does_not_bring_it_back() {
    let rig = Rig::ready("2026-12-30 07:00");
    let slow = Preferences {
        snooze_min: 30,
        ..Preferences::default()
    };
    rig.engine.save_preferences(slow).unwrap();
    rig.run_until("2026-12-30 21:30");
    let once = rig.engine.snooze(None).unwrap();
    assert_eq!(once.next_ms, Some(ms("2026-12-30 22:30")));
    let twice = rig.engine.snooze(None).unwrap();
    assert_eq!(twice.next_ms, Some(ms("2026-12-31 08:00")));
}

#[test]
fn an_ignored_reminder_stays_on_screen_and_can_still_log() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:30");
    let id = rig.notifier.last().notice_id;
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Ignored));
    assert!(!dismissed(&rig, &id));
    assert_eq!(rig.engine.add_quick(Some((&id, 250))).unwrap().pure_ml, 250);
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Ignored));
}

#[test]
fn custom_glass_sets_the_interval_and_the_notification_amount() {
    let rig = Rig::ready("2026-12-30 07:00");
    let preferences = Preferences {
        quick_ml: 330,
        ..rig.engine.settings().unwrap().preferences
    };
    let snap = rig.engine.save_preferences(preferences.clone()).unwrap();
    assert_eq!(snap.quick_ml, 330);
    assert_eq!(
        snap.interval_min,
        Some(wavy_core::schedule::interval_min(
            &preferences,
            snap.goal_ml.unwrap()
        ))
    );
    rig.engine.test_notification().unwrap();
    assert_eq!(rig.notifier.last().action, crate::ReminderAction::Log(330));
    assert_eq!(rig.engine.add_quick(None).unwrap().pure_ml, 330);
}

#[test]
fn a_button_logs_the_volume_printed_on_it() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:00");
    let shown = rig.notifier.last();
    let changed = Preferences {
        quick_ml: 500,
        ..rig.engine.settings().unwrap().preferences
    };
    rig.engine.save_preferences(changed).unwrap();

    let crate::ReminderAction::Log(ml) = shown.action else {
        panic!("expected water reminder");
    };
    let button = Some((shown.notice_id.as_str(), ml));
    assert_eq!(rig.engine.add_quick(button).unwrap().pure_ml, 250);
    assert_eq!(rig.engine.add_quick(None).unwrap().pure_ml, 750);
}

#[test]
fn snooze_without_an_open_reminder_delays_the_next_one() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:30");
    let after = rig.engine.snooze(None).unwrap();
    assert_eq!(after.next_ms, Some(ms("2026-12-30 08:10")));
    rig.run_until("2026-12-30 08:10");
    assert_eq!(rig.notifier.count(), 1);
    assert_eq!(rig.next(), Some(ms("2026-12-30 10:00")));
    assert_eq!(rig.engine.snooze(Some("missing")), Err(ErrorCode::NotFound));
}

#[test]
fn suspend_drops_what_was_due() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:59");
    rig.jump("2026-12-30 15:05");
    rig.engine.tick().unwrap();
    assert_eq!(rig.notifier.count(), 0);
    assert_eq!(rig.next(), Some(ms("2026-12-30 16:00")));
}

#[test]
fn suspend_with_a_reminder_open_cancels_it() {
    // The first thing to run after waking can be the loop or a click.
    for click_first in [false, true] {
        let rig = Rig::ready("2026-12-30 07:00");
        rig.run_until("2026-12-30 08:01");
        rig.jump("2026-12-30 15:05");
        if click_first {
            rig.log(250);
        } else {
            rig.engine.tick().unwrap();
        }
        let notices = rig.notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].response, Some(NoticeResponse::Cancelled));
        assert_eq!(rig.snapshot().ignored, 0);
        assert!(dismissed(&rig, &notices[0].id));
    }
}

#[test]
fn days_switched_off_leave_nothing_behind() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:01");
    rig.jump("2027-01-03 15:05");
    let snapshot = rig.restart().snapshot();
    assert_eq!((snapshot.level, snapshot.ignored), (3, 0));
    assert_eq!(snapshot.next_ms, Some(ms("2027-01-03 16:00")));
}

#[test]
fn late_by_a_minute_is_shown_and_later_is_missed() {
    for (time, shown) in [("08:01:00", 1), ("08:01:01", 0)] {
        let rig = Rig::ready("2026-12-30 07:00");
        rig.run_until("2026-12-30 07:59:45");
        rig.jump(&format!("2026-12-30 {time}"));
        rig.engine.tick().unwrap();
        assert_eq!(rig.notifier.count(), shown, "{time}");
        assert_eq!(rig.next(), Some(ms("2026-12-30 10:00")), "{time}");
    }
}

#[test]
fn clock_set_back_neither_repeats_nor_stops_reminders() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 10:01");
    assert_eq!(rig.notifier.count(), 2);
    rig.jump("2026-12-30 07:30");
    rig.run_until("2026-12-30 08:05");
    assert_eq!(rig.notifier.count(), 2, "08:00 was already used");
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Cancelled));
    rig.run_until("2026-12-30 12:00");
    assert_eq!(rig.notifier.count(), 3);
}

#[test]
fn an_answer_at_the_deadline_belongs_to_the_user() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:10");
    rig.log(250);
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Logged));
    assert_eq!((rig.snapshot().level, rig.snapshot().ignored), (2, 0));

    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:10:00.001");
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Ignored));
}

#[test]
fn the_wait_ends_at_the_next_event() {
    let rig = Rig::ready("2026-12-30 07:00");
    assert_eq!(rig.engine.tick().unwrap().as_millis(), 30_000);
    rig.run_until("2026-12-30 07:59:48");
    assert_eq!(rig.engine.tick().unwrap().as_millis(), 12_000);
    rig.run_until("2026-12-30 08:00");
    rig.run_until("2026-12-30 08:10");
    assert_eq!(rig.engine.tick().unwrap().as_millis(), 1);
}

#[test]
fn day_change_and_sleep_cancel_an_open_reminder() {
    let rig = Rig::empty(at("2026-12-30 21:00"));
    rig.engine.save_preferences(hours(20 * 60, 4 * 60)).unwrap();
    rig.engine.save_profile(healthy(), manual(2000)).unwrap();
    rig.run_until("2026-12-30 23:55");
    force_due(&rig);
    rig.run_until("2026-12-31 00:01");
    let day = at("2026-12-30 12:00").date();
    let notices = rig.engine.history(day, day).unwrap().notices;
    assert_eq!(notices[0].response, Some(NoticeResponse::Cancelled));
    assert_eq!((rig.snapshot().level, rig.snapshot().ignored), (3, 0));

    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 22:55");
    force_due(&rig);
    rig.engine.tick().unwrap();
    let ignored = rig.snapshot().ignored;
    rig.run_until("2026-12-30 23:06");
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Cancelled));
    assert_eq!(rig.snapshot().ignored, ignored);
}

#[test]
fn short_and_custom_pauses_expire_and_reject_invalid_deadlines() {
    let rig = Rig::ready("2026-12-30 07:00");
    let now = rig.clock.now().timestamp().as_millisecond();
    let short = rig.engine.pause(PauseFor::HalfHour).unwrap();
    assert_eq!(short.paused.unwrap().until_ms, Some(now + 1_800_000));
    let pause = |until_ms| {
        rig.engine
            .set_pause(wavy_core::PauseRequest::Until { until_ms })
    };
    for ms in [now - 1, now, now + 86_400_001, i64::MAX] {
        assert_eq!(pause(ms).unwrap_err(), wavy_core::ErrorCode::InvalidInput);
    }
    assert_eq!(
        pause(now + 86_400_000).unwrap().paused.unwrap().until_ms,
        Some(now + 86_400_000)
    );
    pause(now + 120_000).unwrap();
    rig.run_until("2026-12-30 07:02");
    assert_eq!(rig.snapshot().paused, None);
}

#[test]
fn pause_survives_a_restart_and_ends_by_itself() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:01");
    let paused = rig.engine.pause(PauseFor::TwoHours).unwrap();
    assert_eq!(paused.hold, Some(Hold::Paused));
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Cancelled));

    let rig = rig.restart();
    let until = rig.snapshot().paused.unwrap().until_ms;
    assert_eq!(until, Some(ms("2026-12-30 10:01")));
    assert_eq!(rig.next(), Some(ms("2026-12-30 12:00")));
    rig.run_until("2026-12-30 10:01");
    assert_eq!(rig.notifier.count(), 0);
    assert_eq!(rig.snapshot().paused, None);
    rig.run_until("2026-12-30 12:00");
    assert_eq!(rig.notifier.count(), 1);
}

#[test]
fn pause_until_tomorrow_and_until_resumed() {
    let rig = Rig::ready("2026-12-30 07:30");
    let paused = rig.engine.pause(PauseFor::Tomorrow).unwrap();
    assert_eq!(
        paused.paused.unwrap().until_ms,
        Some(ms("2026-12-31 07:00"))
    );
    assert_eq!(paused.next_ms, Some(ms("2026-12-31 08:00")));

    let forever = rig.engine.pause(PauseFor::Forever).unwrap();
    assert_eq!(forever.paused.unwrap().until_ms, None);
    assert_eq!(forever.next_ms, None);
    let resumed = rig.engine.pause(PauseFor::Off).unwrap();
    assert_eq!(
        (resumed.paused, resumed.next_ms),
        (None, Some(ms("2026-12-30 08:00")))
    );
}

#[test]
fn changing_the_schedule_cancels_but_changing_the_sound_does_not() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:01");
    let quiet = Preferences {
        sound: false,
        ..Preferences::default()
    };
    assert!(
        rig.engine
            .save_preferences(quiet)
            .unwrap()
            .open_notice_id
            .is_some()
    );
    let later = rig.engine.save_preferences(hours(8 * 60, 23 * 60)).unwrap();
    assert_eq!(later.open_notice_id, None);
    // The new interval is 113 min, and 08:56 would be only 56 min after the last reminder.
    assert_eq!(later.next_ms, Some(ms("2026-12-30 10:49")));
}

#[test]
fn snoozing_a_test_dismisses_it_without_logging_water_or_rescheduling() {
    let rig = Rig::ready("2026-12-30 09:00");
    let before = rig.snapshot();
    let notice = rig.engine.test_notification().unwrap();
    assert!(rig.notifier.last().can_snooze);

    let after = rig.engine.snooze(Some(&notice.id)).unwrap();
    assert_eq!(after.pure_ml, 0);
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Snoozed));
    assert!(dismissed(&rig, &notice.id));
    assert_eq!(after.next_ms, before.next_ms);
    assert_eq!(rig.next(), before.next_ms);
}

#[test]
fn a_test_changes_neither_tone_nor_schedule() {
    let rig = Rig::ready("2026-12-30 05:00");
    let before = rig.snapshot();
    let notice = rig.engine.test_notification().unwrap();
    assert_eq!(
        (notice.kind, notice.status),
        (NoticeKind::Test, NoticeStatus::Accepted)
    );
    assert_eq!(rig.engine.test_notification(), Err(ErrorCode::InvalidInput));
    assert_eq!(rig.snapshot(), before);
    rig.jump("2026-12-30 05:00:03");
    *lock(&rig.notifier.refuse) = true;
    assert_eq!(
        rig.engine.test_notification().unwrap().status,
        NoticeStatus::Failed
    );

    // Right before a reminder, a test must not count for its cooldown.
    *lock(&rig.notifier.refuse) = false;
    rig.run_until("2026-12-30 07:59");
    rig.engine.test_notification().unwrap();
    let before = rig.notifier.count();
    rig.run_until("2026-12-30 08:00");
    assert_eq!(rig.notifier.count(), before + 1);
}

#[test]
fn the_last_three_messages_are_not_repeated() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 22:00");
    let messages: Vec<_> = lock(&rig.notifier.shown)
        .iter()
        .map(|r| r.message_id.clone())
        .collect();
    assert_eq!(messages.len(), 8);
    for four in messages.windows(4) {
        assert!(!four[..3].contains(&four[3]), "{four:?}");
    }
}

#[test]
fn a_brief_restart_at_a_due_point_still_reminds() {
    // The stored schedule is an hour old in every case. Only lateness decides.
    for (time, shown) in [("08:00:00", 1), ("08:01:00", 1), ("08:01:01", 0)] {
        let rig = Rig::ready("2026-12-30 07:00");
        rig.run_until("2026-12-30 07:59:58");
        rig.jump(&format!("2026-12-30 {time}"));
        let again = rig.restart();
        again.engine.tick().unwrap();
        assert_eq!(again.notifier.count(), shown, "{time}");
        assert_eq!(again.next(), Some(ms("2026-12-30 10:00")), "{time}");
    }
}

#[test]
fn a_point_due_in_the_old_zone_is_dropped() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:59:59");
    // One second later it is 09:00 in Noronha, which is not on the grid.
    rig.clock
        .set(at_zone("2026-12-30 09:00", "America/Noronha"));
    rig.engine.tick().unwrap();
    assert_eq!(rig.notifier.count(), 0);
    let expected = at_zone("2026-12-30 10:00", "America/Noronha");
    assert_eq!(rig.next(), Some(expected.timestamp().as_millisecond()));
}

#[test]
fn a_clock_set_back_keeps_the_distance_between_reminders() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:00");
    rig.jump("2026-12-30 07:57");
    // The new grid has a point at 07:58, a minute of real time after the last reminder.
    let earlier = hours(6 * 60 + 58, 22 * 60 + 58);
    let after = rig.engine.save_preferences(earlier).unwrap();
    assert_eq!(after.next_ms, Some(ms("2026-12-30 09:58")));

    // A point that is already due meets the cooldown as well.
    force_due(&rig);
    rig.engine.tick().unwrap();
    assert_eq!(rig.notifier.count(), 1);
}

#[test]
fn a_snooze_returns_on_time_even_as_the_third_in_an_hour() {
    let rig = Rig::ready("2026-12-30 07:00");
    // 2000 ml in four hours: a reminder every 30 minutes.
    rig.engine.save_preferences(hours(7 * 60, 11 * 60)).unwrap();
    rig.run_until("2026-12-30 07:45");
    assert_eq!(rig.notifier.count(), 2);
    let promised = rig.engine.snooze(None).unwrap().next_ms;
    assert_eq!(promised, Some(ms("2026-12-30 07:55")));
    *lock(&rig.idle) = Some(Duration::ZERO);
    rig.run_until("2026-12-30 07:55");
    assert_eq!(rig.notifier.count(), 3);
    assert!(!rig.notifier.last().can_snooze);
}

#[test]
fn away_holds_one_water_point_without_waking_or_publishing_repeatedly() {
    let rig = Rig::ready("2026-12-30 07:59");
    *lock(&rig.idle) = Some(Duration::from_secs(180));
    rig.run_until("2026-12-30 08:00");
    assert_eq!(rig.next(), None);
    let changes = lock(&rig.changes).len();
    assert_eq!(rig.engine.tick().unwrap(), Duration::from_secs(30));
    rig.run_until("2026-12-30 10:15");
    assert_eq!(lock(&rig.changes).len(), changes);
    assert!(rig.notices().is_empty());
    *lock(&rig.idle) = Some(Duration::ZERO);
    rig.engine.tick().unwrap();
    rig.engine.tick().unwrap();
    assert_eq!(rig.notifier.count(), 1);
    assert_eq!(rig.next(), Some(ms("2026-12-30 12:00")));
    assert_eq!(rig.snapshot().ignored, 0);
}

#[test]
fn return_protects_the_next_regular_point() {
    // A late reminder pushes the next point to half an interval after it was shown. At 09:50 the
    // answer window would end exactly at 10:00.
    for (time, count, next, at_ten) in [
        ("09:00", 1, "10:00", 2),
        ("09:00:30", 1, "12:00", 1),
        ("09:49", 1, "12:00", 1),
        ("09:50", 1, "12:00", 1),
        ("09:50:01", 0, "10:00", 1),
    ] {
        let rig = Rig::ready("2026-12-30 07:59");
        *lock(&rig.idle) = Some(Duration::from_secs(180));
        rig.run_until(&format!("2026-12-30 {time}"));
        *lock(&rig.idle) = Some(Duration::from_secs(10));
        rig.engine.tick().unwrap();
        assert_eq!(rig.notifier.count(), count, "{time}");
        assert_eq!(
            rig.next(),
            Some(ms(&format!("2026-12-30 {next}"))),
            "{time}"
        );
        rig.run_until("2026-12-30 10:00:30");
        assert_eq!(rig.notifier.count(), at_ten, "{time}");
        // Someone at the computer who ignores the late reminder still raises the tone.
        assert_eq!(rig.snapshot().ignored, u8::from(count == 1), "{time}");
        rig.run_until("2026-12-30 12:00");
        assert_eq!(rig.notifier.count(), at_ten + 1, "{time}");
    }
}

#[test]
fn a_held_snooze_also_moves_the_next_regular_point() {
    let rig = Rig::ready("2026-12-30 07:59");
    rig.run_until("2026-12-30 08:00");
    rig.engine.snooze(None).unwrap();
    *lock(&rig.idle) = Some(Duration::from_secs(180));
    rig.run_until("2026-12-30 09:49");
    assert_eq!(rig.notifier.count(), 1);
    *lock(&rig.idle) = Some(Duration::ZERO);
    rig.engine.tick().unwrap();
    assert_eq!(rig.notifier.count(), 2);
    assert_eq!(rig.next(), Some(ms("2026-12-30 12:00")));
}

#[test]
fn snoozing_a_held_reminder_keeps_its_distance_to_the_next_point() {
    let rig = Rig::ready("2026-12-30 07:59");
    *lock(&rig.idle) = Some(Duration::from_secs(180));
    rig.run_until("2026-12-30 09:40");
    *lock(&rig.idle) = Some(Duration::from_secs(10));
    rig.engine.tick().unwrap();
    rig.engine.snooze(None).unwrap();
    // The return is on time, but the reminder before it was late.
    rig.run_until("2026-12-30 09:50");
    assert_eq!(rig.notifier.count(), 2);
    assert_eq!(rig.next(), Some(ms("2026-12-30 12:00")));
}

#[test]
fn a_snooze_on_time_skips_no_point() {
    let rig = Rig::ready("2026-12-30 07:00");
    // A reminder every 30 minutes, at 07:15, 07:45, 08:15...
    rig.engine.save_preferences(hours(7 * 60, 11 * 60)).unwrap();
    rig.run_until("2026-12-30 07:22");
    rig.engine.snooze(None).unwrap();
    rig.run_until("2026-12-30 07:32");
    assert_eq!(rig.notifier.count(), 2);
    assert_eq!(rig.next(), Some(ms("2026-12-30 07:45")));
}

#[test]
fn a_point_that_fails_a_gate_is_dropped_and_not_held() {
    let present = Duration::from_secs(10);
    for busy in [Duration::from_secs(180), Duration::ZERO] {
        // Too much water in the last hour.
        let rig = Rig::ready("2026-12-30 07:45");
        let past = entry(Kind::Water, 750, Some(ms("2026-12-30 07:30")));
        rig.engine.add_entry(past).unwrap();
        *lock(&rig.idle) = Some(busy);
        rig.run_until("2026-12-30 08:00");
        assert_eq!(rig.next(), Some(ms("2026-12-30 10:00")), "{busy:?}");
        *lock(&rig.idle) = Some(present);
        rig.run_until("2026-12-30 08:31");
        assert_eq!(rig.notifier.count(), 0, "{busy:?}");

        // A returned snooze still waits for an answer at 10:00.
        let rig = Rig::ready("2026-12-30 09:00");
        *lock(&rig.idle) = Some(present);
        rig.sql(&format!(
            "UPDATE schedule SET due_ms = {}, due_kind = 'snooze'",
            ms("2026-12-30 09:55")
        ));
        rig.run_until("2026-12-30 09:55");
        assert_eq!(rig.notifier.count(), 1);
        *lock(&rig.idle) = Some(busy);
        rig.run_until("2026-12-30 10:00");
        assert_eq!(rig.next(), Some(ms("2026-12-30 12:00")), "{busy:?}");
        *lock(&rig.idle) = Some(present);
        rig.run_until("2026-12-30 10:06");
        assert_eq!(rig.notifier.count(), 1, "{busy:?}");
    }
}

#[test]
fn a_reminder_waiting_for_typing_is_still_planned_and_can_be_snoozed() {
    let rig = Rig::ready("2026-12-30 07:59");
    *lock(&rig.idle) = Some(Duration::ZERO);
    rig.run_until("2026-12-30 08:02");
    assert_eq!(rig.next(), Some(ms("2026-12-30 08:05")));
    let after = rig.engine.snooze(None).unwrap();
    assert_eq!(after.next_ms, Some(ms("2026-12-30 08:12")));
    rig.run_until("2026-12-30 08:11:30");
    assert_eq!(rig.notifier.count(), 0);
    rig.run_until("2026-12-30 08:12");
    assert_eq!(rig.notifier.count(), 1);
}

#[test]
fn pause_drops_a_held_point() {
    let rig = Rig::ready("2026-12-30 07:59");
    *lock(&rig.idle) = Some(Duration::from_secs(180));
    rig.run_until("2026-12-30 08:00");
    rig.engine.pause(PauseFor::Forever).unwrap();
    *lock(&rig.idle) = Some(Duration::ZERO);
    rig.engine.tick().unwrap();
    assert_eq!(rig.notifier.count(), 0);
}

#[test]
fn only_idle_covering_the_entire_answer_window_prevents_escalation() {
    for (seconds, ignored) in [(601, 0), (480, 1), (1, 1)] {
        let rig = Rig::ready("2026-12-30 07:59");
        rig.run_until("2026-12-30 08:10");
        *lock(&rig.idle) = Some(Duration::from_secs(seconds));
        rig.jump("2026-12-30 08:10:01");
        let snapshot = rig.snapshot();
        assert_eq!(snapshot.ignored, ignored);
        assert_eq!(snapshot.level, 3 + ignored);
        let expected = if ignored == 0 {
            NoticeResponse::Cancelled
        } else {
            NoticeResponse::Ignored
        };
        assert_eq!(rig.notices()[0].response, Some(expected));
    }
}

#[test]
fn typing_waits_for_a_gap_or_five_minutes() {
    for (seconds, time) in [(5, "08:01"), (0, "08:05")] {
        let rig = Rig::ready("2026-12-30 07:59");
        *lock(&rig.idle) = Some(Duration::ZERO);
        rig.run_until("2026-12-30 08:00:30");
        assert_eq!(rig.next(), Some(ms("2026-12-30 08:05")));
        assert_eq!(rig.notifier.count(), 0);
        *lock(&rig.idle) = Some(Duration::from_secs(seconds));
        rig.run_until(&format!("2026-12-30 {time}"));
        assert_eq!(rig.notifier.count(), 1);
    }
}

#[test]
fn sleep_drops_a_held_point() {
    let rig = Rig::ready("2026-12-30 21:59");
    *lock(&rig.idle) = Some(Duration::from_secs(180));
    rig.run_until("2026-12-30 22:00");
    assert_eq!(rig.next(), None);
    rig.run_until("2026-12-30 23:00");
    assert_eq!(rig.next(), Some(ms("2026-12-31 08:00")));
    assert_eq!(rig.notifier.count(), 0);
}

#[test]
fn only_ticks_and_expired_water_notices_sample_presence() {
    let mut rig = Rig::ready("2026-12-30 07:59:30");
    let calls = Arc::new(Mutex::new(0));
    let counter = calls.clone();
    Arc::get_mut(&mut rig.engine).unwrap().presence = Arc::new(move || {
        *lock(&counter) += 1;
        None
    });
    rig.snapshot();
    let preferences = rig.engine.settings().unwrap().preferences;
    rig.engine.save_preferences(preferences).unwrap();
    assert_eq!(*lock(&calls), 0);

    rig.jump("2026-12-30 08:00");
    rig.engine.tick().unwrap();
    assert!(rig.snapshot().open_notice_id.is_some());
    assert_eq!(*lock(&calls), 1);
    rig.run_until("2026-12-30 08:10");
    let before = *lock(&calls);
    rig.snapshot();
    assert_eq!(*lock(&calls), before);
    rig.jump("2026-12-30 08:10:01");
    assert_eq!(rig.snapshot().ignored, 1);
    rig.snapshot();
    assert_eq!(*lock(&calls), before + 1);
}

#[test]
fn an_expired_away_notice_stays_on_screen_and_can_still_log() {
    let rig = Rig::ready("2026-12-30 07:59");
    rig.run_until("2026-12-30 08:00");
    let id = rig.notifier.last().notice_id;
    *lock(&rig.idle) = Some(Duration::from_secs(630));
    rig.run_until("2026-12-30 08:10:30");
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Cancelled));
    assert!(!dismissed(&rig, &id));
    *lock(&rig.idle) = Some(Duration::ZERO);
    assert_eq!(rig.engine.add_quick(Some((&id, 250))).unwrap().pure_ml, 250);
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Cancelled));
}

#[test]
fn a_held_snooze_is_not_dropped_for_a_point_that_will_be_skipped() {
    let rig = Rig::ready("2026-12-30 07:59");
    *lock(&rig.idle) = Some(Duration::from_secs(180));
    rig.run_until("2026-12-30 09:45");
    *lock(&rig.idle) = Some(Duration::from_secs(10));
    rig.engine.tick().unwrap();
    assert_eq!(rig.notifier.count(), 1);
    // The late one skips 10:00.
    assert_eq!(rig.next(), Some(ms("2026-12-30 12:00")));

    rig.jump("2026-12-30 09:46");
    rig.engine.snooze(None).unwrap();
    *lock(&rig.idle) = Some(Duration::from_secs(180));
    rig.run_until("2026-12-30 09:56");
    assert_eq!(rig.notifier.count(), 1);

    *lock(&rig.idle) = Some(Duration::from_secs(10));
    rig.run_until("2026-12-30 09:57");
    assert_eq!(rig.notifier.count(), 2);
    assert_eq!(rig.notices()[0].kind, wavy_core::NoticeKind::Snooze);
    assert_eq!(rig.next(), Some(ms("2026-12-30 12:00")));
}
