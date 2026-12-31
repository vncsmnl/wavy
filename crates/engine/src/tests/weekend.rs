//! Different hours on Saturday and Sunday. 2027-01-01 is a Friday.

use wavy_core::{Alert, Hold, NoticeResponse, PauseFor, Weekend};

use super::*;

const OFF: Weekend = Weekend::Off;

fn own(wake_min: u32, sleep_min: u32) -> Weekend {
    Weekend::Own {
        wake_min,
        sleep_min,
    }
}

fn save(rig: &Rig, preferences: Preferences, weekend: Weekend) -> Result<Snapshot> {
    rig.engine.save_preferences(Preferences {
        weekend,
        ..preferences
    })
}

#[test]
fn friday_night_ends_on_saturday_and_the_weekend_is_silent() {
    let rig = Rig::ready("2027-01-01 19:00");
    save(&rig, hours(20 * 60, 2 * 60), OFF).unwrap();
    rig.jump("2027-01-02 01:00");
    let night = rig.snapshot();
    assert_eq!(
        (night.hold, night.next_ms),
        (None, Some(ms("2027-01-02 01:37")))
    );
    rig.run_until("2027-01-02 01:38");
    assert_eq!(rig.notifier.count(), 1);

    let monday = Some(ms("2027-01-04 20:22"));
    for time in ["2027-01-02 02:00", "2027-01-02 21:00", "2027-01-03 20:00"] {
        rig.jump(time);
        rig.run_to(
            rig.clock
                .now()
                .checked_add(jiff::Span::new().minutes(50))
                .unwrap(),
        );
        let silent = rig.snapshot();
        assert_eq!(silent.interval_min, None);
        assert_eq!((silent.hold, silent.next_ms), (Some(Hold::DayOff), monday));
    }
    assert_eq!(rig.notifier.count(), 1);
    rig.log(250);
    assert_eq!(rig.snapshot().pure_ml, 250, "the diary still works");

    rig.jump("2027-01-04 20:21");
    rig.run_until("2027-01-04 20:22");
    assert_eq!(rig.notifier.count(), 2);
}

#[test]
fn sunday_night_ends_on_monday() {
    let rig = Rig::ready("2027-01-03 19:00");
    save(&rig, hours(7 * 60, 23 * 60), own(20 * 60, 2 * 60)).unwrap();
    rig.jump("2027-01-04 01:36");
    assert_eq!(rig.snapshot().hold, None);
    rig.run_until("2027-01-04 01:37");
    assert_eq!(rig.notifier.count(), 1);
    rig.run_until("2027-01-04 02:00");
    let after = rig.snapshot();
    assert_eq!(
        (after.hold, after.next_ms),
        (Some(Hold::Asleep), Some(ms("2027-01-04 08:00")))
    );
}

#[test]
fn a_short_weekend_has_its_own_interval() {
    let rig = Rig::ready("2027-01-02 10:00");
    save(&rig, Preferences::default(), own(10 * 60, 14 * 60)).unwrap();
    assert_eq!(rig.snapshot().interval_min, Some(30));
    rig.run_until("2027-01-02 11:46");
    // 10:15, 10:45, 11:15 and 11:45. The weekday interval is two hours.
    assert_eq!(rig.notifier.count(), 4);
}

#[test]
fn friday_points_to_monday_after_the_goal_or_a_pause() {
    let rig = Rig::ready("2027-01-01 12:00");
    save(&rig, Preferences::default(), OFF).unwrap();
    let paused = rig.engine.pause(PauseFor::Tomorrow).unwrap();
    assert_eq!(
        paused.paused.unwrap().until_ms,
        Some(ms("2027-01-04 07:00"))
    );
    rig.engine.pause(PauseFor::Off).unwrap();
    rig.log(2000);
    let met = rig.snapshot();
    assert_eq!(
        (met.hold, met.next_ms),
        (Some(Hold::GoalMet), Some(ms("2027-01-04 08:00")))
    );
}

#[test]
fn choosing_a_silent_weekend_applies_at_once() {
    let rig = Rig::ready("2027-01-02 07:00");
    rig.run_until("2027-01-02 08:01");
    let id = rig.notifier.last().notice_id;
    let after = save(&rig, Preferences::default(), OFF).unwrap();
    assert_eq!(
        (after.hold, after.open_notice_id, after.next_ms),
        (Some(Hold::DayOff), None, Some(ms("2027-01-04 08:00")))
    );
    assert!(lock(&rig.notifier.dismissed).contains(&id));
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Cancelled));
    // Snoozing cannot bring a reminder into the silence either.
    let snoozed = rig.engine.snooze(None).unwrap();
    assert_eq!(snoozed.next_ms, Some(ms("2027-01-04 08:10")));

    let back = save(&rig, Preferences::default(), Weekend::Same).unwrap();
    assert_eq!(
        (back.hold, back.next_ms),
        (None, Some(ms("2027-01-02 10:00")))
    );
}

#[test]
fn the_goal_must_fit_the_weekend_too() {
    let rig = Rig::ready("2026-12-30 07:00");
    let save = |weekend| save(&rig, Preferences::default(), weekend);
    assert_eq!(save(own(600, 720)), Err(ErrorCode::UnsafeGoal));
    assert_eq!(save(own(600, 660)), Err(ErrorCode::InvalidInput));
    save(own(600, 840)).unwrap();
    assert_eq!(
        rig.engine.save_goal(manual(2800)),
        Err(ErrorCode::UnsafeGoal)
    );
    save(OFF).unwrap();
    rig.engine.save_goal(manual(2800)).unwrap();
}

#[test]
fn breaks_rest_at_the_weekend_and_start_whole_on_monday() {
    let rig = Rig::ready("2027-01-01 22:00");
    rig.engine.save_goal(GoalInput::Off).unwrap();
    let mut preferences = Preferences::default();
    preferences.breaks.eyes.alert = Alert::Notify;
    save(&rig, preferences, OFF).unwrap();
    assert!(rig.snapshot().next_break.is_some());
    rig.run_until("2027-01-01 23:00");
    let before = rig.notifier.count();
    assert!(before > 0);
    assert!(rig.snapshot().next_break.is_none());
    for time in ["2027-01-02 08:00", "2027-01-03 15:00"] {
        rig.jump(time);
        rig.run_to(
            rig.clock
                .now()
                .checked_add(jiff::Span::new().minutes(40))
                .unwrap(),
        );
        assert!(rig.snapshot().next_break.is_none());
    }
    assert_eq!(rig.notifier.count(), before);
    rig.jump("2027-01-04 06:59");
    rig.run_until("2027-01-04 07:00");
    assert_eq!(
        rig.snapshot().next_break.unwrap().at_ms,
        ms("2027-01-04 07:30")
    );
}

#[test]
fn a_silent_weekend_keeps_the_streak() {
    let rig = Rig::ready("2026-12-31 09:00");
    rig.log(2000);
    rig.jump("2027-01-01 09:00");
    rig.log(2000);
    rig.jump("2027-01-04 09:00");
    let today = rig.clock.now().date();
    let streak = || rig.engine.history(today, today).unwrap().streak;
    assert_eq!(streak(), 0);
    save(&rig, Preferences::default(), OFF).unwrap();
    assert_eq!(streak(), 2);
    let late = entry(Kind::Water, 250, Some(ms("2027-01-02 12:00")));
    rig.engine.add_entry(late).unwrap();
    assert_eq!(streak(), 2, "a glass on a silent day costs nothing");
}
