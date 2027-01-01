CREATE TABLE IF NOT EXISTS profiles (
    id INTEGER PRIMARY KEY,
    account_alias TEXT NOT NULL,
    server_key TEXT NOT NULL,
    UNIQUE (account_alias, server_key)
);

CREATE TABLE IF NOT EXISTS characters (
    id INTEGER PRIMARY KEY,
    profile_id INTEGER NOT NULL REFERENCES profiles(id),
    character_key TEXT NOT NULL,
    display_name TEXT NOT NULL,
    UNIQUE (profile_id, character_key),
    UNIQUE (profile_id, id)
);

CREATE TABLE IF NOT EXISTS locations (
    id INTEGER PRIMARY KEY,
    profile_id INTEGER NOT NULL REFERENCES profiles(id),
    character_id INTEGER,
    kind TEXT NOT NULL CHECK (kind IN ('bag', 'personal', 'shared')),
    CHECK ((kind = 'shared') = (character_id IS NULL)),
    FOREIGN KEY (profile_id, character_id) REFERENCES characters(profile_id, id),
    UNIQUE (character_id, kind)
);
-- NULL values are distinct in a SQLite UNIQUE constraint.
CREATE UNIQUE INDEX IF NOT EXISTS one_shared_location ON locations(profile_id)
    WHERE kind = 'shared';

CREATE TABLE IF NOT EXISTS items (
    id INTEGER PRIMARY KEY,
    external_key TEXT,
    name TEXT NOT NULL,
    variant TEXT NOT NULL DEFAULT ''
);
CREATE UNIQUE INDEX IF NOT EXISTS items_by_external_id ON items(external_key, variant)
    WHERE external_key IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS items_by_local_name ON items(name, variant)
    WHERE external_key IS NULL;

CREATE TABLE IF NOT EXISTS sync_runs (
    id INTEGER PRIMARY KEY,
    character_id INTEGER NOT NULL REFERENCES characters(id),
    request_id TEXT UNIQUE,
    payload_hash TEXT,
    source TEXT NOT NULL CHECK (source IN ('mcp', 'manual', 'csv')),
    captured_at TEXT NOT NULL,
    started_at TEXT NOT NULL,
    finished_at TEXT,
    status TEXT NOT NULL CHECK (status IN ('ok', 'partial', 'failed'))
);
CREATE INDEX IF NOT EXISTS runs_by_character ON sync_runs(character_id, captured_at, id);

CREATE TABLE IF NOT EXISTS snapshots (
    id INTEGER PRIMARY KEY,
    run_id INTEGER NOT NULL REFERENCES sync_runs(id),
    location_id INTEGER NOT NULL REFERENCES locations(id),
    source TEXT NOT NULL,
    captured_at TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('ok', 'failed')),
    error TEXT,
    UNIQUE (run_id, location_id)
);
CREATE INDEX IF NOT EXISTS snapshots_by_location ON snapshots(location_id, captured_at, run_id);

CREATE TABLE IF NOT EXISTS stock_lines (
    snapshot_id INTEGER NOT NULL REFERENCES snapshots(id),
    item_id INTEGER NOT NULL REFERENCES items(id),
    qty INTEGER NOT NULL CHECK (typeof(qty) = 'integer' AND qty >= 0),
    PRIMARY KEY (snapshot_id, item_id)
);
