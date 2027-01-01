use jiff::{Timestamp, ZonedDateTime};
use wavy_core::{hydration::*, i18n, schedule::*, statistics::*, tone::*, *};

fn adult() -> Profile {
    Profile {
        age: Some(35),
        sex: Some(Sex::Male),
        heat: Heat::Moderate,
        screening: Some(Screening::No),
        ..Profile::default()
    }
}

#[test]
fn documented_deductions_and_rounding() {
    let preferences = Preferences::default();
    for (sex, drinks, total, food, pure) in [
        (Sex::Male, 0, 2500, 500, 2000),
        (Sex::Male, 300, 2500, 500, 1700),
        (Sex::Female, 0, 2000, 400, 1600),
        (Sex::Female, 600, 2000, 400, 1000),
        (Sex::Female, 525, 2000, 400, 1100),
        (Sex::Female, 1575, 2000, 400, 50),
    ] {
        let mut profile = Profile {
            sex: Some(sex),
            ..adult()
        };
        let input = GoalInput::Efsa {
            food_ml: food,
            drinks_ml: drinks,
        };
        let estimate = evaluate(&profile, &preferences, None, Some(drinks));
        assert_eq!(
            (estimate.reason, estimate.status),
            (Reason::Ready, EvaluationStatus::Partial)
        );
        assert_eq!(
            (
                estimate.total_ml,
                estimate.food_ml,
                estimate.drinks_ml,
                estimate.pure_ml
            ),
            (Some(total), Some(food), Some(drinks), Some(pure))
        );
        let resolved = resolve_goal(&profile, &preferences, &input).unwrap();
        profile.weight_g = Some(90_000);
        profile.height_mm = Some(1800);
        assert_eq!(
            evaluate(&profile, &preferences, None, Some(drinks)).status,
            EvaluationStatus::Complete
        );
        assert_eq!(resolve_goal(&profile, &preferences, &input), Ok(resolved));
        assert_eq!(resolved.pure_ml, Some(pure));
    }
    for (food, drinks, reason) in [
        (500, None, Reason::MissingDrinks),
        (500, Some(2000), Reason::NothingLeft),
        (500, Some(2001), Reason::NothingLeft),
        (u32::MAX, Some(u32::MAX), Reason::NothingLeft),
    ] {
        let result = evaluate(&adult(), &preferences, Some(food), drinks);
        assert_eq!((result.reason, result.pure_ml), (reason, None));
        assert_eq!((result.total_ml, result.food_ml), (Some(2500), Some(food)));
    }
}

#[test]
fn missing_data_and_health_gate_goals_and_reminders() {
    let preferences = Preferences::default();
    for (profile, reason, mode_expected, reminders, manual_allowed) in [
        (
            Profile {
                age: None,
                ..adult()
            },
            Reason::MissingData,
            Mode::Active,
            true,
            true,
        ),
        (
            Profile {
                sex: None,
                ..adult()
            },
            Reason::MissingData,
            Mode::Active,
            true,
            true,
        ),
        (
            Profile {
                activity: Activity::Unknown,
                ..adult()
            },
            Reason::MissingData,
            Mode::Active,
            true,
            true,
        ),
        (
            Profile {
                activity: Activity::High,
                ..adult()
            },
            Reason::OutsideReference,
            Mode::Active,
            true,
            true,
        ),
        (
            Profile {
                heat: Heat::Hot,
                ..adult()
            },
            Reason::OutsideReference,
            Mode::Active,
            true,
            true,
        ),
        (
            Profile {
                heat: Heat::Unknown,
                ..adult()
            },
            Reason::MissingData,
            Mode::Active,
            true,
            true,
        ),
        (
            Profile {
                screening: None,
                ..adult()
            },
            Reason::NotAsked,
            Mode::Active,
            false,
            true,
        ),
        (
            Profile {
                age: Some(17),
                screening: Some(Screening::Unsure),
                ..adult()
            },
            Reason::Underage,
            Mode::Passive,
            false,
            false,
        ),
        (
            Profile {
                age: Some(17),
                screening: Some(Screening::Yes),
                ..adult()
            },
            Reason::Health,
            Mode::Passive,
            false,
            false,
        ),
        (
            Profile {
                screening: Some(Screening::Unsure),
                ..adult()
            },
            Reason::Unsure,
            Mode::Passive,
            false,
            false,
        ),
    ] {
        let profile = Profile {
            professional_ml: Some(1200),
            ..profile
        };
        let estimated = GoalInput::Efsa {
            food_ml: 500,
            drinks_ml: 0,
        };
        let evaluation = evaluate(&profile, &preferences, None, Some(0));
        assert_eq!((evaluation.reason, evaluation.pure_ml), (reason, None));
        assert_eq!(may_remind(&profile), reminders, "{reason:?}");
        assert_eq!(mode(&profile, Some(1200)), mode_expected, "{reason:?}");
        assert!(resolve_goal(&profile, &preferences, &estimated).is_err());
        assert_eq!(
            resolve_goal(&profile, &preferences, &GoalInput::Manual { pure_ml: 1200 })
                .map(|goal| goal.pure_ml),
            if manual_allowed {
                Ok(Some(1200))
            } else {
                Err(ErrorCode::HealthBlocked)
            }
        );
        assert_eq!(
            resolve_goal(&profile, &preferences, &GoalInput::Off),
            Ok(ResolvedGoal::default())
        );
    }
}

