CREATE TABLE IF NOT EXISTS merchant_offers (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL CHECK(kind IN ('trade','shop')),
    name TEXT NOT NULL,
    npc TEXT NOT NULL,
    region TEXT NOT NULL,
    variant TEXT NOT NULL,
    qty INTEGER NOT NULL CHECK(qty>0),
    inputs_json TEXT NOT NULL CHECK(json_valid(inputs_json) AND json_type(inputs_json)='array'),
    price INTEGER,
    period TEXT NOT NULL CHECK(period IN ('daily','weekly','unlimited')),
    max_count INTEGER,
    scope TEXT NOT NULL CHECK(scope IN ('character','server')),
    active INTEGER NOT NULL DEFAULT 1 CHECK(active IN (0,1)),
    CHECK((kind='trade' AND price IS NULL AND json_array_length(inputs_json)>0)
       OR (kind='shop' AND price IS NOT NULL AND price>0 AND json_array_length(inputs_json)=0)),
    CHECK((period='unlimited' AND max_count IS NULL)
       OR (period!='unlimited' AND max_count IS NOT NULL AND max_count>0)),
    UNIQUE(kind,name,npc,region,variant)
);

-- Preserve the terms and actor at the time each exchange was completed.
CREATE TABLE IF NOT EXISTS merchant_usage (
    id INTEGER PRIMARY KEY,
    character_id INTEGER NOT NULL REFERENCES characters(id),
    offer_id INTEGER NOT NULL REFERENCES merchant_offers(id),
    recorded_at INTEGER NOT NULL,
    units INTEGER NOT NULL CHECK(units>0),
    offer_json TEXT NOT NULL CHECK(json_valid(offer_json))
);
CREATE INDEX IF NOT EXISTS merchant_by_character ON merchant_usage(character_id,offer_id,recorded_at);
CREATE TABLE IF NOT EXISTS merchant_cancellations (
    usage_id INTEGER PRIMARY KEY REFERENCES merchant_usage(id),
    cancelled_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS merchant_reset (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    reset_day INTEGER NOT NULL CHECK(reset_day BETWEEN 1 AND 7),
    reset_hour INTEGER NOT NULL CHECK(reset_hour BETWEEN 0 AND 23)
);
INSERT OR IGNORE INTO merchant_reset(singleton,reset_day,reset_hour) VALUES(1,1,6);
