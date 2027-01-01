use super::*;

fn db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    db
}

fn data(places: Value) -> Value {
    json!({"account":"계정","server":"서버","character":"주인공","locations":places})
}

fn bag(amount: i64) -> Value {
    data(json!({"bag":{"complete":true,"items":[{"name":"철광석","qty":amount}]}}))
}

fn current(db: &Connection) -> Value {
    inventory(db, 1, None).unwrap()
}

#[test]
fn invalid_input_never_writes() {
    let mut db = db();
    let mut cases = vec![
        json!({}),
        data(json!({})),
        data(json!({"other":{"complete":false}})),
        data(json!({"bag":{"complete":"true","items":[]}})),
        data(json!({"bag":{"complete":true}})),
        data(json!({"bag":{"complete":true,"items":null}})),
        data(json!({"bag":{"complete":true,"items":[],"error":"실패"}})),
        data(json!({"bag":{"complete":true,"items":[],"nextCursor":"next"}})),
        data(json!({"bag":{"complete":true,"items":[[null,"철광석",1,""]]}})),
        bag(-1),
        bag(MAX_QTY + 1),
    ];
    for qty in [json!("1"), json!(1.25), json!(true), Value::Null] {
        let mut p = bag(1);
        p["locations"]["bag"]["items"][0]["qty"] = qty;
        cases.push(p);
    }
    for (field, value) in [
        ("account", " "),
        ("character", "이\n름"),
        ("unknown", "extra"),
        ("source", "auto"),
        ("captured_at", "2027-01-01T09:00:00"),
    ] {
        let mut p = bag(1);
        p[field] = json!(value);
        cases.push(p);
    }
    for value in cases {
        assert!(validate(&value).is_err(), "{value}");
        assert!(sync(&mut db, &value).is_err(), "{value}");
    }
    assert_eq!(characters(&db).unwrap(), json!([]));
}