#[test]
fn safety_threshold_and_validation_boundaries() {
    let preferences = Preferences {
        wake_min: 22 * 60,
        sleep_min: 2 * 60,
        ..Preferences::default()
    };
    for (pure_ml, expected) in [
        (0, Err(ErrorCode::InvalidInput)),
        (2799, Ok(Some(2799))),
        (2800, Err(ErrorCode::UnsafeGoal)),
        (10_001, Err(ErrorCode::InvalidInput)),
    ] {
        assert_eq!(
            resolve_goal(&adult(), &preferences, &GoalInput::Manual { pure_ml })
                .map(|goal| goal.pure_ml),
            expected
        );
    }
    for (wake_min, sleep_min, snooze_min, initial_level, quick_ml, valid) in [
        (0, 119, 10, 1, 1, false),
        (0, 120, 15, 1, 1, true),
        (100, 1420, 20, 4, 5000, true),
        (100, 1421, 30, 4, 5000, false),
        (60, 60, 10, 1, 1, false),
        (1440, 120, 10, 1, 1, false),
        (0, 1440, 10, 1, 1, false),
        (0, 120, 11, 1, 1, false),
        (0, 120, 30, 5, 1, false),
        (0, 120, 30, 1, 5001, false),
    ] {
        assert_eq!(
            validate_preferences(&Preferences {
                wake_min,
                sleep_min,
                snooze_min,
                initial_level,
                quick_ml,
                ..preferences.clone()
            })
            .is_ok(),
            valid
        );
    }
    for (age, weight_g, height_mm, professional_ml, valid) in [
        (1, 20_000, 500, 1, true),
        (120, 400_000, 2600, 10_000, true),
        (0, 20_000, 500, 1, false),
        (121, 400_000, 2600, 10_000, false),
        (1, 19_999, 500, 1, false),
        (1, 20_000, 499, 1, false),
        (120, 400_000, 2600, 10_001, false),
    ] {
        assert_eq!(
            validate_profile(&Profile {
                age: Some(age),
                weight_g: Some(weight_g),
                height_mm: Some(height_mm),
                professional_ml: Some(professional_ml),
                ..adult()
            })
            .is_ok(),
            valid
        );
    }
}

#[test]
fn tone_counts_only_first_four_and_avoids_recent_messages() {
    let mut tone = Tone::start_of_day(3);
    for (action, level, ignored) in [
        ('i', 4, 1),
        ('i', 4, 2),
        ('i', 4, 3),
        ('i', 4, 4),
        ('l', 3, 4),
        ('i', 3, 4),
        ('d', 3, 0),
        ('l', 2, 0),
        ('l', 1, 0),
        ('l', 1, 0),
    ] {
        tone = match action {
            'i' => tone.after_ignored(),
            'l' => tone.after_live_entry(),
            _ => Tone::start_of_day(3),
        };
        assert_eq!(tone, Tone { level, ignored });
    }
    for level in 1..=4 {
        let mut recent = Vec::new();
        for seed in 0..20 {
            let picked = pick_notice(level, 0, &recent, seed);
            assert!(!picked.ends_with(".missed"));
            assert!(!recent.iter().any(|key| key == picked));
            recent.insert(0, picked.to_owned());
            recent.truncate(3);
        }
        assert!((0..20).any(|seed| pick_notice(level, 1, &[], seed).ends_with(".missed")));
    }
}

