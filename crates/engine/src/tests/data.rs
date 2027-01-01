//! Acceptance rows 4 and 20, backup, export and import.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use rusqlite_migration::M;
use serde_json::{Value, json};
use wavy_core::{Language, Mode, PauseFor, Preferences, Theme, Weekend};

use super::*;
use crate::{ExportFormat, storage};

fn file(rig: &Rig, name: &str) -> PathBuf {
    rig.dir.path().join(name)
}

fn export(rig: &Rig, name: &str) -> Value {
    let path = file(rig, name);
    rig.engine.export(ExportFormat::Json, &path).unwrap();
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn import(rig: &Rig, content: &Value) -> Result<Snapshot> {
    let path = file(rig, "import.json");
    fs::write(&path, content.to_string()).unwrap();
    let preview = rig.engine.preview_import(&path)?;
    rig.engine.apply_import(&preview.token)
}

fn backups(rig: &Rig) -> Vec<PathBuf> {
    fs::read_dir(rig.dir.path().join("data/backups"))
        .map(|items| items.map(|item| item.unwrap().path()).collect())
        .unwrap_or_default()
}

/// Two days with every kind of row.
fn lived_in() -> Rig {
    let rig = Rig::ready("2026-12-29 07:00");
    rig.run_until("2026-12-29 08:11");
    let tea = NewEntry {
        label: Some("  =Chá, \"verde\" ".into()),
        ..entry(Kind::Other, 200, None)
    };
    rig.engine.add_entry(tea).unwrap();
    rig.engine.test_notification().unwrap();
    rig.jump("2026-12-30 09:00");
    rig.log(250);
    rig.engine.save_goal(manual(1800)).unwrap();
    rig
}

#[test]
fn an_entry_survives_a_crash() {
    let rig = Rig::ready("2026-12-30 09:00");
    rig.log(250);
    let snapshot = rig.restart().snapshot();
    assert_eq!((snapshot.pure_ml, snapshot.goal_ml), (250, Some(2000)));
}

#[test]
fn a_newer_database_is_left_untouched() {
    let rig = lived_in();
    let dir = TempDir::new().unwrap();
    let folder = dir.path().join("data");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("wavy.db");
    fs::copy(rig.engine.backup_now().unwrap(), &path).unwrap();
    // WAL mode is written in the file header, so opening it carelessly would change it.
    Connection::open(&path)
        .unwrap()
        .execute_batch("PRAGMA journal_mode = WAL; PRAGMA user_version = 99;")
        .unwrap();
    let before = fs::read(&path).unwrap();

    let opened = Engine::open_with_presence(
        config(&dir),
        rig.clock.clone(),
        rig.notifier.clone(),
        Arc::new(|| None),
        Arc::new(|_| {}),
    );
    assert_eq!(opened.err(), Some(ErrorCode::NewerSchema));
    assert_eq!(fs::read(&path).unwrap(), before);
    // Nothing new beside it either: no backup and no side files.
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn a_newer_version_still_in_the_log_is_noticed() {
    let rig = lived_in();
    let before = fs::read(rig.database()).unwrap();
    // The engine is still open, so this change stays in the `-wal` file.
    rig.sql("PRAGMA user_version = 99");
    assert_eq!(fs::read(rig.database()).unwrap(), before);
    let opened = Engine::open_with_presence(
        config(&rig.dir),
        rig.clock.clone(),
        rig.notifier.clone(),
        Arc::new(|| None),
        Arc::new(|_| {}),
    );
    assert_eq!(opened.err(), Some(ErrorCode::NewerSchema));
    assert_eq!(fs::read(rig.database()).unwrap(), before);
}

#[test]
fn a_damaged_file_is_an_error_and_not_a_fresh_start() {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join("data")).unwrap();
    let path = dir.path().join("data/wavy.db");
    fs::write(&path, "not a database".repeat(100)).unwrap();
    let before = fs::read(&path).unwrap();
    let clock = Arc::new(FakeClock(Mutex::new(at("2026-12-30 09:00"))));
    let opened = Engine::open_with_presence(
        config(&dir),
        clock,
        Arc::new(FakeNotifier::default()),
        Arc::new(|| None),
        Arc::new(|_| {}),
    );
    assert_eq!(opened.err(), Some(ErrorCode::Storage));
    assert_eq!(fs::read(&path).unwrap(), before);
}

static GOOD_UPGRADE: &[M<'static>] = &[
    M::up(include_str!("../../migrations/001_initial.sql")),
    M::up(include_str!("../../migrations/002_theme.sql")),
    M::up("ALTER TABLE entry ADD COLUMN note TEXT;"),
];
static BAD_UPGRADE: &[M<'static>] = &[
    M::up(include_str!("../../migrations/001_initial.sql")),
    M::up(include_str!("../../migrations/002_theme.sql")),
    M::up("DELETE FROM entry; ALTER TABLE missing ADD COLUMN note TEXT;"),
];

#[test]
fn migrating_backs_up_first_and_a_failure_changes_nothing() {
    let rig = lived_in();
    let source = rig.engine.backup_now().unwrap();
    let entries = |conn: &Connection| storage::entries(conn).unwrap().len();
    for (migrations, works) in [(BAD_UPGRADE, false), (GOOD_UPGRADE, true)] {
        let dir = TempDir::new().unwrap();
        let (path, folder) = (dir.path().join("wavy.db"), dir.path().join("backups"));
        fs::copy(&source, &path).unwrap();
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "DROP TABLE updates;
             ALTER TABLE preferences DROP COLUMN check_updates;
             ALTER TABLE preferences DROP COLUMN weekend;
             ALTER TABLE preferences DROP COLUMN breaks;
             ALTER TABLE preferences DROP COLUMN water_alert;
             ALTER TABLE preferences DROP COLUMN break_sound;
             PRAGMA user_version = 2;",
            )
            .unwrap();
        let opened = storage::open(&path, &folder, migrations);
        assert_eq!(opened.is_ok(), works);
        drop(opened);
        let conn = Connection::open(&path).unwrap();
        assert_eq!(entries(&conn), 2);
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, if works { 3 } else { 2 });
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    }
}

