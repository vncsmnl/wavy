use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{fs, path::Path};
use wavy_core::*;

fn fixture<T: Serialize>(
    fixtures: &mut Vec<(&'static str, &'static str, Value)>,
    name: &'static str,
    ty: &'static str,
    value: T,
) {
    fixtures.push((name, ty, serde_json::to_value(value).unwrap()));
}

fn read_input<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}

#[test]
fn typescript_fixtures_match() {
    let day = "2026-12-30".parse().unwrap();
    let preferences = Preferences::default();
    let profile = Profile {
        age: Some(35),
        sex: Some(Sex::Female),
        weight_g: Some(60_000),
        height_mm: Some(1650),
        screening: Some(Screening::No),
        heat: Heat::Moderate,
        ..Profile::default()
    };
    let evaluation = hydration::evaluate(&profile, &preferences, None, Some(300));
    let paused = Paused { until_ms: None };
    let snapshot = Snapshot {
        day,
        pure_ml: 250,
        other_ml: 150,
        goal_ml: evaluation.pure_ml,
        mode: Mode::Active,
        hold: Some(Hold::Paused),
        next_ms: None,
        paused: Some(paused),
        level: 3,
        ignored: 1,
        message_id: "widget.paused.1".into(),
        open_notice_id: None,
        water_due_now: false,
        next_break: None,
        open_break: None,
        interval_min: evaluation.interval_min,
        quick_ml: 250,
        snooze_min: 10,
        break_sound: false,
        onboarded: true,
        available_update: None,
        locale: Locale::En,
        theme: Theme::System,
    };
    let entry = Entry {
        id: "sample-entry".into(),
        kind: Kind::Other,
        label: Some("Tea".into()),
        ml: 150,
        occurred_ms: 1798632000000,
        zone: "America/Sao_Paulo".into(),
        day,
    };
    let goal = Goal {
        id: "sample-goal".into(),
        effective_day: day,
        method: Method::Efsa,
        pure_ml: evaluation.pure_ml,
        total_ml: evaluation.total_ml,
        food_ml: evaluation.food_ml,
        drinks_ml: evaluation.drinks_ml,
        created_ms: entry.occurred_ms,
    };
    let settings = Settings {
        profile: profile.clone(),
        preferences: preferences.clone(),
        goal: Some(goal.clone()),
        evaluation: evaluation.clone(),
    };
    let stats = statistics::day_stats(day, 250, 150, goal.pure_ml);
    let notice = Notice {
        id: "sample-notice".into(),
        kind: NoticeKind::Normal,
        attempted_ms: entry.occurred_ms,
        level: 3,
        message_id: "notice.3.2".into(),
        status: NoticeStatus::Accepted,
        response: Some(NoticeResponse::Ignored),
        resolved_ms: Some(entry.occurred_ms + 600_000),
    };
    let history = History {
        days: vec![stats.clone()],
        entries: vec![entry.clone()],
        notices: vec![notice.clone()],
        streak: 0,
        average_ml: None,
    };
    let preview = ImportPreview {
        token: "sample-import".into(),
        schema_version: 1,
        entries: 1,
    };
    let errors = [
        ErrorCode::InvalidInput,
        ErrorCode::NotFound,
        ErrorCode::HealthBlocked,
        ErrorCode::UnsafeGoal,
        ErrorCode::PermissionDenied,
        ErrorCode::Unsupported,
        ErrorCode::Storage,
        ErrorCode::InvalidBackup,
        ErrorCode::ExportTooLarge,
        ErrorCode::NewerSchema,
        ErrorCode::Cancelled,
        ErrorCode::Internal,
    ];
    let new_entry =
        json!({"id":"sample-entry","kind":"water","ml":250,"label":null,"occurredMs":null});
    let edit = json!({"id":"sample-entry","kind":"other","ml":200,"label":"Tea","occurredMs":1798632000000_i64});
    assert_eq!(
        read_input::<NewEntry>(&new_entry),
        NewEntry {
            id: "sample-entry".into(),
            kind: Kind::Water,
            ml: 250,
            label: None,
            occurred_ms: None,
        }
    );
    assert_eq!(
        read_input::<EntryEdit>(&edit),
        EntryEdit {
            id: "sample-entry".into(),
            kind: Kind::Other,
            ml: 200,
            label: Some("Tea".into()),
            occurred_ms: entry.occurred_ms,
        }
    );
    let profile_json = json!({"age":35,"sex":"f","weightG":60000,"heightMm":1650,"activity":"moderate","heat":"moderate","screening":"no","professionalMl":null});
    let preferences_json = json!({"wakeMin":420,"sleepMin":1380,"checkUpdates":true,"weekend":{"mode":"same"},"quickMl":250,"snoozeMin":10,"initialLevel":3,"sound":true,"language":"system","theme":"system","waterAlert":"notify","breakSound":false,"breaks":{"eyes":{"alert":"off","everyMin":30},"posture":{"alert":"off","everyMin":45},"move":{"alert":"off","everyMin":60}}});
    assert_eq!(read_input::<Profile>(&profile_json), profile);
    assert_eq!(read_input::<Preferences>(&preferences_json), preferences);
    let goal_inputs = [
        (json!({"method":"off"}), GoalInput::Off),
        (
            json!({"method":"manual","pureMl":1500}),
            GoalInput::Manual { pure_ml: 1500 },
        ),
        (
            json!({"method":"efsa2010-v1","foodMl":400,"drinksMl":300}),
            GoalInput::Efsa {
                food_ml: 400,
                drinks_ml: 300,
            },
        ),
    ];
    for (json, expected) in &goal_inputs {
        assert_eq!(read_input::<GoalInput>(json), *expected);
    }
    let mut fixtures = Vec::new();
    fixture(&mut fixtures, "snapshot", "Snapshot", snapshot);
    fixture(
        &mut fixtures,
        "paused",
        "NonNullable<Snapshot[\"paused\"]>",
        paused,
    );
    fixture(
        &mut fixtures,
        "nextBreak",
        "NonNullable<Snapshot[\"nextBreak\"]>",
        NextBreak {
            kind: BreakKind::Eyes,
            at_ms: 1_798_636_200_000,
        },
    );
    fixture(
        &mut fixtures,
        "openBreak",
        "NonNullable<Snapshot[\"openBreak\"]>",
        OpenBreak {
            id: "break:00000000-0000-4000-8000-000000000001".into(),
            kind: BreakKind::Move,
            message_id: "break.moveEyes.sharp.1".into(),
            can_snooze: true,
        },
    );
    fixture(
        &mut fixtures,
        "breakKinds",
        "Commands[\"test_break\"][0][\"kind\"][]",
        BreakKind::PRIORITY,
    );
    fixture(
        &mut fixtures,
        "breakResponses",
        "Commands[\"answer_break\"][0][\"response\"][]",
        [BreakResponse::Done, BreakResponse::Snoozed],
    );
    fixture(
        &mut fixtures,
        "alertModes",
        "Preferences[\"waterAlert\"][]",
        Alert::ALL,
    );
    fixture(&mut fixtures, "breakIntervals", "number[]", BREAK_INTERVALS);
    fixture(&mut fixtures, "entry", "Entry", entry);
    fixture(&mut fixtures, "profile", "Profile", profile);
    fixture(&mut fixtures, "preferences", "Preferences", preferences);
    let weekends = [
        Weekend::Same,
        Weekend::Own {
            wake_min: 540,
            sleep_min: 60,
        },
        Weekend::Off,
    ];
    let weekends_json =
        json!([{"mode":"same"},{"mode":"own","wakeMin":540,"sleepMin":60},{"mode":"off"}]);
    assert_eq!(read_input::<[Weekend; 3]>(&weekends_json), weekends);
    fixture(&mut fixtures, "weekends", "Weekend[]", weekends);
    fixture(&mut fixtures, "evaluation", "Evaluation", evaluation);
    fixture(&mut fixtures, "goal", "Goal", goal);
    fixture(&mut fixtures, "settings", "Settings", settings);
    fixture(&mut fixtures, "dayStats", "DayStats", stats);
    fixture(&mut fixtures, "notice", "Notice", notice);
    fixture(&mut fixtures, "history", "History", history);
    fixture(&mut fixtures, "importPreview", "ImportPreview", preview);
    fixture(&mut fixtures, "newEntry", "NewEntry", new_entry);
    fixture(&mut fixtures, "entryEdit", "EntryEdit", edit);
    fixture(
        &mut fixtures,
        "goalInputs",
        "GoalInput[]",
        goal_inputs.map(|(json, _)| json),
    );
    fixture(&mut fixtures, "errors", "ErrorCode[]", errors);
    fixture(&mut fixtures, "kinds", "Kind[]", Kind::ALL);
    fixture(&mut fixtures, "modes", "Mode[]", Mode::ALL);
    fixture(&mut fixtures, "holds", "Hold[]", Hold::ALL);
    fixture(&mut fixtures, "locales", "Locale[]", Locale::ALL);
    fixture(&mut fixtures, "pauseOptions", "PauseFor[]", PauseFor::ALL);
    fixture(&mut fixtures, "reasons", "Reason[]", Reason::ALL);
    fixture(&mut fixtures, "methods", "Method[]", Method::ALL);
    fixture(
        &mut fixtures,
        "sexes",
        "NonNullable<Profile[\"sex\"]>[]",
        Sex::ALL,
    );
    fixture(
        &mut fixtures,
        "activities",
        "Profile[\"activity\"][]",
        Activity::ALL,
    );
    fixture(&mut fixtures, "heats", "Profile[\"heat\"][]", Heat::ALL);
    fixture(
        &mut fixtures,
        "screeningAnswers",
        "NonNullable<Profile[\"screening\"]>[]",
        Screening::ALL,
    );
    fixture(
        &mut fixtures,
        "languages",
        "Preferences[\"language\"][]",
        Language::ALL,
    );
    fixture(
        &mut fixtures,
        "themes",
        "Preferences[\"theme\"][]",
        Theme::ALL,
    );
    fixture(
        &mut fixtures,
        "evaluationStatuses",
        "Evaluation[\"status\"][]",
        EvaluationStatus::ALL,
    );
    fixture(
        &mut fixtures,
        "noticeKinds",
        "Notice[\"kind\"][]",
        NoticeKind::ALL,
    );
    fixture(
        &mut fixtures,
        "noticeStatuses",
        "Notice[\"status\"][]",
        NoticeStatus::ALL,
    );
    fixture(
        &mut fixtures,
        "noticeResponses",
        "NonNullable<Notice[\"response\"]>[]",
        NoticeResponse::ALL,
    );

    let mut source = String::from(concat!(
        "// Generated by crates/core/tests/contract.rs.\n",
        "import type { Commands, DayStats, Entry, EntryEdit, ErrorCode, Evaluation, Goal, GoalInput, History, Hold, ImportPreview, Kind, Locale, Method, Mode, NewEntry, Notice, PauseFor, Preferences, Profile, Reason, Settings, Snapshot, Weekend } from \"./contract\";\n"
    ));
    for (name, ty, value) in fixtures {
        let json = serde_json::to_string_pretty(&value).unwrap();
        source.push_str(&format!("\nexport const {name} = {json} satisfies {ty};\n"));
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/shared/fixtures.ts");
    if std::env::var("WAVY_UPDATE_FIXTURES").as_deref() == Ok("1") {
        fs::write(&path, &source).unwrap();
    }
    assert!(
        fs::read_to_string(path).is_ok_and(|stored| stored.replace("\r\n", "\n") == source),
        "fixtures.ts differs. Run cargo test -p wavy-core with WAVY_UPDATE_FIXTURES=1."
    );
}