#[test]
fn widget_lines_follow_state_and_rotate_on_regular_logs() {
    let mut snapshot = Snapshot {
        day: "2026-12-30".parse().unwrap(),
        pure_ml: 250,
        other_ml: 0,
        goal_ml: Some(1600),
        mode: Mode::Active,
        hold: None,
        next_ms: None,
        paused: None,
        level: 3,
        ignored: 0,
        message_id: String::new(),
        open_notice_id: None,
        water_due_now: false,
        next_break: None,
        open_break: None,
        interval_min: None,
        quick_ml: 250,
        snooze_min: 10,
        break_sound: false,
        onboarded: true,
        available_update: None,
        locale: Locale::En,
        theme: Theme::System,
    };
    let initial = pick_widget_line(&snapshot);
    snapshot.pure_ml += snapshot.quick_ml;
    assert_ne!(initial, pick_widget_line(&snapshot));
    snapshot.message_id = initial.to_owned();
    assert_ne!(initial, pick_widget_line(&snapshot));
    for (mode, hold, ignored, pure_ml, state) in [
        (Mode::Active, None, 0, 0, "zero"),
        (Mode::Active, None, 1, 0, "ignored"),
        (Mode::Active, Some(Hold::GoalMet), 1, 1600, "goalMet"),
        (Mode::Active, Some(Hold::Paused), 1, 500, "paused"),
        (Mode::Active, Some(Hold::Asleep), 0, 500, "asleep"),
        (Mode::Active, Some(Hold::DayOff), 0, 500, "dayOff"),
        (Mode::Active, Some(Hold::TooFast), 0, 500, "tooFast"),
        (Mode::NoGoal, None, 1, 0, "noGoal"),
        (Mode::Passive, None, 1, 0, "passive"),
    ] {
        snapshot.mode = mode;
        snapshot.hold = hold;
        snapshot.ignored = ignored;
        snapshot.pure_ml = pure_ml;
        assert!(pick_widget_line(&snapshot).starts_with(&format!("widget.{state}.")));
    }
}

fn zoned(date: &str) -> ZonedDateTime {
    date.parse().unwrap()
}

#[test]
fn awake_boundaries_include_shift_workers() {
    for (wake_min, sleep_min, cases) in [
        (
            420,
            1380,
            [
                ("06:59", false),
                ("07:00", true),
                ("22:59", true),
                ("23:00", false),
            ],
        ),
        (
            1320,
            360,
            [
                ("05:59", true),
                ("06:00", false),
                ("21:59", false),
                ("22:00", true),
            ],
        ),
    ] {
        let preferences = Preferences {
            wake_min,
            sleep_min,
            ..Preferences::default()
        };
        for (time, awake) in cases {
            let now = zoned(&format!("2026-12-30T{time}:00+00:00[UTC]"));
            assert_eq!(is_awake(&now, &preferences), awake);
            let due = next_point(&now, &preferences, 2000, None).unwrap();
            assert!(due > now.timestamp());
            assert!(is_awake(
                &due.to_zoned_datetime(now.time_zone().clone()),
                &preferences
            ));
        }
    }
}

