ALTER TABLE preferences ADD COLUMN breaks TEXT;
ALTER TABLE preferences ADD COLUMN water_alert TEXT NOT NULL DEFAULT 'notify'
    CHECK (water_alert IN ('off', 'quiet', 'notify'));
ALTER TABLE preferences ADD COLUMN break_sound INTEGER NOT NULL DEFAULT 0
    CHECK (break_sound IN (0, 1));
