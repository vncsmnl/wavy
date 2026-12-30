//! Races, callbacks and the loop thread.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use wavy_core::{NoticeResponse, NoticeStatus, PauseFor};

use super::*;
use crate::Scheduler;

const PATIENCE: Duration = Duration::from_secs(10);

#[test]
fn ticks_and_entries_together_never_repeat_a_slot() {
    let rig = Rig::ready("2026-12-01 07:00");
    for round in 0..200 {
        // A new slot each round: 25 days of 8 points.
        let slot = ms("2026-12-01 08:00") + (round / 8 * 24 + round % 8 * 2) * 60 * MINUTE;
        let now = Timestamp::from_millisecond(slot).unwrap();
        rig.clock
            .set(now.to_zoned_datetime(at("2026-12-30 08:00").time_zone().clone()));
        rig.snapshot();
        rig.sql(&format!("UPDATE schedule SET due_ms = {slot}"));
        std::thread::scope(|scope| {
            scope.spawn(|| rig.engine.tick().unwrap());
            scope.spawn(|| rig.engine.tick().unwrap());
            scope.spawn(|| rig.log(1));
        });
    }
    let (from, to) = (at("2026-12-01 12:00").date(), at("2026-12-25 12:00").date());
    let history = rig.engine.history(from, to).unwrap();
    assert_eq!(history.entries.len(), 200);
    let notices = history.notices;
    let mut times: Vec<_> = notices.iter().map(|notice| notice.attempted_ms).collect();
    times.sort_unstable();
    times.dedup();
    assert_eq!(times.len(), notices.len(), "one reminder per slot");
    assert_eq!(rig.notifier.count(), notices.len(), "each shown once");
    assert!(!notices.is_empty());
    assert!(
        notices
            .iter()
            .all(|notice| notice.status == NoticeStatus::Accepted)
    );
}

#[test]
fn an_entry_while_the_reminder_is_being_shown_answers_it() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:59:59");
    let engine = rig.engine.clone();
    rig.notifier.on_show(move |reminder| {
        engine.add_quick(Some(&reminder.notice_id)).unwrap();
    });
    rig.run_until("2026-12-30 08:00");
    let notice = &rig.notices()[0];
    assert_eq!(notice.status, NoticeStatus::Accepted);
    assert_eq!(notice.response, Some(NoticeResponse::Logged));
    let dismissed = lock(&rig.notifier.dismissed).clone();
    // Once by the entry, before it was on screen, and once after.
    assert_eq!(dismissed, [notice.id.clone(), notice.id.clone()]);
}

#[test]
fn erasing_while_the_reminder_is_being_shown_removes_it() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:59:59");
    let engine = rig.engine.clone();
    rig.notifier.on_show(move |_| {
        engine.erase_all().unwrap();
    });
    rig.run_until("2026-12-30 08:00");
    assert!(rig.notices().is_empty());
    assert_eq!(lock(&rig.notifier.dismissed).len(), 2);
}

#[test]
fn the_newest_snapshot_is_delivered_last() {
    let rig = Rig::ready("2026-12-30 09:00");
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| (0..25).for_each(|_| drop(rig.log(1))));
        }
    });
    let totals: Vec<_> = lock(&rig.changes).iter().map(|seen| seen.pure_ml).collect();
    assert!(totals.is_sorted(), "{totals:?}");
    assert_eq!(totals.last(), Some(&100));
}

#[test]
fn the_callback_may_use_the_engine_and_may_panic() {
    let dir = TempDir::new().unwrap();
    let engine: Arc<Mutex<Option<Arc<Engine>>>> = Arc::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let (inside, counted) = (engine.clone(), calls.clone());
    let opened = Engine::open(
        config(&dir),
        Arc::new(FakeClock(Mutex::new(at("2026-12-30 09:00")))),
        Arc::new(FakeNotifier::default()),
        Arc::new(move |_| {
            let engine = lock(&inside).clone().unwrap();
            match counted.fetch_add(1, Ordering::SeqCst) {
                0 => drop(engine.add_quick(None).unwrap()),
                1 => panic!("broken callback"),
                _ => {}
            }
        }),
    );
    let opened = Arc::new(opened.unwrap());
    *lock(&engine) = Some(opened.clone());
    opened.add_quick(None).unwrap();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "the inner change is delivered too"
    );
    opened.add_quick(None).unwrap();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        3,
        "a panic does not stop later changes"
    );
    *lock(&engine) = None;
}

#[test]
fn commands_wake_the_loop_and_drop_stops_it() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:59");
    let (sender, shown) = channel();
    let sender = Mutex::new(sender);
    rig.notifier.on_show(move |reminder| {
        lock(&sender).send(reminder.notice_id.clone()).unwrap();
        panic!("broken notifier");
    });
    let scheduler = Scheduler::start(rig.engine.clone());
    std::thread::sleep(Duration::from_millis(50));
    rig.jump("2026-12-30 08:00");
    // The loop would sleep for 30 s more. Changing anything makes it look at the clock.
    rig.engine
        .save_preferences(Preferences {
            sound: false,
            ..Preferences::default()
        })
        .unwrap();
    shown.recv_timeout(PATIENCE).unwrap();

    // The notifier panicked inside the loop. It still answers the next command.
    rig.jump("2026-12-30 08:00:30");
    rig.engine.pause(PauseFor::Off).unwrap();
    rig.sql(&format!(
        "DELETE FROM notice; UPDATE schedule SET due_ms = {}",
        ms("2026-12-30 08:00:30")
    ));
    rig.engine.save_preferences(Preferences::default()).unwrap();
    shown.recv_timeout(PATIENCE).unwrap();

    let (sender, stopped) = channel();
    std::thread::spawn(move || {
        drop(scheduler);
        sender.send(()).unwrap();
    });
    stopped.recv_timeout(PATIENCE).unwrap();
}