#[test]
fn daylight_changes_skip_gaps_and_first_fold_only() {
    for (start, expected, wake_min, sleep_min, goal) in [
        (
            "2026-03-08T01:30-05:00[America/New_York]",
            "2026-03-08T03:30-04:00[America/New_York]",
            0,
            240,
            1000,
        ),
        (
            "2026-11-01T00:30-04:00[America/New_York]",
            "2026-11-01T01:30-04:00[America/New_York]",
            0,
            240,
            1000,
        ),
        (
            "2026-11-01T01:30-04:00[America/New_York]",
            "2026-11-01T02:30-05:00[America/New_York]",
            0,
            240,
            1000,
        ),
        (
            "2026-11-01T01:00-05:00[America/New_York]",
            "2026-11-01T02:30-05:00[America/New_York]",
            0,
            240,
            1000,
        ),
        (
            "2026-09-05T23:30-04:00[America/Santiago]",
            "2026-09-06T01:30-03:00[America/Santiago]",
            1320,
            360,
            2000,
        ),
        (
            "2026-12-30T23:30+00:00[UTC]",
            "2026-12-31T00:30+00:00[UTC]",
            1320,
            360,
            2000,
        ),
    ] {
        let start = zoned(start);
        let expected = zoned(expected);
        let preferences = Preferences {
            wake_min,
            sleep_min,
            ..Preferences::default()
        };
        assert!(is_awake(&expected, &preferences));
        assert_eq!(
            next_point(&start, &preferences, goal, None),
            Some(expected.timestamp())
        );
    }
    let start = zoned("2026-09-05T23:30-04:00[America/Santiago]");
    let preferences = Preferences {
        wake_min: 0,
        sleep_min: 360,
        ..Preferences::default()
    };
    assert_eq!(
        next_wake(&start, &preferences),
        zoned("2026-09-06T01:00-03:00[America/Santiago]").timestamp()
    );
}

#[test]
fn interval_and_post_entry_grid() {
    let preferences = Preferences::default();
    for (goal, interval) in [(2000, 120), (1750, 138), (1250, 192), (10_000, 30)] {
        assert_eq!(interval_min(&preferences, goal), interval);
    }
    for (day, entry, earliest, expected) in [
        (30, "14:03", "2026-12-30T15:03Z", "2026-12-30T16:00Z"),
        (30, "17:10", "2026-12-30T18:10Z", "2026-12-30T20:00Z"),
        (30, "07:00", "2027-01-02T10:00Z", "2027-01-02T10:00Z"),
    ] {
        let now = zoned(&format!("2026-12-{day}T{entry}+00:00[UTC]"));
        assert_eq!(
            next_point(&now, &preferences, 2000, Some(earliest.parse().unwrap())),
            Some(expected.parse().unwrap())
        );
    }
    let local = zoned("2026-12-30T07:00-03:00[America/Sao_Paulo]");
    let utc = local.timestamp().to_zoned_datetime(jiff::tz::TimeZone::UTC);
    assert_eq!(
        next_point(&local, &preferences, 2000, None),
        Some("2026-12-30T11:00Z".parse().unwrap())
    );
    assert_eq!(
        next_point(&utc, &preferences, 2000, None),
        Some("2026-12-30T12:00Z".parse().unwrap())
    );
}

#[test]
fn cooldown_and_rolling_window() {
    let timestamp = |ms| Timestamp::from_millisecond(ms).unwrap();
    for (kind, minutes, allowed) in [
        (NoticeKind::Normal, vec![-9], false),
        (NoticeKind::Normal, vec![-10], true),
        (NoticeKind::Normal, vec![-59, -10], false),
        (NoticeKind::Normal, vec![-10, -60], true),
        (NoticeKind::Normal, vec![60], false),
        (NoticeKind::Normal, vec![61], true),
        (NoticeKind::Normal, vec![0, -61], false),
        (NoticeKind::Snooze, vec![-9], false),
        (NoticeKind::Snooze, vec![-59, -10], true),
        (NoticeKind::Snooze, vec![-59, -20, -10], true),
        (NoticeKind::Snooze, vec![-59, -9], false),
        (NoticeKind::Snooze, vec![30, -10], false),
    ] {
        let attempts: Vec<_> = minutes
            .iter()
            .map(|minute| timestamp(minute * 60_000))
            .collect();
        assert_eq!(
            may_attempt(timestamp(0), kind, &attempts),
            allowed,
            "{kind:?} {minutes:?}"
        );
    }
}