#[test]
fn python_hash_and_date_compatibility() {
    // Golden digests from Python's mabi.inventory.sync, with all defaults applied.
    for (at, expected) in [
        (
            Value::Null,
            "fa0a1c0c71bc69d9b47277184f5b723554c938b12312de08caf0f14c2ea577a3",
        ),
        (
            json!("2027-03-01T15:30:10.25+09:00"),
            "a1a14e09d1158ec9534edf89cc5ae493dd9eec76b0bfd635f59dc7999385ff4b",
        ),
        (
            json!("2027-03-01T15:30:10.000+00:00"),
            "e512a538df26e287978617eaf57e2ae3be356e4ba88a5d06293ec9ad1f1190ce",
        ),
    ] {
        let mut p = bag(2);
        p["request_id"] = json!("test-1");
        p["captured_at"] = at;
        assert_eq!(
            Payload::parse(&p).unwrap().digest().unwrap().as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn idempotency_is_atomic_across_retries() {
    let mut db = db();
    let mut p = bag(7);
    p["request_id"] = json!("하나");
    let first = sync(&mut db, &p).unwrap();
    p["source"] = json!("mcp");
    p["character"] = json!(" 주인공 ");
    assert_eq!(sync(&mut db, &p).unwrap(), first);
    p["character"] = json!("다른 캐릭터");
    assert!(sync(&mut db, &p).unwrap_err().contains("request_id"));
    assert_eq!(
        characters(&db).unwrap(),
        json!([
            {"account":"계정","server":"서버","character":"주인공","id":1}
        ])
    );
    assert_eq!(history(&db, 1).unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn partial_failure_stale_snapshots_and_explicit_empty() {
    let mut db = db();
    let mut p = bag(5);
    p["captured_at"] = json!("2027-01-01T12:00:00.4+09:00");
    sync(&mut db, &p).unwrap();
    let mut failed = data(json!({
        "bag":{"complete":false,"items":[{"name":"철광석","qty":2}],"error":"조회 중단"},
        "personal":{"complete":true,"items":[]}
    }));
    failed["captured_at"] = json!("2027-01-01T03:00:01Z");
    assert_eq!(sync(&mut db, &failed).unwrap()["status"], "partial");
    let mut late = bag(1);
    late["captured_at"] = json!("2027-01-01T03:00:00Z");
    sync(&mut db, &late).unwrap();
    let stock = current(&db);
    assert_eq!(
        stock["locations"]["bag"],
        json!({
            "status":"failed","error":"조회 중단","run_id":1,"source":"mcp",
            "captured_at":"2027-01-01T03:00:00.400000+00:00"
        })
    );
    let row = &stock["rows"][0];
    assert_eq!(row["bag"], 5);
    assert_eq!(row["personal"], 0);
    assert!(row["shared"].is_null() && row["total"].is_null());
    assert_eq!(row["subtotal"], 5);
    let history = history(&db, 1).unwrap();
    assert_eq!(history[0]["run_id"], 2);
    assert_eq!(history[2]["run_id"], 3);
    assert_eq!(inventory(&db, 1, Some(3)).unwrap()["rows"][0]["bag"], 1);

    let mut clear = data(json!({"bag":{"complete":true,"items":[]}}));
    clear["captured_at"] = json!("2027-01-01T03:00:02Z");
    sync(&mut db, &clear).unwrap();
    assert_eq!(current(&db)["rows"], json!([]));
    assert_eq!(inventory(&db, 1, Some(2)).unwrap()["rows"][0]["bag"], 5);
}

#[test]
fn failed_first_read_is_not_an_empty_success() {
    let mut db = db();
    let p = data(json!({"shared":{"complete":false}}));
    assert_eq!(sync(&mut db, &p).unwrap()["status"], "failed");
    let info = &current(&db)["locations"];
    assert_eq!(info["bag"]["status"], "missing");
    assert_eq!(info["shared"]["status"], "failed");
    assert!(info["shared"]["run_id"].is_null());
}

#[test]
fn transfers_do_not_double_count_profile_shared_stock() {
    let mut db = db();
    let mut a = bag(2);
    a["locations"]["personal"] = json!({"complete":true,"items":[]});
    a["locations"]["shared"] = json!({"complete":true,"items":[{"name":"철광석","qty":10}]});
    sync(&mut db, &a).unwrap();
    let mut b = bag(4);
    b["character"] = json!("다른 캐릭터");
    b["locations"]["personal"] = json!({"complete":true,"items":[]});
    sync(&mut db, &b).unwrap();
    assert_eq!(current(&db)["rows"][0]["total"], 12);
    assert_eq!(inventory(&db, 2, None).unwrap()["rows"][0]["total"], 14);
    a["locations"]["bag"]["items"] = json!([{"name":"철광석","qty":2},{"name":"철광석","qty":3}]);
    a["locations"]["shared"]["items"][0]["qty"] = json!(7);
    sync(&mut db, &a).unwrap();
    assert_eq!(current(&db)["rows"][0]["total"], 12);
    assert_eq!(inventory(&db, 2, None).unwrap()["rows"][0]["total"], 11);
    assert_eq!(inventory(&db, 2, Some(2)).unwrap()["rows"][0]["shared"], 10);
    assert!(inventory(&db, 1, Some(2)).is_err());
    let total: i64 = db
        .query_row(
            "SELECT SUM(qty) FROM stock_lines WHERE snapshot_id IN
         (SELECT MAX(id) FROM snapshots GROUP BY location_id)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(total, 16);
    for label in ["account", "server"] {
        let mut other = bag(1);
        other[label] = json!("다름");
        let id = sync(&mut db, &other).unwrap()["character_id"]
            .as_i64()
            .unwrap();
        assert!(inventory(&db, id, None).unwrap()["rows"][0]["shared"].is_null());
    }
}

#[test]
fn different_item_ids_and_variants_never_merge() {
    let mut db = db();
    let mut p = bag(1);
    p["locations"]["bag"]["items"] = json!([
        {"name":"철광석","qty":1},
        {"name":"철광석","qty":1,"external_id":"ore"},
        {"name":"철광석","qty":1,"external_id":"ore","variant":"고급"},
        {"name":"철광석","qty":1,"external_id":"other"}
    ]);
    sync(&mut db, &p).unwrap();
    initialize(&db).unwrap();
    assert_eq!(current(&db)["rows"].as_array().unwrap().len(), 4);
    let mut conflict = bag(8);
    conflict["locations"]["personal"] = json!({
        "complete":true, "items":[{"name":"양털","qty":2,"external_id":"ore"}]
    });
    let mut overflow = bag(MAX_QTY);
    overflow["locations"]["bag"]["items"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"철광석","qty":1}));
    for invalid in [conflict, overflow] {
        assert!(sync(&mut db, &invalid).is_err());
        assert_eq!(history(&db, 1).unwrap().as_array().unwrap().len(), 1);
        assert_eq!(current(&db)["rows"].as_array().unwrap().len(), 4);
    }
}

#[test]
fn simultaneous_retries_are_saved_once_after_reopening() {
    use std::{sync::Barrier, thread, time::Duration};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("시험 재고.sqlite3");
    let db = Connection::open(&path).unwrap();
    initialize(&db).unwrap();
    // Simulate a Python DB containing features outside the inventory MVP.
    db.execute_batch(
        "CREATE TABLE recipes(id INTEGER PRIMARY KEY); INSERT INTO recipes VALUES (9);",
    )
    .unwrap();
    drop(db);

    let first = Connection::open(&path).unwrap();
    let second = Connection::open(&path).unwrap();
    let gate = Barrier::new(2);
    let mut p = bag(9);
    p["request_id"] = json!("재시도");
    let submit = |mut db: Connection| {
        gate.wait();
        db.busy_timeout(Duration::from_secs(5)).unwrap();
        db.pragma_update(None, "foreign_keys", true).unwrap();
        sync(&mut db, &p).unwrap()
    };
    thread::scope(|scope| {
        let writer = scope.spawn(|| submit(first));
        let retry = submit(second);
        assert_eq!(writer.join().unwrap(), retry);
    });

    let reopened = Connection::open(path).unwrap();
    initialize(&reopened).unwrap();
    assert_eq!(history(&reopened, 1).unwrap().as_array().unwrap().len(), 1);
    assert_eq!(current(&reopened)["rows"][0]["bag"], 9);
    assert_eq!(
        reopened
            .query_row("SELECT id FROM recipes", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        9
    );
    assert!(!reopened
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .exists([])
        .unwrap());
}

#[test]
fn upgrades_v1_without_losing_snapshot_links_or_request_ids() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(SCHEMA).unwrap();
    let mut old = bag(11);
    old["request_id"] = json!("original");
    let saved = sync(&mut db, &old).unwrap();
    initialize(&db).unwrap();
    assert_eq!(
        1,
        db.query_row("PRAGMA foreign_keys", [], |r| r.get::<_, i64>(0))
            .unwrap()
    );
    assert_eq!(sync(&mut db, &old).unwrap(), saved);
    let mut fresh = bag(22);
    fresh["source"] = json!("cli");
    sync(&mut db, &fresh).unwrap();
    initialize(&db).unwrap();
    assert_eq!(inventory(&db, 1, Some(1)).unwrap()["rows"][0]["bag"], 11);
    assert_eq!(inventory(&db, 1, None).unwrap()["rows"][0]["bag"], 22);
    assert_eq!(history(&db, 1).unwrap()[0]["source"], "cli");
    assert!(!db
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .exists([])
        .unwrap());
}

fn cli_at(second: u8, qty: i64) -> Value {
    let mut p = bag(qty);
    p["source"] = json!("cli");
    p["captured_at"] = json!(format!("2027-01-01T09:00:{second:02}+09:00"));
    p
}

#[test]
fn gold_migration_preserves_pre_gold_cli_runs_and_retries() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(SCHEMA).unwrap();
    db.execute_batch(CLI_SCHEMA).unwrap();
    let mut old = cli_at(1, 4);
    old["request_id"] = json!("pre-gold");
    let before = sync(&mut db, &old).unwrap();
    initialize(&db).unwrap();
    let stock = current(&db);
    assert_eq!(stock.get("gold"), Some(&Value::Null));
    assert_eq!(stock.get("gold_at"), Some(&Value::Null));
    assert_eq!(stock["rows"][0]["bag"], 4);
    assert_eq!(sync(&mut db, &old).unwrap(), before);

    sync_with_gold(&mut db, &cli_at(2, 5), Some(1000)).unwrap();
    initialize(&db).unwrap();
    assert_eq!(current(&db)["gold"], 1000);
    assert!(inventory(&db, 1, Some(1)).unwrap()["gold"].is_null());
    assert!(!db
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .exists([])
        .unwrap());
}

#[test]
fn gold_is_atomic_and_part_of_the_request_identity() {
    let mut db = db();
    let mut p = cli_at(1, 3);
    p["request_id"] = json!("gold-1");
    let result = sync_with_gold(&mut db, &p, Some(22)).unwrap();
    assert_eq!(sync_with_gold(&mut db, &p, Some(22)).unwrap(), result);
    assert!(sync_with_gold(&mut db, &p, Some(23))
        .unwrap_err()
        .contains("request_id"));
    assert!(sync(&mut db, &p).is_err());
    assert!(sync_with_gold(&mut db, &cli_at(2, 6), Some(-1)).is_err());

    // Duplicate stacks overflow after the sync run and gold have been inserted.
    let mut invalid = cli_at(3, MAX_QTY);
    invalid["locations"]["bag"]["items"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"철광석","qty":1}));
    assert!(sync_with_gold(&mut db, &invalid, Some(555)).is_err());
    assert_eq!(history(&db, 1).unwrap().as_array().unwrap().len(), 1);
    assert_eq!(
        db.query_row("SELECT count(*) FROM gold_snapshots", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(current(&db)["gold"], 22);
    assert_eq!(current(&db)["rows"][0]["bag"], 3);
}

#[test]
fn gold_is_never_shared_and_uses_historical_observation_times() {
    let mut db = db();
    let mut a = cli_at(3, 8);
    a["locations"]["shared"] = json!({"complete":true,"items":[{"name":"철광석","qty":10}]});
    sync_with_gold(&mut db, &a, Some(123)).unwrap();
    let mut b = cli_at(4, 1);
    b["character"] = json!("다른 캐릭터");
    sync(&mut db, &b).unwrap();
    let other = inventory(&db, 2, None).unwrap();
    assert_eq!(other["rows"][0]["shared"], 10);
    assert!(other["gold"].is_null());
    sync_with_gold(&mut db, &b, Some(999)).unwrap();
    assert_eq!(inventory(&db, 2, None).unwrap()["gold"], 999);

    let mut manual = cli_at(5, 7);
    manual["source"] = json!("manual");
    sync(&mut db, &manual).unwrap();
    let mut failure = cli_at(6, 5);
    failure["locations"]["bag"]["complete"] = json!(false);
    sync_with_gold(&mut db, &failure, Some(66)).unwrap();
    sync_with_gold(&mut db, &cli_at(2, 4), Some(55)).unwrap();
    let state = current(&db);
    assert_eq!(state["gold"], 123);
    assert_eq!(state["gold_at"], "2027-01-01T00:00:03.000000+00:00");
    assert_eq!(state["rows"][0]["bag"], 7);

    sync_with_gold(&mut db, &cli_at(7, 3), Some(0)).unwrap();
    assert_eq!(current(&db)["gold"], 0);
    assert_eq!(current(&db)["gold_at"], "2027-01-01T00:00:07.000000+00:00");
    assert_eq!(inventory(&db, 1, Some(4)).unwrap()["gold"], 123);
    assert_eq!(inventory(&db, 1, Some(6)).unwrap()["gold"], 55);
}
