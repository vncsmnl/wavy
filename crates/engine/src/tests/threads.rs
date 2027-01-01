//! Races, callbacks and the loop thread.

use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use wavy_core::{NoticeResponse, NoticeStatus, PauseFor};

use super::*;
use crate::{Scheduler, storage};

const PATIENCE: Duration = Duration::from_secs(10);

/// Slots of every reserved reminder, oldest first.
fn slots(rig: &Rig) -> Vec<Timestamp> {
    let conn = rusqlite::Connection::open(rig.database()).unwrap();
    let rows = storage::read_all(&conn).unwrap().notices;
    rows.iter().map(|row| row.slot.parse().unwrap()).collect()
}

#[test]
fn two_ticks_on_the_same_slot_show_exactly_one_reminder() {
    let rig = Rig::ready("2026-12-01 07:00");
    let zone = rig.clock.now().time_zone().clone();
    let mut expected = Vec::new();
    // 25 days of 8 real points.
    for round in 0..200 {
        let slot = ms("2026-12-01 08:00") + (round / 8 * 24 + round % 8 * 2) * 60 * MINUTE;
        let slot = Timestamp::from_millisecond(slot).unwrap();
        let before = slot - jiff::SignedDuration::from_secs(30);
        rig.clock.set(before.to_zoned_datetime(zone.clone()));
        assert_eq!(rig.next(), Some(slot.as_millisecond()), "{slot}");
        rig.clock.set(slot.to_zoned_datetime(zone.clone()));
        let start = Barrier::new(2);
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| {
                    start.wait();
                    rig.engine.tick().unwrap();
                });
            }
        });
        expected.push(slot);
        assert_eq!(rig.notifier.count(), expected.len(), "{slot}");
    }
    assert_eq!(slots(&rig), expected);
}

#[test]
fn an_entry_and_a_tick_at_the_same_instant_agree() {
    for _ in 0..25 {
        let rig = Rig::ready("2026-12-30 07:00");
        rig.run_until("2026-12-30 07:59:59");
        rig.jump("2026-12-30 08:00");
        let start = Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                start.wait();
                rig.engine.tick().unwrap();
            });
            scope.spawn(|| {
                start.wait();
                rig.log(250);
            });
        });
        // Whoever came first, the entry answered the point and the next one is the same.
        let notices = rig.notices();
        assert!(notices.len() <= 1 && rig.notifier.count() <= notices.len());
        for notice in notices {
            assert_eq!(notice.response, Some(NoticeResponse::Logged));
        }
        assert_eq!(rig.snapshot().open_notice_id, None);
        assert_eq!(rig.next(), Some(ms("2026-12-30 10:00")));
    }
}

#[test]
fn an_entry_just_before_the_tick_leaves_nothing_to_show() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:59:59");
    rig.jump("2026-12-30 08:00");
    rig.log(250);
    rig.engine.tick().unwrap();
    assert!(slots(&rig).is_empty());
    assert_eq!(rig.next(), Some(ms("2026-12-30 10:00")));
}

#[test]
fn a_pause_between_the_reservation_and_the_show_wins() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:59:30");
    let target: Arc<Mutex<Option<Arc<Engine>>>> = Arc::default();
    let inside = target.clone();
    let notifier = Arc::new(FakeNotifier::default());
    let engine = Engine::open_with_presence(
        config(&rig.dir),
        rig.clock.clone(),
        notifier.clone(),
        Arc::new(|| None),
        Arc::new(move |snapshot| {
            let engine = lock(&inside).clone();
            if let Some(engine) = engine.filter(|_| snapshot.open_notice_id.is_some()) {
                engine.pause(PauseFor::Forever).unwrap();
            }
        }),
    );
    let engine = Arc::new(engine.unwrap());
    *lock(&target) = Some(engine.clone());
    rig.jump("2026-12-30 08:00");
    engine.tick().unwrap();
    assert_eq!(notifier.count(), 0);
    assert!(engine.snapshot().unwrap().paused.is_some());
    let notice = &rig.notices()[0];
    assert_eq!(notice.status, NoticeStatus::Unknown);
    assert_eq!(notice.response, Some(NoticeResponse::Cancelled));
    *lock(&target) = None;
}

#[test]
fn erase_invalidates_a_preview_still_reading() {
    let rig = Rig::ready("2026-12-30 07:00");
    let path = rig.dir.path().join("old.json");
    rig.engine.export(crate::ExportFormat::Json, &path).unwrap();
    let (started, reading) = channel();
    let (resume, paused) = channel();
    std::thread::scope(|scope| {
        let engine = &rig.engine;
        let preview = scope.spawn(move || {
            engine.preview_with_reader(|| {
                started.send(()).unwrap();
                paused.recv_timeout(PATIENCE).unwrap();
                crate::backup::read_file(&path)
            })
        });
        reading.recv_timeout(PATIENCE).unwrap();
        rig.engine.erase_all().unwrap();
        resume.send(()).unwrap();
        assert_eq!(preview.join().unwrap().err(), Some(ErrorCode::Cancelled));
        assert!(lock(&rig.engine.pending_import).pending.is_none());
    });
}

#[test]
fn no_import_can_be_prepared_while_erasing() {
    let rig = Rig::ready("2026-12-30 07:00");
    let state = lock(&rig.engine.state);
    std::thread::scope(|scope| {
        let erase = scope.spawn(|| rig.engine.erase_all().unwrap());
        // The erase waits for the state, and must already hold the place where imports are kept.
        let start = std::time::Instant::now();
        let mut held = 0;
        while held < 20 && start.elapsed() < PATIENCE / 5 {
            held = if rig.engine.pending_import.try_lock().is_err() {
                held + 1
            } else {
                0
            };
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(state);
        erase.join().unwrap();
        assert_eq!(held, 20);
    });
    assert!(rig.engine.pending_import.try_lock().is_ok());
}

#[test]
fn an_entry_while_the_reminder_is_being_shown_answers_it() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 07:59:59");
    let engine = rig.engine.clone();
    rig.notifier.on_show(move |reminder| {
        engine.add_quick(Some((&reminder.notice_id, 250))).unwrap();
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
    let opened = Engine::open_with_presence(
        config(&dir),
        Arc::new(FakeClock(Mutex::new(at("2026-12-30 09:00")))),
        Arc::new(FakeNotifier::default()),
        Arc::new(|| None),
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