#[test]
fn ids_labels_and_goal_inputs() {
    assert!(valid_id("a-1B"));
    assert!(valid_id(&"a".repeat(64)));
    assert!(!valid_id(""));
    assert!(!valid_id(&"a".repeat(65)));
    assert!(!valid_id("a_b"));

    assert_eq!(clean_label(None), Ok(None));
    assert_eq!(clean_label(Some("   ".into())), Ok(None));
    assert_eq!(clean_label(Some(" tea ".into())), Ok(Some("tea".into())));
    assert_eq!(clean_label(Some("a".repeat(80))), Ok(Some("a".repeat(80))));
    assert_eq!(
        clean_label(Some("a".repeat(81))),
        Err(ErrorCode::InvalidInput)
    );
    assert_eq!(
        clean_label(Some("a\nb".into())),
        Err(ErrorCode::InvalidInput)
    );

    let base = Goal {
        id: "g".into(),
        effective_day: "2026-12-30".parse().unwrap(),
        method: Method::Off,
        pure_ml: None,
        total_ml: None,
        food_ml: None,
        drinks_ml: None,
        created_ms: 0,
    };
    assert_eq!(goal_input(&base), GoalInput::Off);
    assert_eq!(
        goal_input(&Goal {
            method: Method::Manual,
            pure_ml: Some(2000),
            ..base.clone()
        }),
        GoalInput::Manual { pure_ml: 2000 }
    );
    assert_eq!(
        goal_input(&Goal {
            method: Method::Efsa,
            pure_ml: Some(1800),
            total_ml: Some(2500),
            food_ml: Some(500),
            drinks_ml: Some(200),
            ..base
        }),
        GoalInput::Efsa {
            food_ml: 500,
            drinks_ml: 200,
        }
    );
}

#[test]
fn language_uses_first_system_preference_unless_overridden() {
    for (first, expected) in [
        ("pt-BR", Locale::PtBr),
        ("pt-PT", Locale::PtBr),
        ("PT_BR.UTF-8", Locale::PtBr),
        ("ptn", Locale::En),
        ("en", Locale::En),
        ("de", Locale::En),
        ("fr", Locale::En),
    ] {
        assert_eq!(
            i18n::resolve_locale(Language::System, &[first.into(), "pt".into()]),
            expected
        );
        assert_eq!(
            i18n::resolve_locale(Language::En, &[first.into()]),
            Locale::En
        );
        assert_eq!(
            i18n::resolve_locale(Language::PtBr, &[first.into()]),
            Locale::PtBr
        );
    }
    assert_eq!(i18n::resolve_locale(Language::System, &[]), Locale::En);
    assert_eq!(i18n::number(Locale::PtBr, 1_234_567), "1.234.567");
    assert_eq!(i18n::number(Locale::En, 1_234_567), "1,234,567");
}

#[test]
fn history_skips_goalless_days_and_uses_finished_days_for_average() {
    let mut day = "2026-12-25".parse::<jiff::civil::Date>().unwrap();
    let mut days = Vec::new();
    for (pure, other, goal) in [
        (0, 300, Some(200)),
        (300, 0, Some(200)),
        (0, 0, None),
        (200, 0, Some(200)),
        (1000, 0, Some(1200)),
    ] {
        days.push(day_stats(day, pure, other, goal));
        day = day.tomorrow().unwrap();
    }
    assert!(!days[0].met);
    assert!(!days[2].met);
    assert!(days[3].met);
    assert_eq!(streak(&days, &Preferences::default()), 2);
    assert_eq!(average_ml(&days), Some(130));
    days.push(day_stats(day, 0, 0, Some(1200)));
    assert_eq!(streak(&days, &Preferences::default()), 0);
    assert_eq!(average_ml(&days), Some(300));
    assert_eq!(average_ml(&days[..1]), None);
}

#[test]
fn repeated_hour_uses_first_wake_and_sleep_instants() {
    let now = zoned("2026-11-01T01:05-05:00[America/New_York]");
    for (wake_min, sleep_min, awake) in [(17 * 60 + 55, 115, false), (90, 1050, true)] {
        let preferences = Preferences {
            wake_min,
            sleep_min,
            ..Preferences::default()
        };
        assert_eq!(
            is_awake(&now, &preferences),
            awake,
            "wake minute {wake_min}"
        );
        let wake = next_wake(&now, &preferences);
        assert!(wake > now.timestamp());
        assert!(is_awake(
            &wake.to_zoned_datetime(now.time_zone().clone()),
            &preferences
        ));
        let due = next_point(&now, &preferences, 2000, None).unwrap();
        assert!(is_awake(
            &due.to_zoned_datetime(now.time_zone().clone()),
            &preferences
        ));
    }
}

