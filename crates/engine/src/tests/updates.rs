use super::*;
use wavy_core::{PauseFor, Weekend};

fn address(tag: &str) -> String {
    format!("https://github.com/vncsmnl/wavy/releases/tag/{tag}")
}

#[test]
fn consent_and_daily_attempts_survive_restart_and_failure() {
    let rig = Rig::empty(at("2027-01-01 09:00"));
    let e = &rig.engine;
    for manual in [true, false] {
        assert_eq!(e.begin_check(manual).unwrap(), None);
        assert!(!e.checking_allowed(manual));
        assert!(e.check_updates(manual, |_| panic!("before setup")).is_err());
    }
    e.save_profile(healthy(), manual(2000)).unwrap();
    assert!(e.check_updates(false, |_| None).is_err());
    let rig = rig.restart();
    let e = &rig.engine;
    // No answer: again an hour later, and after an answer only the next day.
    rig.jump("2027-01-01 09:59");
    assert_eq!(e.begin_check(false).unwrap(), None);
    assert_eq!(e.claim_update().unwrap(), None);
    rig.jump("2027-01-01 10:00");
    assert_eq!(
        e.check_updates(false, |_| Some(address("v0.0.1"))),
        Ok(None)
    );
    rig.jump("2027-01-02 09:59");
    assert_eq!(e.begin_check(false).unwrap(), None);
    rig.jump("2027-01-02 10:00");
    assert!(e.begin_check(false).unwrap().is_some());
    e.save_preferences(Preferences {
        check_updates: false,
        ..Preferences::default()
    })
    .unwrap();
    rig.jump("2027-01-03 10:00");
    assert!(!e.checking_allowed(false));
    assert_eq!(e.begin_check(false).unwrap(), None);
    assert!(e.check_updates(false, |_| panic!("disabled")).is_err());
    let version = e
        .check_updates(true, |allowed| {
            assert!(allowed());
            Some(address("v99.0.0"))
        })
        .unwrap();
    assert_eq!(version.as_deref(), Some("99.0.0"));
    assert_eq!(e.claim_update().unwrap(), None);
}

#[test]
fn wait_for_a_quiet_slot_and_remember_delivery() {
    let rig = Rig::ready("2027-01-01 06:30");
    let e = &rig.engine;
    let now = e.begin_check(false).unwrap().unwrap();
    e.finish_check(now, false, Some("1.0.0")).unwrap();
    assert_eq!(e.claim_update().unwrap(), None);
    e.save_preferences(Preferences {
        weekend: Weekend::Off,
        ..Preferences::default()
    })
    .unwrap();
    rig.jump("2027-01-02 09:00");
    assert_eq!(e.claim_update().unwrap(), None);
    rig.jump("2027-01-04 07:55");
    assert_eq!(e.claim_update().unwrap(), None);
    rig.jump("2027-01-04 09:00");
    e.pause(PauseFor::Forever).unwrap();
    assert_eq!(e.claim_update().unwrap(), None);
    e.pause(PauseFor::Off).unwrap();
    let (_, v, prev) = e.claim_update().unwrap().unwrap();
    e.retry_update(&v, prev.as_deref()).unwrap();
    // Refused by the system: silent until the next check, even one that finds no network.
    for time in ["09:01", "11:00"] {
        rig.jump(&format!("2027-01-04 {time}"));
        assert_eq!(e.claim_update().unwrap(), None, "{time}");
    }
    assert!(e.check_updates(false, |_| None).is_err());
    assert!(e.claim_update().unwrap().is_some());
    let reopened = rig.restart();
    drop(rig);
    let rig = reopened;
    assert_eq!(rig.engine.claim_update().unwrap(), None);
    assert_eq!(rig.snapshot().available_update.as_deref(), Some("1.0.0"));
    assert_eq!(rig.engine.erase_all().unwrap().available_update, None);
}

#[test]
fn leave_space_before_and_after_a_break() {
    let rig = Rig::ready("2027-01-01 07:00");
    let e = &rig.engine;
    let mut prefs = Preferences::default();
    prefs.breaks.eyes.alert = wavy_core::Alert::Notify;
    prefs.water_alert = wavy_core::Alert::Off;
    e.save_preferences(prefs).unwrap();
    let now = e.begin_check(false).unwrap().unwrap();
    e.finish_check(now, false, Some("99.0.0")).unwrap();
    rig.run_until("2027-01-01 07:25");
    assert_eq!(e.claim_update().unwrap(), None);
    rig.run_until("2027-01-01 07:30");
    let id = rig.snapshot().open_break.unwrap().id;
    e.answer_break(&id, wavy_core::BreakResponse::Done).unwrap();
    rig.run_until("2027-01-01 07:39");
    assert_eq!(e.claim_update().unwrap(), None);
    rig.run_until("2027-01-01 07:41");
    assert!(e.claim_update().unwrap().is_some());
}