#[test]
fn a_backup_is_one_complete_file() {
    let rig = lived_in();
    let path = rig.engine.backup_now().unwrap();
    assert_eq!(
        backups(&rig),
        std::slice::from_ref(&path),
        "no temporary or side file stays"
    );
    let alone = file(&rig, "alone.db");
    fs::copy(path, &alone).unwrap();
    let conn = Connection::open(alone).unwrap();
    assert_eq!(storage::entries(&conn).unwrap().len(), 2);
}

#[test]
fn json_round_trip_loses_nothing() {
    let rig = lived_in();
    // Already paused, which is the one thing an import changes on purpose.
    rig.engine.pause(PauseFor::Forever).unwrap();
    let before = export(&rig, "one.json");
    let other = Rig::empty(rig.clock.now());
    let after = import(&other, &before).unwrap();
    assert_eq!(export(&other, "two.json"), before);
    assert_eq!(after.next_ms, None);
    assert!(after.paused.is_some_and(|paused| paused.until_ms.is_none()));
    assert_eq!(after.pure_ml, 250);
    assert_eq!(before["entries"].as_array().unwrap().len(), 2);
    assert_eq!(before["notices"].as_array().unwrap().len(), 2);
}

#[test]
fn import_pauses_and_settles_what_was_open() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:01");
    let id = rig.notifier.last().notice_id;
    let open = export(&rig, "open.json");
    let after = import(&rig, &open).unwrap();
    assert_eq!((after.open_notice_id, after.next_ms), (None, None));
    assert!(lock(&rig.notifier.dismissed).contains(&id));
    assert_eq!(backups(&rig).len(), 1);
    let resumed = rig.engine.pause(PauseFor::Off).unwrap();
    assert_eq!(resumed.next_ms, Some(ms("2026-12-30 10:00")));
}