#[test]
fn zero_rounded_estimate_cannot_be_saved() {
    let profile = Profile {
        sex: Some(Sex::Female),
        ..adult()
    };
    let preferences = Preferences::default();
    for drinks_ml in [1576, 1599] {
        let result = evaluate(&profile, &preferences, None, Some(drinks_ml));
        assert_eq!((result.reason, result.pure_ml), (Reason::NothingLeft, None));
        assert_eq!(
            resolve_goal(
                &profile,
                &preferences,
                &GoalInput::Efsa {
                    food_ml: 400,
                    drinks_ml
                }
            ),
            Err(ErrorCode::InvalidInput)
        );
    }
}

#[test]
fn efsa_rate_limit_uses_fractional_waking_hours() {
    let mut preferences = Preferences {
        wake_min: 0,
        sleep_min: 120,
        ..Preferences::default()
    };
    let input = GoalInput::Efsa {
        food_ml: 500,
        drinks_ml: 600,
    };
    assert_eq!(
        resolve_goal(&adult(), &preferences, &input),
        Err(ErrorCode::UnsafeGoal)
    );
    preferences.sleep_min += 1;
    assert_eq!(
        resolve_goal(&adult(), &preferences, &input)
            .unwrap()
            .pure_ml,
        Some(1400)
    );
}

#[test]
fn notice_excludes_only_the_three_most_recent_keys() {
    let recent = [
        "notice.2.2",
        "notice.2.3",
        "notice.2.4",
        "notice.2.5",
        "notice.2.6",
    ]
    .map(str::to_owned);
    assert_eq!(pick_notice(2, 0, &recent, 0), "notice.2.5");
}

#[test]
fn history_caps_average_and_counts_a_goal_met_today() {
    let first: jiff::civil::Date = "2026-12-01".parse().unwrap();
    let days: Vec<_> = std::iter::successors(Some(first), |day| day.tomorrow().ok())
        .take(9)
        .enumerate()
        .map(|(index, day)| {
            let pure = match index {
                0 => 0,
                8 => 2000,
                _ => 500,
            };
            day_stats(day, pure, 0, Some(500))
        })
        .collect();
    assert_eq!(average_ml(&days), Some(500));
    assert_eq!(streak(&days, &Preferences::default()), 8);
    assert_eq!(average_ml(&[]), None);
    assert_eq!(streak(&[], &Preferences::default()), 0);
}

#[test]
fn spring_gap_keeps_the_wall_grid_and_resolves_wake_and_sleep() {
    let preferences = Preferences {
        wake_min: 150,
        sleep_min: 390,
        ..Preferences::default()
    };
    let now = zoned("2026-03-08T01:50-05:00[America/New_York]");
    let wake = zoned("2026-03-08T03:00-04:00[America/New_York]");
    assert_eq!(next_wake(&now, &preferences), wake.timestamp());
    assert!(is_awake(&wake, &preferences));
    let due = zoned("2026-03-08T04:00-04:00[America/New_York]");
    let bound = wake
        .timestamp()
        .checked_add(jiff::SignedDuration::from_mins(60))
        .unwrap();
    assert_eq!(
        next_point(&now, &preferences, 1000, Some(bound)),
        Some(due.timestamp())
    );

    let preferences = Preferences {
        wake_min: 22 * 60,
        sleep_min: 150,
        ..preferences
    };
    assert!(is_awake(&now, &preferences));
    assert!(!is_awake(&wake, &preferences));
}

#[test]
fn midnight_fold_uses_the_first_bedtime_on_the_previous_shift() {
    let now = zoned("2026-04-04T23:05-04:00[America/Santiago]");
    let preferences = Preferences {
        wake_min: 17 * 60,
        sleep_min: 23 * 60 + 30,
        ..Preferences::default()
    };
    assert!(!is_awake(&now, &preferences));
    let due = next_point(&now, &preferences, 2000, None).unwrap();
    assert_eq!(
        due.to_zoned_datetime(now.time_zone().clone()).date(),
        now.date().tomorrow().unwrap()
    );
}

