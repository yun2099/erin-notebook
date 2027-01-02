-- Test only. Frozen v0.5.0 tables omitted from fresh databases.
CREATE TABLE recipe_edits (
    topic TEXT NOT NULL CHECK(topic IN ('craft','alter')),
    display_name TEXT NOT NULL,
    variant TEXT NOT NULL,
    patch_json TEXT NOT NULL CHECK(json_valid(patch_json)),
    PRIMARY KEY(topic, display_name, variant)
) WITHOUT ROWID;

CREATE TABLE merchant_offers (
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
CREATE TABLE merchant_usage (
    id INTEGER PRIMARY KEY,
    character_id INTEGER NOT NULL REFERENCES characters(id),
    offer_id INTEGER NOT NULL REFERENCES merchant_offers(id),
    recorded_at INTEGER NOT NULL,
    units INTEGER NOT NULL CHECK(units>0),
    offer_json TEXT NOT NULL CHECK(json_valid(offer_json))
);
CREATE INDEX merchant_by_character ON merchant_usage(character_id,offer_id,recorded_at);
CREATE TABLE merchant_cancellations (
    usage_id INTEGER PRIMARY KEY REFERENCES merchant_usage(id),
    cancelled_at INTEGER NOT NULL
);
CREATE TABLE merchant_reset (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    reset_day INTEGER NOT NULL CHECK(reset_day BETWEEN 1 AND 7),
    reset_hour INTEGER NOT NULL CHECK(reset_hour BETWEEN 0 AND 23)
);
INSERT OR IGNORE INTO merchant_reset(singleton,reset_day,reset_hour) VALUES(1,1,6);

CREATE TABLE activities (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    condition TEXT NOT NULL DEFAULT '',
    UNIQUE(name, condition)
);

CREATE TABLE official_rates (
    id INTEGER PRIMARY KEY,
    activity_id INTEGER NOT NULL REFERENCES activities(id),
    item_id INTEGER NOT NULL REFERENCES items(id),
    percent REAL NOT NULL CHECK(percent BETWEEN 0 AND 100),
    source TEXT NOT NULL DEFAULT '',
    effective_date TEXT,
    recorded_at TEXT NOT NULL
);
CREATE INDEX rates_by_activity ON official_rates(activity_id,item_id,id);

-- An interval can be reused for distinct items or after cancellation. Check
-- uniqueness among active rows while holding an IMMEDIATE transaction.
CREATE TABLE observations (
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
CREATE INDEX observations_by_interval
    ON observations(character_id,activity_id,before_run,after_run) WHERE before_run IS NOT NULL;
CREATE INDEX recent_observations ON observations(character_id,id);

CREATE TABLE observation_items (
    observation_id INTEGER NOT NULL REFERENCES observations(id),
    item_id INTEGER NOT NULL REFERENCES items(id),
    quantity INTEGER NOT NULL CHECK(typeof(quantity)='integer' AND quantity BETWEEN 0 AND 1000000000000),
    successes INTEGER CHECK(successes IS NULL OR
        (typeof(successes)='integer' AND successes BETWEEN 0 AND quantity AND (quantity=0 OR successes>0))),
    raw_change INTEGER,
    PRIMARY KEY(observation_id,item_id)
);

CREATE TABLE observation_cancellations (
    observation_id INTEGER PRIMARY KEY REFERENCES observations(id),
    cancelled_at TEXT NOT NULL
);

-- One old edit conflicts with the official yield, another only exists locally.
INSERT INTO recipe_edits VALUES
    ('craft', '가상 판자', 'null', '{"yield_qty":99}'),
    ('craft', '수동 품목', 'null', '{"yield_qty":1,"inputs":[{"name":"가상 원목","qty":1}]}');
INSERT INTO merchant_offers VALUES
    (1,'shop','가상 원목','상인','마을','',1,'[]',30,'weekly',3,'character',1);
INSERT INTO merchant_usage VALUES (1,1,1,1700000000,2,'{"name":"가상 원목","price":30}');
INSERT INTO merchant_cancellations VALUES (1,1700000030);
UPDATE merchant_reset SET reset_day=3, reset_hour=5;
INSERT INTO activities VALUES (1,'벌목','연습');
INSERT INTO official_rates VALUES (1,1,1,7.5,'예시',NULL,'2025-01-01T00:00:00Z');
INSERT INTO observations VALUES (1,1,1,3,NULL,NULL,'기록','2025-02-01T00:00:00Z');
INSERT INTO observation_items VALUES (1,1,2,1,NULL);
INSERT INTO observation_cancellations VALUES (1,'2025-02-02T00:00:00Z');