#[test]
fn an_import_that_fails_half_way_keeps_the_old_data() {
    let rig = lived_in();
    let incoming = export(&rig, "incoming.json");
    rig.log(300);
    let before = export(&rig, "before.json");
    rig.sql(
        "CREATE TRIGGER broken BEFORE INSERT ON notice
         BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
    );
    let path = file(&rig, "incoming.json");
    let token = rig.engine.preview_import(&path).unwrap().token;
    assert_eq!(rig.engine.apply_import(&token), Err(ErrorCode::Storage));
    assert_eq!(export(&rig, "after.json"), before);

    rig.sql("DROP TRIGGER broken");
    assert_eq!(rig.engine.apply_import(&token).unwrap().pure_ml, 250);
    assert_eq!(rig.engine.apply_import(&token), Err(ErrorCode::NotFound));
    assert_eq!(export(&rig, "last.json")["entries"], incoming["entries"]);
}

#[test]
fn a_bad_file_is_refused_before_anything_changes() {
    let rig = lived_in();
    let good = export(&rig, "good.json");
    let changed = |pointer: &str, value: Value| {
        let mut content = good.clone();
        *content
            .pointer_mut(pointer)
            .unwrap_or_else(|| panic!("{pointer}")) = value;
        content
    };
    let mut repeated = good.clone();
    let first = repeated["entries"][0].clone();
    repeated["entries"].as_array_mut().unwrap().push(first);
    let mut unknown = good.clone();
    unknown["entries"][0]["extra"] = json!(1);
    let future = ms("2027-01-05 09:00");
    // 9000 ml in 12 hours is refused today, so it cannot wait in the file for tomorrow either.
    let mut tomorrow = good.clone();
    tomorrow["goals"][0]["effectiveDay"] = json!("2026-12-31");
    tomorrow["goals"][0]["pureMl"] = json!(9000);
    tomorrow["preferences"]["wakeMin"] = json!(600);
    tomorrow["preferences"]["sleepMin"] = json!(1320);
    let bad = [
        repeated,
        unknown,
        changed("/format", json!("other")),
        changed("/entries/0/ml", json!(0)),
        changed("/entries/0/ml", json!(5001)),
        changed("/entries/0/kind", json!("beer")),
        changed("/entries/0/day", json!("2026-12-28")),
        changed("/entries/0/occurredMs", json!(future)),
        changed("/entries/0/label", json!("two\nlines")),
        changed("/entries/0/id", json!("")),
        changed("/goals/0/pureMl", json!(null)),
        changed("/goals/0/effectiveDay", json!("-009999-01-01")),
        changed("/notices/0/goalId", json!("missing")),
        changed("/notices/0/level", json!(5)),
        changed("/notices/0/slot", json!("whenever")),
        changed("/notices/0/slot", json!("9999-12-30T00:00:00Z")),
        changed("/goals/0/createdMs", json!(future)),
        changed("/goals/0/effectiveDay", json!("2027-01-05")),
        tomorrow,
        changed("/entries/0/createdMs", json!(future)),
        changed("/preferences/wakeMin", json!(1380)),
        changed("/preferences/snoozeMin", json!(5)),
        changed("/profile/age", json!(0)),
        // A file must not turn reminders on for someone the health rules protect.
        changed("/profile/screening", json!("yes")),
        changed("/profile/age", json!(17)),
    ];
    for content in &bad {
        assert_eq!(import(&rig, content), Err(ErrorCode::InvalidBackup));
    }
    let newer = changed("/schemaVersion", json!(5));
    assert_eq!(import(&rig, &newer), Err(ErrorCode::NewerSchema));
    assert_eq!(export(&rig, "after.json"), good);
    assert!(backups(&rig).is_empty());
}

#[test]
fn an_oversized_file_is_refused() {
    let rig = Rig::ready("2026-12-30 09:00");
    let path = file(&rig, "big.json");
    fs::File::create(&path)
        .unwrap()
        .set_len(50 * 1024 * 1024 + 1)
        .unwrap();
    assert_eq!(
        rig.engine.preview_import(&path).err(),
        Some(ErrorCode::InvalidBackup)
    );
}

