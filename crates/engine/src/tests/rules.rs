//! Acceptance rows 3, 12 and 13, history and settings.

use wavy_core::{Hold, Method, Mode, NoticeResponse, PauseFor};

use super::*;

#[test]
fn logging_adds_edits_and_deletes() {
    let rig = Rig::ready("2026-12-30 09:00");
    let ids: Vec<_> = [150, 250, 350, 500, 750, 1000, 125]
        .into_iter()
        .map(|ml| rig.log(ml))
        .collect();
    rig.log_as(Kind::Other, 200);
    let total = rig.snapshot();
    assert_eq!((total.pure_ml, total.other_ml), (3125, 200));

    let now = ms("2026-12-30 09:00");
    rig.engine.edit_entry(edit(&ids[6], 100, now)).unwrap();
    assert_eq!(rig.engine.delete_entry(&ids[0]).unwrap().pure_ml, 2950);
    assert_eq!(rig.engine.delete_entry(&ids[0]), Err(ErrorCode::NotFound));

    let refused = [
        entry(Kind::Water, 0, None),
        entry(Kind::Water, 100, Some(now + 1)),
        entry(Kind::Water, 100, Some(now - 366 * 24 * 60 * MINUTE - 1)),
    ];
    for bad in refused {
        assert_eq!(rig.engine.add_entry(bad), Err(ErrorCode::InvalidInput));
    }
    // A negative volume cannot even be received.
    let json = r#"{"id":"a","kind":"water","ml":-1,"label":null,"occurredMs":null}"#;
    assert!(serde_json::from_str::<NewEntry>(json).is_err());
    assert_eq!(rig.snapshot().pure_ml, 2950);
}

#[test]
fn adding_yesterdays_water_keeps_the_open_reminder_and_tone() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 16:01");
    let before = rig.snapshot();
    assert!(before.open_notice_id.is_some());
    assert_eq!(before.level, 4);
    let past = entry(Kind::Water, 250, Some(ms("2026-12-29 12:00")));
    let after = rig.engine.add_entry(past).unwrap();
    assert_eq!(after.open_notice_id, before.open_notice_id);
    assert_eq!((after.level, after.ignored), (before.level, before.ignored));
    assert_eq!(after.pure_ml, before.pure_ml);
}

#[test]
fn past_entries_change_totals_only() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:01");
    let before = rig.snapshot();
    let past = entry(Kind::Water, 250, Some(ms("2026-12-30 07:30")));
    let after = rig.engine.add_entry(past).unwrap();
    assert_eq!(after.pure_ml, 250);
    assert_eq!(after.open_notice_id, before.open_notice_id);
    assert_eq!((after.level, after.next_ms), (before.level, before.next_ms));

    // Unless they complete the goal: then there is nothing left to remind about.
    let rest = entry(Kind::Water, 1750, Some(ms("2026-12-30 07:30")));
    let met = rig.engine.add_entry(rest).unwrap();
    assert_eq!(met.open_notice_id, None);
    assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Cancelled));
}

#[test]
fn only_a_new_time_moves_an_entry_to_another_day() {
    let rig = Rig::ready("2026-12-30 23:30");
    let id = rig.log(250);
    let logged = ms("2026-12-30 23:30");
    // Two hours later the traveller is in Lisbon, where it is already the 31st.
    rig.clock.set(at_zone("2026-12-31 04:30", "Europe/Lisbon"));
    rig.engine.edit_entry(edit(&id, 300, logged)).unwrap();
    let kept = rig.engine.entry(&id).unwrap();
    assert_eq!(
        (kept.day.to_string(), kept.zone),
        ("2026-12-30".into(), ZONE.into())
    );

    rig.engine
        .edit_entry(edit(&id, 300, logged + MINUTE))
        .unwrap();
    let moved = rig.engine.entry(&id).unwrap();
    assert_eq!(
        (moved.day.to_string(), moved.zone),
        ("2026-12-31".into(), "Europe/Lisbon".into())
    );
}

#[test]
fn volume_of_a_very_old_entry_can_be_fixed() {
    let rig = Rig::ready("2026-01-01 12:00");
    let id = rig.log(250);
    let logged = ms("2026-01-01 12:00");
    rig.jump("2027-06-01 12:00");
    rig.engine.edit_entry(edit(&id, 300, logged)).unwrap();
    assert_eq!(rig.engine.entry(&id).unwrap().ml, 300);
    let moved = rig.engine.edit_entry(edit(&id, 300, logged + 1));
    assert_eq!(moved, Err(ErrorCode::InvalidInput));
}

