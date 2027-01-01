-- The 0.1 CHECK constraint cannot be extended with ALTER COLUMN. Keep
-- every primary key used by snapshots and any other referencing tables.
CREATE TABLE sync_runs_v2 (
    id INTEGER PRIMARY KEY,
    character_id INTEGER NOT NULL REFERENCES characters(id),
    request_id TEXT UNIQUE,
    payload_hash TEXT,
    source TEXT NOT NULL CHECK (source IN ('mcp', 'manual', 'csv', 'cli')),
    captured_at TEXT NOT NULL,
    started_at TEXT NOT NULL,
    finished_at TEXT,
    status TEXT NOT NULL CHECK (status IN ('ok', 'partial', 'failed'))
);
INSERT INTO sync_runs_v2(id,character_id,request_id,payload_hash,source,captured_at,started_at,finished_at,status)
    SELECT id,character_id,request_id,payload_hash,source,captured_at,started_at,finished_at,status
    FROM sync_runs;
DROP TABLE sync_runs;
ALTER TABLE sync_runs_v2 RENAME TO sync_runs;
CREATE INDEX runs_by_character ON sync_runs(character_id, captured_at, id);