#[test]
fn json_falls_back_to_compact_and_never_replaces_a_file_with_an_oversized_export() {
    let rig = lived_in();
    let path = file(&rig, "diary.json");
    let limit = export(&rig, "diary.json").to_string().len() as u64;
    assert!(fs::metadata(&path).unwrap().len() > limit);
    let save = |max| rig.engine.export_with_limit(ExportFormat::Json, &path, max);
    assert_eq!(save(limit), Ok(2));
    assert_eq!(fs::metadata(&path).unwrap().len(), limit);
    assert_eq!(rig.engine.preview_import(&path).unwrap().entries, 2);
    fs::write(&path, "keep").unwrap();
    assert_eq!(save(limit - 1), Err(ErrorCode::ExportTooLarge));
    assert_eq!(fs::read_to_string(path).unwrap(), "keep");
}

#[test]
fn discard_only_releases_the_matching_preview() {
    let rig = lived_in();
    let path = file(&rig, "diary.json");
    export(&rig, "diary.json");
    let old = rig.engine.preview_import(&path).unwrap().token;
    let new = rig.engine.preview_import(&path).unwrap().token;
    rig.engine.discard_import(&old);
    rig.engine.apply_import(&new).unwrap();
    let token = rig.engine.preview_import(&path).unwrap().token;
    rig.engine.discard_import(&token);
    assert_eq!(rig.engine.apply_import(&token), Err(ErrorCode::NotFound));
}

#[test]
fn closing_the_panel_releases_its_preview() {
    let rig = lived_in();
    export(&rig, "diary.json");
    let token = rig
        .engine
        .preview_import(&file(&rig, "diary.json"))
        .unwrap()
        .token;
    rig.engine.close_import_panel();
    assert_eq!(rig.engine.apply_import(&token), Err(ErrorCode::NotFound));
}

#[test]
fn csv_is_readable_and_runs_no_formula() {
    let rig = lived_in();
    rig.sql("DROP TABLE notice");
    let path = file(&rig, "entries.csv");
    fs::write(&path, "old content").unwrap();
    assert_eq!(rig.engine.export(ExportFormat::Csv, &path), Ok(2));
    let text = fs::read_to_string(&path).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines[0], "id,day,occurred_at,zone,kind,label,ml");
    let row = lines[1].split_once(',').unwrap().1;
    assert_eq!(
        row,
        "2026-12-29,2026-12-29T08:11:00-03:00,America/Sao_Paulo,other,\"'=Chá, \"\"verde\"\"\",200"
    );
    let names = fs::read_dir(rig.dir.path())
        .unwrap()
        .map(|item| item.unwrap().file_name());
    assert_eq!(names.count(), 2, "only the data folder and the export");
}

#[test]
fn a_failed_export_leaves_nothing() {
    let rig = lived_in();
    let target = file(&rig, "folder");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("mine.txt"), "").unwrap();
    assert!(rig.engine.export(ExportFormat::Json, &target).is_err());
    assert_eq!(fs::read_dir(rig.dir.path()).unwrap().count(), 2);
    let missing = Path::new("missing/folder/file.json");
    assert!(
        rig.engine
            .export(ExportFormat::Json, &rig.dir.path().join(missing))
            .is_err()
    );
}