#[test]
fn health_answers_stop_reminders_at_once() {
    let underage = Profile {
        age: Some(17),
        ..healthy()
    };
    let answered = |screening| Profile {
        screening: Some(screening),
        professional_ml: Some(1500),
        ..healthy()
    };
    for profile in [
        underage,
        answered(Screening::Yes),
        answered(Screening::Unsure),
    ] {
        let rig = Rig::ready("2026-12-30 07:00");
        rig.run_until("2026-12-30 08:01");
        // The interface may still send the goal the old profile had.
        let after = rig.engine.save_profile(profile, manual(2000)).unwrap();
        assert_eq!(after.mode, Mode::Passive);
        assert_eq!(
            (after.goal_ml, after.next_ms, after.hold),
            (None, None, None)
        );
        assert_eq!(after.open_notice_id, None);
        assert_eq!(rig.notices()[0].response, Some(NoticeResponse::Cancelled));
        let settings = rig.engine.settings().unwrap();
        assert_eq!(settings.goal.unwrap().method, Method::Off);
        assert_eq!(settings.evaluation.pure_ml, None);
        assert_eq!(
            rig.engine.save_goal(manual(2000)),
            Err(ErrorCode::HealthBlocked)
        );
        rig.run_until("2026-12-30 12:01");
        assert_eq!(rig.notifier.count(), 1);
        let day = rig.clock.now().date();
        assert_eq!(rig.engine.history(day, day).unwrap().streak, 0);
    }
}

#[test]
fn unanswered_screening_keeps_the_goal_without_reminders() {
    let rig = Rig::empty(at("2026-12-30 07:00"));
    let after = rig.engine.save_goal(manual(2000)).unwrap();
    assert_eq!(
        (after.mode, after.goal_ml, after.next_ms),
        (Mode::Active, Some(2000), None)
    );
    rig.run_until("2026-12-30 08:01");
    assert_eq!(rig.notifier.count(), 0);
    let after = rig
        .engine
        .save_profile(Profile::default(), manual(2000))
        .unwrap();
    assert_eq!(
        (after.goal_ml, after.next_ms, after.onboarded),
        (Some(2000), None, true)
    );
}

#[test]
fn a_lot_in_one_hour_silences_reminders() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 09:00:30");
    rig.log(500);
    rig.run_until("2026-12-30 09:59:29");
    let after = rig.engine.add_entry(entry(Kind::Other, 200, None)).unwrap();
    assert_eq!((after.pure_ml, after.hold), (500, Some(Hold::TooFast)));
    rig.run_until("2026-12-30 10:00:29.999");
    assert_eq!(rig.snapshot().hold, Some(Hold::TooFast));
    rig.run_until("2026-12-30 10:00:30");
    assert_eq!(rig.snapshot().hold, None);
}

#[test]
fn a_point_inside_the_silence_is_dropped() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:30");
    // Dated in the past, so it does not move the plan by itself.
    let past = entry(Kind::Water, 700, Some(ms("2026-12-30 08:29")));
    rig.engine.add_entry(past).unwrap();
    let past = entry(Kind::Other, 700, Some(ms("2026-12-30 08:30")));
    rig.engine.add_entry(past).unwrap();
    rig.sql(&format!(
        "UPDATE schedule SET due_ms = {}",
        ms("2026-12-30 09:20")
    ));
    rig.run_until("2026-12-30 09:21");
    assert_eq!(rig.notifier.count(), 1);
    assert_eq!(rig.next(), Some(ms("2026-12-30 10:00")));
}

#[test]
fn unsafe_goals_are_refused_from_both_sides() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.engine.save_goal(manual(2800)).unwrap();
    let four_hours = hours(8 * 60, 12 * 60);
    let refused = rig.engine.save_preferences(four_hours.clone());
    assert_eq!(refused, Err(ErrorCode::UnsafeGoal));
    assert_eq!(
        rig.engine.settings().unwrap().preferences,
        Preferences::default()
    );

    rig.engine.save_goal(manual(2000)).unwrap();
    rig.engine.save_preferences(four_hours).unwrap();
    assert_eq!(
        rig.engine.save_goal(manual(2800)),
        Err(ErrorCode::UnsafeGoal)
    );
    assert_eq!(rig.snapshot().goal_ml, Some(2000));
}

