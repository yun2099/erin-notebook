-- An absent row means no observation, not a balance of zero. Ownership and
-- observation time come from the same sync run as the inventory snapshot.
CREATE TABLE IF NOT EXISTS gold_snapshots (
    run_id INTEGER PRIMARY KEY REFERENCES sync_runs(id) ON DELETE CASCADE,
    amount INTEGER NOT NULL CHECK (typeof(amount) = 'integer' AND amount >= 0)
);