#[test]
fn erasing_leaves_an_empty_database_and_foreign_files() {
    let rig = lived_in();
    rig.jump("2026-12-30 10:00");
    export(&rig, "mine.json");
    let token = rig
        .engine
        .preview_import(&file(&rig, "mine.json"))
        .unwrap()
        .token;
    let backup = rig.engine.backup_now().unwrap();
    // The name the save dialog suggests, and files the user may keep beside the backups.
    let foreign = [
        "wavy-2026-12-30.json",
        "wavy-2026-12-30.csv",
        "wavy-notes.txt",
        "wavy-copy.db",
        "holiday.txt",
    ]
    .map(|name| backup.with_file_name(name));
    for file in &foreign {
        fs::write(file, "").unwrap();
    }
    let unfinished = backup.with_extension("db.tmp");
    fs::write(&unfinished, "").unwrap();

    let after = rig.engine.erase_all().unwrap();
    assert_eq!(
        (after.pure_ml, after.mode, after.onboarded),
        (0, Mode::NoGoal, false)
    );
    assert_eq!(after.next_ms, None);
    assert!(!backup.exists() && !unfinished.exists());
    assert!(foreign.iter().all(|file| file.exists()) && file(&rig, "mine.json").exists());
    assert_eq!(rig.engine.settings().unwrap().profile, Profile::default());
    assert_eq!(rig.engine.apply_import(&token), Err(ErrorCode::NotFound));
    let day = at("2026-12-30 12:00").date();
    let history = rig.engine.history(day.yesterday().unwrap(), day).unwrap();
    assert!(history.entries.is_empty() && history.notices.is_empty());

    // The new database works and keeps its data.
    rig.log(250);
    assert_eq!(rig.restart().snapshot().pure_ml, 250);
}

#[test]
fn an_imported_estimate_must_match_its_profile() {
    let rig = Rig::ready("2026-12-29 07:00");
    let estimate = GoalInput::Efsa {
        food_ml: 500,
        drinks_ml: 300,
    };
    rig.engine.save_goal(estimate).unwrap();
    let good = export(&rig, "good.json");
    let last = good["goals"].as_array().unwrap().len() - 1;
    for (figure, forged) in [("pureMl", 10_000), ("totalMl", 2600)] {
        for day in ["2026-12-29", "2026-12-31"] {
            let mut content = good.clone();
            content["goals"][last]["effectiveDay"] = json!(day);
            content["goals"][last][figure] = json!(forged);
            assert_eq!(import(&rig, &content), Err(ErrorCode::InvalidBackup));
        }
    }
    let mut incomplete = good.clone();
    incomplete["profile"]["sex"] = json!(null);
    assert_eq!(import(&rig, &incomplete), Err(ErrorCode::InvalidBackup));

    // An estimate that is only history may come from an older profile.
    rig.jump("2026-12-30 07:00");
    rig.engine.save_goal(manual(1800)).unwrap();
    let mut history = export(&rig, "history.json");
    history["profile"]["sex"] = json!("f");
    assert_eq!(import(&rig, &history).unwrap().goal_ml, Some(1800));
}

#[test]
fn importing_settles_many_open_notices_without_touching_the_screen() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:01");
    let mut content = export(&rig, "open.json");
    for minute in 0..50 {
        let mut copy = content["notices"][0].clone();
        copy["id"] = json!(format!("copy-{minute}"));
        copy["slot"] = json!(format!("2026-12-30T10:{minute:02}:00Z"));
        content["notices"].as_array_mut().unwrap().push(copy);
    }
    let other = Rig::empty(rig.clock.now());
    import(&other, &content).unwrap();
    let notices = other.notices();
    assert_eq!(notices.len(), 51);
    let cancelled = Some(wavy_core::NoticeResponse::Cancelled);
    assert!(notices.iter().all(|notice| notice.response == cancelled));
    assert!(lock(&other.notifier.dismissed).is_empty());
}

#[test]
fn an_old_notification_cannot_write_into_a_new_diary() {
    let rig = Rig::ready("2026-12-30 07:00");
    rig.run_until("2026-12-30 08:00");
    let id = rig.notifier.last().notice_id;
    rig.engine.erase_all().unwrap();
    let late = rig.engine.add_quick(Some((&id, 250)));
    assert_eq!(late, Err(ErrorCode::NotFound));
    assert_eq!(rig.snapshot().pure_ml, 0);
}