#[test]
fn a_met_goal_silences_until_tomorrow() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:01");
    let id = rig.log(2000);
    let met = rig.snapshot();
    assert_eq!(
        (met.hold, met.next_ms),
        (Some(Hold::GoalMet), Some(ms("2026-12-31 08:00")))
    );
    rig.run_until("2026-12-30 11:00");
    assert_eq!(rig.notifier.count(), 1);
    let after = rig
        .engine
        .edit_entry(edit(&id, 200, ms("2026-12-30 08:01")))
        .unwrap();
    assert_eq!(
        (after.hold, after.next_ms),
        (None, Some(ms("2026-12-30 12:00")))
    );
}

#[test]
fn a_new_goal_applies_to_the_whole_day_and_not_to_the_past() {
    let rig = Rig::ready("2026-12-28 09:00");
    rig.log(2000);
    rig.jump("2026-12-29 09:00");
    rig.log(1500);
    rig.engine.save_goal(manual(1500)).unwrap();
    rig.jump("2026-12-30 09:00");
    rig.log(500);
    let (from, to) = (at("2026-12-27 12:00").date(), at("2026-12-30 12:00").date());
    let history = rig.engine.history(from, to).unwrap();
    let days: Vec<_> = history
        .days
        .iter()
        .map(|day| (day.goal_ml, day.met))
        .collect();
    assert_eq!(
        days,
        [
            (None, false),
            (Some(2000), true),
            (Some(1500), true),
            (Some(1500), false)
        ]
    );
    assert_eq!(history.streak, 2);
    assert_eq!(
        history.average_ml,
        Some(1750),
        "two finished days, today excluded"
    );

    // The streak does not depend on the range asked for.
    assert_eq!(rig.engine.history(to, to).unwrap().streak, 2);
}

#[test]
fn a_goal_saved_after_the_clock_moved_back_is_the_one_in_force() {
    let rig = Rig::ready("2026-12-30 12:00");
    rig.jump("2026-12-30 09:00");
    assert_eq!(
        rig.engine.save_goal(manual(1500)).unwrap().goal_ml,
        Some(1500)
    );
}

#[test]
fn history_range_is_limited() {
    let rig = Rig::ready("2026-12-30 09:00");
    let day = |text: &str| at(&format!("{text} 12:00")).date();
    let ask = |from, to| rig.engine.history(day(from), day(to));
    assert_eq!(ask("2026-10-30", "2026-12-30").unwrap().days.len(), 62);
    assert_eq!(
        ask("2026-10-29", "2026-12-30"),
        Err(ErrorCode::InvalidInput)
    );
    assert_eq!(
        ask("2026-12-30", "2026-12-29"),
        Err(ErrorCode::InvalidInput)
    );
}

#[test]
fn settings_explain_the_estimate_in_use() {
    let rig = Rig::empty(at("2026-12-30 07:00"));
    let goal = GoalInput::Efsa {
        food_ml: 500,
        drinks_ml: 300,
    };
    let saved = rig.engine.save_profile(healthy(), goal).unwrap();
    assert_eq!(saved.goal_ml, Some(1700));
    let settings = rig.engine.settings().unwrap();
    assert_eq!(settings.evaluation.pure_ml, Some(1700));
    rig.engine.save_goal(manual(1800)).unwrap();
    assert_eq!(rig.engine.settings().unwrap().evaluation.drinks_ml, None);
}

#[test]
fn a_new_starting_level_applies_today() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.engine.pause(PauseFor::OneHour).unwrap();
    let polite = Preferences {
        initial_level: 1,
        ..Preferences::default()
    };
    let after = rig.engine.save_preferences(polite).unwrap();
    assert_eq!(after.level, 1);
    assert!(after.paused.is_some(), "preferences do not touch the pause");
}

#[test]
fn a_goal_that_became_unsafe_before_its_day_never_reminds() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.engine.save_preferences(hours(7 * 60, 11 * 60)).unwrap();
    // Wavy no longer leaves such a goal behind, but earlier versions did.
    rig.sql(
        "INSERT INTO goal (id, effective_day, method, pure_ml, created_ms)
         VALUES ('later', '2026-12-31', 'manual', 9000, 1)",
    );
    rig.jump("2026-12-31 07:00");
    assert_eq!(rig.next(), None);
    rig.run_until("2026-12-31 07:20");
    assert_eq!(rig.notifier.count(), 0);
}