#[test]
fn a_finished_check_publishes_the_new_version() {
    let rig = Rig::ready("2027-01-01 09:00");
    let e = &rig.engine;
    let last = || lock(&rig.changes).last().unwrap().available_update.clone();
    for (manual, tag, expected) in [
        (false, "v99.0.0", Some("99.0.0")),
        (true, "v99.1.0", Some("99.1.0")),
        (true, "v0.0.1", None),
    ] {
        let before = lock(&rig.changes).len();
        e.check_updates(manual, |_| Some(address(tag))).unwrap();
        // Read from what was published, because asking for a snapshot would be another action.
        assert_eq!(lock(&rig.changes).len(), before + 1, "{tag}");
        assert_eq!(last().as_deref(), expected);
    }
}

fn offer_update(e: &Engine) {
    let now = e.begin_check(false).unwrap().unwrap();
    e.finish_check(now, false, Some("99.0.0")).unwrap();
}

#[test]
fn corrected_clock_allows_a_new_check_after_refusal() {
    let rig = Rig::ready("2028-01-02 09:00");
    let e = &rig.engine;
    offer_update(e);
    let (_, v, prev) = e.claim_update().unwrap().unwrap();
    e.retry_update(&v, prev.as_deref()).unwrap();
    rig.jump("2027-01-02 09:00");
    assert_eq!(e.claim_update().unwrap(), None);
    offer_update(e);
    assert!(e.claim_update().unwrap().is_some());
    assert_eq!(e.begin_check(false).unwrap(), None);
}

#[test]
fn successive_releases_share_spacing() {
    let rig = Rig::ready("2026-12-30 09:00");
    let e = &rig.engine;
    offer_update(e);
    assert!(e.claim_update().unwrap().is_some());
    rig.run_until("2026-12-30 09:01");
    let now = e.begin_check(true).unwrap().unwrap();
    e.finish_check(now, true, Some("99.1.0")).unwrap();
    assert_eq!(e.claim_update().unwrap(), None);
    rig.run_until("2026-12-30 09:10");
    assert!(e.claim_update().unwrap().is_some());
}

#[test]
fn held_water_blocks_a_release() {
    let rig = Rig::ready("2026-12-30 07:59");
    *lock(&rig.idle) = Some(Duration::from_secs(180));
    rig.run_until("2026-12-30 08:00");
    assert_eq!(rig.snapshot().next_ms, None);
    offer_update(&rig.engine);
    assert_eq!(rig.engine.claim_update().unwrap(), None);
}

#[test]
fn two_breaks_leave_no_room_for_a_release() {
    let rig = Rig::ready("2026-12-30 07:00");
    let mut prefs = Preferences::default();
    prefs.breaks.eyes.alert = wavy_core::Alert::Notify;
    prefs.water_alert = wavy_core::Alert::Off;
    rig.engine.save_preferences(prefs).unwrap();
    rig.run_until("2026-12-30 08:11");
    offer_update(&rig.engine);
    assert_eq!(rig.engine.claim_update().unwrap(), None);
    rig.run_until("2026-12-30 08:30");
    assert!(rig.engine.claim_update().unwrap().is_some());
}

#[test]
fn release_reserves_room_for_planned_water() {
    let rig = Rig::ready("2026-12-30 07:00");
    let mut prefs = Preferences::default();
    prefs.breaks.eyes.alert = wavy_core::Alert::Notify;
    rig.engine.save_preferences(prefs).unwrap();
    rig.run_until("2026-12-30 07:41");
    offer_update(&rig.engine);
    assert_eq!(rig.engine.claim_update().unwrap(), None);
    rig.run_until("2026-12-30 08:00");
    assert!(rig.snapshot().open_notice_id.is_some());
}

#[test]
fn only_a_shown_release_counts_against_later_breaks() {
    for refused in [true, false] {
        let rig = Rig::ready("2026-12-30 07:00");
        let mut prefs = Preferences::default();
        prefs.breaks.eyes.alert = wavy_core::Alert::Notify;
        prefs.water_alert = wavy_core::Alert::Off;
        let e = &rig.engine;
        e.save_preferences(prefs).unwrap();
        rig.run_until("2026-12-30 07:41");
        offer_update(e);
        let (_, v, prev) = e.claim_update().unwrap().unwrap();
        if refused {
            e.retry_update(&v, prev.as_deref()).unwrap();
        }
        rig.run_until("2026-12-30 08:00");
        assert_eq!(rig.snapshot().open_break.is_some(), refused);
    }
}