#[cfg(windows)]
#[test]
fn a_failed_erase_keeps_the_diary_and_its_backups() {
    use std::os::windows::fs::OpenOptionsExt;
    let rig = Rig::ready("2026-12-30 07:00");
    rig.log(250);
    let backup = rig.engine.backup_now().unwrap();
    // Shares reading and writing, but not deleting.
    let holder = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(rig.database())
        .unwrap();
    assert!(rig.engine.erase_all().is_err());
    assert!(backup.exists());
    rig.log(250);
    assert_eq!(rig.snapshot().pure_ml, 500);

    drop(holder);
    assert_eq!(rig.engine.erase_all().unwrap().pure_ml, 0);
    assert!(!backup.exists());
}

#[test]
fn without_a_database_every_call_fails_until_it_opens_again() {
    let rig = Rig::ready("2026-12-30 07:00");
    // What an erase leaves when the new database cannot be opened.
    drop(lock(&rig.engine.state).conn.take());
    fs::write(rig.database(), "not a database".repeat(100)).unwrap();
    assert_eq!(rig.engine.snapshot(), Err(ErrorCode::Storage));
    assert_eq!(rig.engine.tick(), Err(ErrorCode::Storage));
    assert_eq!(rig.engine.backup_now(), Err(ErrorCode::Storage));
    assert!(backups(&rig).is_empty());

    fs::remove_file(rig.database()).unwrap();
    rig.log(250);
    assert_eq!(rig.snapshot().pure_ml, 250);
}

#[test]
fn looking_for_an_open_reminder_does_not_read_the_history() {
    let rig = lived_in();
    let plan: String = Connection::open(rig.database())
        .unwrap()
        .query_row(
            &format!("EXPLAIN QUERY PLAN {}", storage::OPEN_NOTICE),
            [],
            |row| row.get("detail"),
        )
        .unwrap();
    assert!(plan.contains("notice_open"), "{plan}");
}

static FIRST_RELEASE: &[M<'static>] = &[M::up(include_str!("../../migrations/001_initial.sql"))];

#[test]
fn a_database_without_the_appearance_follows_the_system() {
    let dir = TempDir::new().unwrap();
    let (path, folder) = (dir.path().join("wavy.db"), dir.path().join("backups"));
    let old = storage::open(&path, &folder, FIRST_RELEASE).unwrap();
    old.execute_batch("UPDATE preferences SET language = 'en', quick_ml = 350")
        .unwrap();
    drop(old);

    let conn = storage::open(&path, &folder, storage::MIGRATIONS).unwrap();
    let (preferences, _) = storage::preferences(&conn).unwrap();
    assert_eq!(preferences.theme, Theme::System);
    assert_eq!(
        (preferences.language, preferences.quick_ml),
        (Language::En, 350)
    );
}

#[test]
fn a_schema_1_backup_follows_the_system() {
    let rig = lived_in();
    let mut old = export(&rig, "new.json");
    old["schemaVersion"] = json!(1);
    old["preferences"].as_object_mut().unwrap().remove("theme");
    let other = Rig::empty(rig.clock.now());
    assert_eq!(import(&other, &old).unwrap().theme, Theme::System);
    assert_eq!(
        export(&other, "again.json")["preferences"]["theme"],
        "system"
    );
}

#[test]
fn a_schema_1_backup_cannot_choose_the_appearance() {
    let rig = lived_in();
    let mut old = export(&rig, "new.json");
    old["schemaVersion"] = json!(1);
    old["preferences"]["theme"] = json!("dark");
    assert_eq!(import(&rig, &old).unwrap().theme, Theme::System);
}

#[test]
fn a_schema_2_backup_states_the_appearance_with_the_preferences() {
    let rig = lived_in();
    let mut file = export(&rig, "new.json");
    file["preferences"].as_object_mut().unwrap().remove("theme");
    assert_eq!(import(&rig, &file), Err(ErrorCode::InvalidBackup));
    file["preferences"] = Value::Null;
    assert_eq!(import(&rig, &file).unwrap().theme, Theme::System);
}

#[test]
fn the_chosen_appearance_survives_a_round_trip() {
    let rig = lived_in();
    let preferences = Preferences {
        theme: Theme::Light,
        ..rig.engine.settings().unwrap().preferences
    };
    assert_eq!(
        rig.engine.save_preferences(preferences).unwrap().theme,
        Theme::Light
    );
    let saved = export(&rig, "light.json");
    assert_eq!(saved["schemaVersion"], 4);
    let other = Rig::empty(rig.clock.now());
    assert_eq!(import(&other, &saved).unwrap().theme, Theme::Light);
    assert_eq!(other.restart().snapshot().theme, Theme::Light);
}

#[test]
fn version_two_migrates_with_data_and_breaks_off() {
    let rig = lived_in();
    let source = rig.engine.backup_now().unwrap();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("wavy.db");
    fs::copy(source, &path).unwrap();
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            "DROP TABLE updates;
             ALTER TABLE preferences DROP COLUMN check_updates;
             ALTER TABLE preferences DROP COLUMN weekend;
         ALTER TABLE preferences DROP COLUMN breaks;
         ALTER TABLE preferences DROP COLUMN water_alert;
         ALTER TABLE preferences DROP COLUMN break_sound;
         PRAGMA user_version = 2;",
        )
        .unwrap();
    let conn = storage::open(&path, &dir.path().join("backups"), storage::MIGRATIONS).unwrap();
    let version: u32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 5);
    assert_eq!(storage::entries(&conn).unwrap().len(), 2);
    let (preferences, _) = storage::preferences(&conn).unwrap();
    assert_eq!(preferences.breaks, wavy_core::BreakPreferences::default());
    assert_eq!(preferences.water_alert, wavy_core::Alert::Notify);
    assert!(!preferences.break_sound);
}