fn weekend(wake_min: u32, sleep_min: u32) -> Weekend {
    Weekend::Own {
        wake_min,
        sleep_min,
    }
}

fn utc(text: &str) -> ZonedDateTime {
    zoned(&format!("{text}+00:00[UTC]"))
}

/// 2027-01-01 is a Friday.
#[test]
fn a_window_belongs_to_the_day_it_starts_on() {
    let late = Preferences {
        wake_min: 20 * 60,
        sleep_min: 2 * 60,
        ..Preferences::default()
    };
    let off = Preferences {
        weekend: Weekend::Off,
        ..late.clone()
    };
    let own = Preferences {
        weekend: weekend(20 * 60, 2 * 60),
        ..Preferences::default()
    };
    // 22:00 to 14:00 on weekdays still runs on Saturday when its own hours start at 08:00.
    let overlapping = Preferences {
        wake_min: 22 * 60,
        sleep_min: 14 * 60,
        weekend: weekend(8 * 60, 23 * 60),
        ..Preferences::default()
    };
    for (preferences, time, awake, day_off, wake) in [
        (&off, "2027-01-01T19:59", false, false, "2027-01-01T20:00"),
        (&off, "2027-01-02T01:59", true, false, "2027-01-04T20:00"),
        (&off, "2027-01-02T02:00", false, true, "2027-01-04T20:00"),
        (&off, "2027-01-03T21:00", false, true, "2027-01-04T20:00"),
        (&off, "2027-01-04T00:00", false, false, "2027-01-04T20:00"),
        (&own, "2027-01-02T00:30", false, false, "2027-01-02T20:00"),
        (&own, "2027-01-04T01:59", true, false, "2027-01-04T07:00"),
        (&own, "2027-01-04T02:00", false, false, "2027-01-04T07:00"),
        (
            &overlapping,
            "2027-01-02T07:00",
            true,
            false,
            "2027-01-02T08:00",
        ),
        (
            &overlapping,
            "2027-01-02T14:00",
            true,
            false,
            "2027-01-03T08:00",
        ),
        (
            &overlapping,
            "2027-01-02T23:00",
            false,
            false,
            "2027-01-03T08:00",
        ),
    ] {
        let now = utc(time);
        assert_eq!(is_awake(&now, preferences), awake, "{time}");
        assert_eq!(is_day_off(&now, preferences), day_off, "{time}");
        assert_eq!(
            next_wake(&now, preferences),
            utc(wake).timestamp(),
            "{time}"
        );
    }
    // The evening before a silent weekend is already part of it.
    let usual = Preferences {
        weekend: Weekend::Off,
        ..Preferences::default()
    };
    assert!(!is_day_off(&utc("2027-01-01T06:59"), &usual));
    assert!(!is_day_off(&utc("2027-01-01T22:59"), &usual));
    assert!(is_day_off(&utc("2027-01-01T23:00"), &usual));
}

#[test]
fn points_and_intervals_follow_the_day_of_the_window() {
    let short = Preferences {
        weekend: weekend(10 * 60, 14 * 60),
        ..Preferences::default()
    };
    let off = Preferences {
        weekend: Weekend::Off,
        ..Preferences::default()
    };
    for (preferences, time, interval, next) in [
        (&short, "2027-01-01T21:00", 120, "2027-01-01T22:00"),
        (&short, "2027-01-01T23:30", 30, "2027-01-02T10:15"),
        (&short, "2027-01-02T10:15", 30, "2027-01-02T10:45"),
        (&short, "2027-01-03T14:00", 120, "2027-01-04T08:00"),
        (&off, "2027-01-01T22:00", 120, "2027-01-04T08:00"),
        (&off, "2027-01-03T12:00", 120, "2027-01-04T08:00"),
    ] {
        let now = utc(time);
        assert_eq!(interval_at(&now, preferences, 2000), interval, "{time}");
        assert_eq!(
            next_point(&now, preferences, 2000, None),
            Some(utc(next).timestamp()),
            "{time}"
        );
    }
}

