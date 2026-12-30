CREATE TABLE profile (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    age INTEGER CHECK (age BETWEEN 1 AND 120),
    sex TEXT CHECK (sex IN ('m', 'f')),
    weight_g INTEGER CHECK (weight_g > 0),
    height_mm INTEGER CHECK (height_mm > 0),
    activity TEXT NOT NULL DEFAULT 'moderate' CHECK (activity IN ('low', 'moderate', 'high', 'unknown')),
    heat TEXT NOT NULL DEFAULT 'unknown' CHECK (heat IN ('moderate', 'hot', 'cold', 'unknown')),
    screening TEXT CHECK (screening IN ('yes', 'no', 'unsure')),
    professional_ml INTEGER CHECK (professional_ml > 0),
    reviewed_ms INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE preferences (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    wake_min INTEGER NOT NULL DEFAULT 420 CHECK (wake_min BETWEEN 0 AND 1439),
    sleep_min INTEGER NOT NULL DEFAULT 1380 CHECK (sleep_min BETWEEN 0 AND 1439),
    quick_ml INTEGER NOT NULL DEFAULT 250 CHECK (quick_ml > 0),
    snooze_min INTEGER NOT NULL DEFAULT 10 CHECK (snooze_min BETWEEN 10 AND 30),
    initial_level INTEGER NOT NULL DEFAULT 3 CHECK (initial_level BETWEEN 1 AND 4),
    sound INTEGER NOT NULL DEFAULT 1 CHECK (sound IN (0, 1)),
    language TEXT NOT NULL DEFAULT 'system' CHECK (language IN ('system', 'pt-BR', 'en')),
    paused_until_ms INTEGER,
    paused_forever INTEGER NOT NULL DEFAULT 0 CHECK (paused_forever IN (0, 1)),
    onboarded INTEGER NOT NULL DEFAULT 0 CHECK (onboarded IN (0, 1)),
    CHECK (wake_min <> sleep_min)
) STRICT;

CREATE TABLE goal (
    id TEXT PRIMARY KEY NOT NULL,
    effective_day TEXT NOT NULL,
    method TEXT NOT NULL CHECK (method IN ('manual', 'efsa2010-v1', 'off')),
    pure_ml INTEGER CHECK (pure_ml > 0),
    total_ml INTEGER CHECK (total_ml >= 0),
    food_ml INTEGER CHECK (food_ml >= 0),
    drinks_ml INTEGER CHECK (drinks_ml >= 0),
    created_ms INTEGER NOT NULL,
    CHECK ((method = 'off') = (pure_ml IS NULL)),
    CHECK (method <> 'efsa2010-v1'
        OR (total_ml IS NOT NULL AND food_ml IS NOT NULL AND drinks_ml IS NOT NULL))
) STRICT;
CREATE INDEX goal_effective ON goal (effective_day, created_ms);

CREATE TABLE entry (
    id TEXT PRIMARY KEY NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('water', 'other')),
    label TEXT,
    ml INTEGER NOT NULL CHECK (ml > 0),
    occurred_ms INTEGER NOT NULL,
    zone TEXT NOT NULL,
    offset_min INTEGER NOT NULL,
    day TEXT NOT NULL,
    live INTEGER NOT NULL CHECK (live IN (0, 1)),
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
) STRICT;
CREATE INDEX entry_day ON entry (day);
CREATE INDEX entry_occurred ON entry (occurred_ms);

CREATE TABLE notice (
    id TEXT PRIMARY KEY NOT NULL,
    slot TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('normal', 'snooze', 'test')),
    goal_id TEXT REFERENCES goal (id),
    day TEXT NOT NULL,
    level INTEGER NOT NULL CHECK (level BETWEEN 1 AND 4),
    message_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('reserved', 'accepted', 'failed', 'unknown')),
    response TEXT CHECK (response IN ('logged', 'snoozed', 'ignored', 'cancelled')),
    attempted_ms INTEGER NOT NULL,
    deadline_ms INTEGER,
    resolved_ms INTEGER
) STRICT;
CREATE INDEX notice_day ON notice (day);
CREATE INDEX notice_attempted ON notice (attempted_ms);
-- Every pass looks for an open reminder. There is at most one, so this index stays tiny.
CREATE INDEX notice_open ON notice (attempted_ms)
    WHERE kind <> 'test' AND response IS NULL AND status IN ('reserved', 'accepted');

CREATE TABLE schedule (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    due_ms INTEGER,
    due_kind TEXT NOT NULL DEFAULT 'normal' CHECK (due_kind IN ('normal', 'snooze')),
    day TEXT NOT NULL DEFAULT '1970-01-01',
    level INTEGER NOT NULL DEFAULT 3 CHECK (level BETWEEN 1 AND 4),
    ignored INTEGER NOT NULL DEFAULT 0 CHECK (ignored BETWEEN 0 AND 4)
) STRICT;

INSERT INTO profile (id) VALUES (1);
INSERT INTO preferences (id) VALUES (1);
-- The placeholder day makes the first operation start a fresh day.
INSERT INTO schedule (id) VALUES (1);