#[test]
fn version_two_backup_restores_with_defaults_and_exports_schema_four() {
    let rig = lived_in();
    let mut file = export(&rig, "new.json");
    file["schemaVersion"] = json!(2);
    for field in ["breaks", "waterAlert", "breakSound", "weekend"] {
        file["preferences"].as_object_mut().unwrap().remove(field);
    }
    let other = Rig::empty(rig.clock.now());
    import(&other, &file).unwrap();
    let saved = export(&other, "again.json");
    assert_eq!(saved["schemaVersion"], 4);
    assert_eq!(saved["entries"], file["entries"]);
    assert_eq!(
        saved["preferences"]["breaks"],
        json!(wavy_core::BreakPreferences::default())
    );
    assert_eq!(saved["preferences"]["waterAlert"], "notify");
    assert_eq!(saved["preferences"]["breakSound"], false);
}

#[test]
fn version_three_checks_break_fields_and_round_trips_preferences() {
    let rig = lived_in();
    let mut preferences = rig.engine.settings().unwrap().preferences;
    preferences.breaks.eyes.alert = wavy_core::Alert::Quiet;
    preferences.breaks.eyes.every_min = 45;
    preferences.break_sound = true;
    preferences.water_alert = wavy_core::Alert::Off;
    rig.engine.save_preferences(preferences.clone()).unwrap();

    let file = export(&rig, "breaks.json");
    let other = Rig::empty(rig.clock.now());
    import(&other, &file).unwrap();
    assert_eq!(other.engine.settings().unwrap().preferences, preferences);
    for field in ["breaks", "waterAlert", "breakSound"] {
        let mut invalid = file.clone();
        invalid["preferences"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert_eq!(import(&other, &invalid), Err(ErrorCode::InvalidBackup));
    }
    let mut invalid = file.clone();
    invalid["preferences"]["breaks"]["eyes"]["everyMin"] = json!(21);
    assert_eq!(import(&other, &invalid), Err(ErrorCode::InvalidBackup));
    invalid["preferences"]["breaks"]["eyes"]["everyMin"] = json!(45);
    invalid["preferences"]["breaks"]["eyes"]["extra"] = json!(true);
    assert_eq!(import(&other, &invalid), Err(ErrorCode::InvalidBackup));
}

#[test]
fn an_export_can_be_restored_after_the_clock_was_moved_back() {
    let rig = Rig::ready("2026-12-31 07:00");
    rig.engine.save_goal(manual(9000)).unwrap();
    rig.jump("2026-12-30 07:00");
    assert_eq!(
        rig.engine.save_preferences(hours(7 * 60, 11 * 60)),
        Err(ErrorCode::UnsafeGoal),
        "the goal of the next day would not fit"
    );
    rig.engine.save_goal(manual(2000)).unwrap();
    rig.engine.save_preferences(hours(7 * 60, 11 * 60)).unwrap();
    rig.jump("2026-12-31 07:00");
    assert_eq!(rig.snapshot().goal_ml, Some(2000), "the last choice wins");
    let content = export(&rig, "own.json");
    import(&rig, &content).unwrap();
}

#[test]
fn a_schema_3_database_keeps_its_hours_every_day() {
    let dir = TempDir::new().unwrap();
    let (path, folder) = (dir.path().join("wavy.db"), dir.path().join("backups"));
    let old = storage::open(&path, &folder, &storage::MIGRATIONS[..3]).unwrap();
    old.execute_batch("UPDATE preferences SET wake_min = 480, sleep_min = 60, onboarded = 1")
        .unwrap();
    drop(old);

    let conn = storage::open(&path, &folder, storage::MIGRATIONS).unwrap();
    let version: u32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 5);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "backed up first");
    let (preferences, flags) = storage::preferences(&conn).unwrap();
    assert_eq!(preferences, hours(480, 60));
    assert!(flags.onboarded);
}

