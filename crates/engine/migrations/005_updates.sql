ALTER TABLE preferences ADD COLUMN check_updates INTEGER NOT NULL DEFAULT 1;
CREATE TABLE updates (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    checked_ms INTEGER,
    available TEXT,
    notified TEXT
);
INSERT INTO updates (id) VALUES (1);
