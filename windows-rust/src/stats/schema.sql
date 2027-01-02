CREATE TABLE IF NOT EXISTS activities (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    condition TEXT NOT NULL DEFAULT '',
    UNIQUE(name, condition)
);

CREATE TABLE IF NOT EXISTS official_rates (
    id INTEGER PRIMARY KEY,
    activity_id INTEGER NOT NULL REFERENCES activities(id),
    item_id INTEGER NOT NULL REFERENCES items(id),
    percent REAL NOT NULL CHECK(percent BETWEEN 0 AND 100),
    source TEXT NOT NULL DEFAULT '',
    effective_date TEXT,
    recorded_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS rates_by_activity ON official_rates(activity_id,item_id,id);

-- An interval can be reused for distinct items or after cancellation. Check
-- uniqueness among active rows while holding an IMMEDIATE transaction.
CREATE TABLE IF NOT EXISTS observations (
    id INTEGER PRIMARY KEY,
    character_id INTEGER NOT NULL REFERENCES characters(id),
    activity_id INTEGER NOT NULL REFERENCES activities(id),
    attempts INTEGER NOT NULL CHECK(typeof(attempts)='integer' AND attempts BETWEEN 1 AND 1000000000),
    before_run INTEGER REFERENCES sync_runs(id),
    after_run INTEGER REFERENCES sync_runs(id),
    note TEXT NOT NULL DEFAULT '',
    recorded_at TEXT NOT NULL,
    CHECK((before_run IS NULL) = (after_run IS NULL)),
    CHECK(before_run <> after_run)
);
CREATE INDEX IF NOT EXISTS observations_by_interval
    ON observations(character_id,activity_id,before_run,after_run) WHERE before_run IS NOT NULL;
CREATE INDEX IF NOT EXISTS recent_observations ON observations(character_id,id);

CREATE TABLE IF NOT EXISTS observation_items (
    observation_id INTEGER NOT NULL REFERENCES observations(id),
    item_id INTEGER NOT NULL REFERENCES items(id),
    quantity INTEGER NOT NULL CHECK(typeof(quantity)='integer' AND quantity BETWEEN 0 AND 1000000000000),
    successes INTEGER CHECK(successes IS NULL OR
        (typeof(successes)='integer' AND successes BETWEEN 0 AND quantity AND (quantity=0 OR successes>0))),
    raw_change INTEGER,
    PRIMARY KEY(observation_id,item_id)
);

CREATE TABLE IF NOT EXISTS observation_cancellations (
    observation_id INTEGER PRIMARY KEY REFERENCES observations(id),
    cancelled_at TEXT NOT NULL
);