#[test]
fn backups_before_schema_4_keep_the_same_hours_every_day() {
    let rig = lived_in();
    let file = export(&rig, "new.json");
    for version in 1..=3 {
        for weekend in [None, Some(json!({"mode": "off"}))] {
            let mut old = file.clone();
            old["schemaVersion"] = json!(version);
            let preferences = old["preferences"].as_object_mut().unwrap();
            preferences.insert("checkUpdates".into(), json!(false));
            preferences.remove("weekend");
            preferences.extend(weekend.map(|value| ("weekend".to_owned(), value)));
            let other = Rig::empty(rig.clock.now());
            import(&other, &old).unwrap();
            let restored = other.engine.settings().unwrap().preferences;
            assert!(restored.check_updates);
            assert_eq!(restored.weekend, Weekend::Same);
        }
    }
}

#[test]
fn a_schema_4_backup_states_the_weekend_and_checks_it() {
    let rig = lived_in();
    let own = Weekend::Own {
        wake_min: 600,
        sleep_min: 60,
    };
    for weekend in [own, Weekend::Off] {
        let preferences = Preferences {
            check_updates: false,
            weekend,
            ..rig.engine.settings().unwrap().preferences
        };
        rig.engine.save_preferences(preferences.clone()).unwrap();
        let other = Rig::empty(rig.clock.now());
        import(&other, &export(&rig, "weekend.json")).unwrap();
        assert_eq!(other.engine.settings().unwrap().preferences, preferences);
    }
    let good = export(&rig, "good.json");
    let mut missing = good.clone();
    missing["preferences"]
        .as_object_mut()
        .unwrap()
        .remove("weekend");
    assert_eq!(import(&rig, &missing), Err(ErrorCode::InvalidBackup));
    let mut missing = good.clone();
    missing["preferences"]
        .as_object_mut()
        .unwrap()
        .remove("checkUpdates");
    assert_eq!(import(&rig, &missing), Err(ErrorCode::InvalidBackup));
    for weekend in [
        json!({"mode": "never"}),
        json!({"mode": "own", "wakeMin": 600}),
        json!({"mode": "own", "wakeMin": 600, "sleepMin": 660}),
        json!({"mode": "own", "wakeMin": 600, "sleepMin": 900, "extra": 1}),
        // 1800 ml in two hours is unsafe, even if weekdays are long.
        json!({"mode": "own", "wakeMin": 600, "sleepMin": 720}),
    ] {
        let mut bad = good.clone();
        bad["preferences"]["weekend"] = weekend;
        assert_eq!(import(&rig, &bad), Err(ErrorCode::InvalidBackup));
    }
}