/// Both clock changes in New York are on a Sunday.
#[test]
fn weekend_hours_cross_clock_changes() {
    let at = |text: &str| zoned(&format!("{text}[America/New_York]"));
    let with = |weekend| Preferences {
        weekend,
        ..Preferences::default()
    };
    // 02:30 does not exist on 2026-03-08, neither as a wake time nor as a bedtime.
    let wake_in_gap = with(weekend(150, 390));
    let first = at("2026-03-08T03:00-04:00");
    let before = at("2026-03-08T01:50-05:00");
    assert_eq!(next_wake(&before, &wake_in_gap), first.timestamp());
    assert!(is_awake(&first, &wake_in_gap));
    let sleep_in_gap = with(weekend(22 * 60, 150));
    assert!(is_awake(&before, &sleep_in_gap));
    assert!(!is_awake(&first, &sleep_in_gap));

    // 01:30 happens twice on 2026-11-01, and the first one counts.
    let repeated = with(weekend(90, 330));
    assert!(!is_awake(&at("2026-11-01T01:29-04:00"), &repeated));
    assert!(is_awake(&at("2026-11-01T01:05-05:00"), &repeated));

    let off = with(Weekend::Off);
    for (friday, monday) in [
        ("2026-03-06T23:30-05:00", "2026-03-09T07:00-04:00"),
        ("2026-10-30T23:30-04:00", "2026-11-02T07:00-05:00"),
    ] {
        assert_eq!(next_wake(&at(friday), &off), at(monday).timestamp());
    }
}

#[test]
fn a_goal_must_be_safe_on_both_kinds_of_day() {
    let check = |weekend, pure_ml| {
        let preferences = Preferences {
            weekend,
            ..Preferences::default()
        };
        resolve_goal(&adult(), &preferences, &GoalInput::Manual { pure_ml })
    };
    let four_hours = weekend(600, 840);
    assert!(check(four_hours, 2799).is_ok());
    assert_eq!(check(four_hours, 2800), Err(ErrorCode::UnsafeGoal));
    assert!(check(Weekend::Off, 2800).is_ok());
    assert_eq!(check(Weekend::Off, 9_999).err(), None);
    // Long weekends do not make a short weekday safe.
    let preferences = Preferences {
        wake_min: 600,
        sleep_min: 840,
        weekend: weekend(420, 1380),
        ..Preferences::default()
    };
    let input = GoalInput::Manual { pure_ml: 2800 };
    assert_eq!(
        resolve_goal(&adult(), &preferences, &input),
        Err(ErrorCode::UnsafeGoal)
    );
    for (wake_min, sleep_min, valid) in [
        (0, 119, false),
        (0, 120, true),
        (0, 1321, false),
        (60, 60, false),
        (0, 1440, false),
    ] {
        let preferences = Preferences {
            weekend: weekend(wake_min, sleep_min),
            ..Preferences::default()
        };
        assert_eq!(validate_preferences(&preferences).is_ok(), valid);
    }
}

#[test]
fn a_silent_day_never_breaks_a_streak_and_counts_when_met() {
    // Thursday to Saturday.
    let days = |friday, saturday, other| {
        [(31, 500, 0), (32, friday, 0), (33, saturday, other)].map(|(day, pure, other)| {
            let first: jiff::civil::Date = "2026-12-01".parse().unwrap();
            let day = first.saturating_add(jiff::Span::new().days(day - 1));
            day_stats(day, pure, other, Some(500))
        })
    };
    let off = Preferences {
        weekend: Weekend::Off,
        ..Preferences::default()
    };
    let sunday = day_stats("2027-01-03".parse().unwrap(), 0, 0, Some(500));
    for (friday, saturday, other, silent, usual) in [
        (500, 0, 0, 2, 0),
        (500, 250, 0, 2, 0),
        (500, 0, 250, 2, 0),
        (500, 500, 0, 3, 3),
        (0, 0, 0, 0, 0),
    ] {
        let mut days = days(friday, saturday, other).to_vec();
        days.push(sunday.clone());
        assert_eq!(streak(&days, &off), silent);
        assert_eq!(streak(&days, &Preferences::default()), usual);
    }
    // A silent today does not hide an unmet Friday.
    assert_eq!(streak(&days(0, 0, 0), &off), 0);
}
