use super::*;
use chrono::DateTime;

fn init(mut db: Connection) -> Connection {
    inventory::initialize(&db).unwrap();
    initialize(&db).unwrap();
    let stock = json!({"account":"가상","server":"하늘","character":"하나","locations":{
        "bag":{"complete":true,"items":[{"name":"실","qty":2},{"name":"단추","qty":3}]},
        "personal":{"complete":true,"items":[{"name":"실","qty":3}]},
        "shared":{"complete":true,"items":[{"name":"실","qty":4}]}
    }});
    inventory::sync_with_gold(&mut db, &stock, Some(900)).unwrap();
    for (acct, server, name) in [
        ("가상", "하늘", "둘"),
        ("가상", "별", "셋"),
        ("다른 계정", "하늘", "넷"),
    ] {
        inventory::sync(
            &mut db,
            &json!({"account":acct,"server":server,"character":name,"locations":{
            "bag":{"complete":true,"items":[]}}}),
        )
        .unwrap();
    }
    db
}
fn db() -> Connection {
    init(Connection::open_in_memory().unwrap())
}
fn trade() -> Value {
    json!({"kind":"trade","name":"천","qty":2,"npc":"직조공","period":"daily","limit":4,
      "inputs":[{"name":"실","qty":3},{"name":"단추","qty":1}]})
}
fn shop() -> Value {
    json!({"kind":"shop","name":"천","qty":2,"region":"마을","price":300,"period":"weekly","limit":6})
}

fn save_offer(db: &Connection, offer: Value) -> Value {
    save(db, &json!({"offer":offer,"character_id":1})).unwrap()
}
fn user(id: i64) -> Value {
    json!({"character_id":id})
}
fn record_for(id: i64, cid: i64, count: i64) -> Value {
    json!({"id":id,"character_id":cid,"count":count})
}
fn iso(s: &str) -> i64 {
    DateTime::parse_from_rfc3339(s).unwrap().timestamp()
}
fn simulate(db: &Connection, action: Action, msg: &Value, time: &str) -> Value {
    run(db, msg, action, Some(iso(time))).unwrap()
}

#[test]
fn bundle_costs_and_materials_are_independent_of_snapshot_mutation() {
    let db = db();
    save_offer(&db, trade());
    save_offer(&db, shop());
    let snapshot = inventory::inventory(&db, 1, None).unwrap();
    let lookup = |qty| {
        read(
            &db,
            &json!({"character_id":1,"needs":[{"name":"천","qty":qty}]}),
        )
        .unwrap()
    };
    let one = lookup(5);
    assert_eq!(one["stock_partial"], false);
    assert_eq!(one["gold"], 900);
    let rows = &one["offers"];
    assert_eq!(rows[0]["kind"], "shop");
    assert_eq!(rows[0]["cost"], 900);
    assert_eq!(rows[0]["affordable"], true);
    assert_eq!(rows[1]["kind"], "trade");
    assert_eq!(rows[1]["batches"], 3);
    assert_eq!(rows[1]["possible"], true);
    assert_eq!(
        rows[1]["materials"][0],
        json!({"name":"실","qty":3,"owned":9,"needed":9,"missing":0})
    );
    let more = lookup(7);
    assert_eq!(more["offers"][0]["possible"], false);
    assert_eq!(more["offers"][1]["possible"], false);
    assert_eq!(more["offers"][1]["materials"][0]["missing"], 3);
    record(&db, &record_for(1, 1, 2)).unwrap();
    record(&db, &record_for(2, 1, 4)).unwrap();
    for offer in lookup(5)["offers"].as_array().unwrap() {
        assert_eq!(offer["within_limit"], false);
        assert_eq!(offer["affordable"], true);
        assert_eq!(offer["remaining"], 2);
        assert_eq!(offer["possible"], false);
    }
    assert_eq!(inventory::inventory(&db, 1, None).unwrap(), snapshot);
    let partial = read(&db, &user(2)).unwrap();
    assert_eq!(partial["stock_partial"], true);
    assert!(partial["offers"][0]["possible"].is_null());
    assert!(partial["offers"][1]["affordable"].is_null());
    let guest = read(&db, &json!({})).unwrap();
    assert!(guest["offers"][1]["remaining"].is_null());
    assert!(record(&db, &json!({"id":1,"count":1})).is_err());
}

#[test]
fn resets_apply_at_korean_six_am_including_monday_and_custom_schedule() {
    let db = db();
    save_offer(&db, trade());
    save_offer(&db, shop());
    let sunday_before = "2027-01-03T05:59:59+09:00";
    for id in [1, 2] {
        simulate(&db, Action::Record, &record_for(id, 1, 2), sunday_before);
    }
    let before = simulate(&db, Action::Read, &user(1), sunday_before);
    assert_eq!(before["reset_hour"], 6);
    assert_eq!(before["reset_day"], 1);
    assert_eq!(before["offers"][0]["reset_at"], "2027-01-03T21:00:00Z");
    assert_eq!(before["offers"][1]["reset_at"], "2027-01-02T21:00:00Z");
    let sunday = simulate(&db, Action::Read, &user(1), "2027-01-03T06:00:00+09:00");
    assert_eq!(sunday["offers"][0]["remaining"], 4);
    assert_eq!(sunday["offers"][1]["remaining"], 4);
    let monday = "2027-01-04T06:00:00+09:00";
    let after = simulate(&db, Action::Read, &user(1), monday);
    assert_eq!(after["offers"][0]["remaining"], 6);
    assert!(after["offers"][0]["last_record"].is_null());
    let at = simulate(&db, Action::Record, &record_for(2, 1, 6), monday);
    assert_eq!(at["offers"][0]["remaining"], 0);
    assert_eq!(at["offers"][0]["reset_at"], "2027-01-10T21:00:00Z");
    assert!(run(&db, &record_for(2, 1, 1), Action::Record, Some(iso(monday))).is_err());
    let config = json!({"character_id":1,"reset_hour":7,"reset_day":2});
    let changed = simulate(&db, Action::Settings, &config, monday);
    assert_eq!(changed["offers"][0]["used"], 8);
    assert_eq!(changed["offers"][0]["remaining"], 0);
    assert_eq!(changed["offers"][0]["reset_at"], "2027-01-04T22:00:00Z");
    initialize(&db).unwrap();
    let later = simulate(&db, Action::Read, &user(1), "2027-01-05T07:00:00+09:00");
    assert_eq!(later["offers"][0]["used"], 0);
    assert_eq!(later["reset_hour"], 7);
    assert!(settings(&db, &json!({"reset_hour":24,"reset_day":0})).is_err());
}

#[test]
fn limit_scope_can_change_without_replacing_history_or_allowing_cross_character_undo() {
    let db = db();
    save_offer(&db, trade());
    let first = record(&db, &record_for(1, 1, 2)).unwrap();
    let undo = first["offers"][0]["last_record"]["id"].clone();
    assert_eq!(read(&db, &user(2)).unwrap()["offers"][0]["used"], 0);
    let mut offer = first["offers"][0].clone();
    offer["scope"] = "server".into();
    save_offer(&db, offer.clone());
    assert_eq!(read(&db, &user(2)).unwrap()["offers"][0]["used"], 2);
    assert!(read(&db, &user(2)).unwrap()["offers"][0]["last_record"].is_null());
    for user_id in [3, 4] {
        assert_eq!(read(&db, &user(user_id)).unwrap()["offers"][0]["used"], 0);
    }
    assert!(record(&db, &record_for(1, 2, 3)).is_err());
    let second = record(&db, &record_for(1, 2, 2)).unwrap();
    assert_eq!(second["offers"][0]["remaining"], 0);
    assert!(record(&db, &json!({"id":1,"character_id":2,"undo_id":undo})).is_err());
    let revert = json!({"id":1,"character_id":1,"undo_id":undo});
    assert_eq!(record(&db, &revert).unwrap()["offers"][0]["remaining"], 2);
    assert!(record(&db, &revert).is_err());
    offer["scope"] = "character".into();
    assert_eq!(save_offer(&db, offer)["offers"][0]["used"], 0);
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM merchant_usage", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[test]
fn unlimited_undo_is_ordered_and_same_key_reactivation_preserves_log() {
    let db = db();
    let raw =
        json!({"kind":"shop","name":"가방","qty":1,"npc":"상인","price":30,"period":"unlimited"});
    save_offer(&db, raw.clone());
    let a = record(&db, &record_for(1, 1, 3)).unwrap();
    let old = a["offers"][0]["last_record"]["id"].clone();
    let b = record(&db, &record_for(1, 1, 2)).unwrap();
    let new = b["offers"][0]["last_record"]["id"].clone();
    assert!(record(&db, &json!({"id":1,"character_id":1,"undo_id":old})).is_err());
    assert_eq!(
        record(&db, &json!({"id":1,"character_id":1,"undo_id":new})).unwrap()["offers"][0]["used"],
        3
    );
    assert_eq!(remove(&db, &json!({"id":1})).unwrap()["offers"], json!([]));
    assert!(record(&db, &record_for(1, 1, 1)).is_err());
    let restored = save_offer(&db, raw);
    let item = &restored["offers"][0];
    assert_eq!(item["id"], 1);
    assert_eq!(item["used"], 3);
    assert!(item["remaining"].is_null() && item["reset_at"].is_null());
}

#[test]
fn preview_handles_tsv_csv_multiple_ingredients_reimport_and_rollback() {
    let db = db();
    let tsv="\u{feff}획득 아이템\t획득량\t요구 아이템\t요구량\tNPC\t지역\t제한 주기\t최대 횟수\t구분\t제한 범위\r\n천\t2\t실\t3\t직조공\t마을\t일일\t5\t\t서버\r\n천\t2\t단추\t1\t직조공\t마을\t일일\t5\t\t서버";
    let request = |text: &str, apply| {
        import(
            &db,
            &json!({"kind":"trade","text":text,"apply":apply,"character_id":1}),
        )
    };
    let preview = request(tsv, false).unwrap();
    assert_eq!(preview["offers"][0]["inputs"], trade()["inputs"]);
    assert!(preview["offers"][0]["id"].is_null());
    assert_eq!(read(&db, &json!({})).unwrap()["offers"], json!([]));
    request(tsv, true).unwrap();
    assert_eq!(request(tsv, false).unwrap()["offers"], json!([]));
    record(&db, &record_for(1, 1, 3)).unwrap();
    let edits = tsv.replace("일일\t5", "일일\t8");
    let changed = request(&edits, true).unwrap();
    assert_eq!(changed["offers"][0]["remaining"], 5);
    for bad in [
        tsv.replace("단추", "실"),
        tsv.replace("단추\t1", "단추\t-1"),
        tsv.replacen("일일", "주간", 1),
        format!("{tsv}\n재료\t\""),
    ] {
        assert!(request(&bad, true).is_err());
    }
    assert_eq!(read(&db, &user(1)).unwrap()["offers"][0]["limit"], 8);
    let csv = "아이템명,골드,NPC,제한 주기\n사과,\"1,200\",\"과일, 채소\",무제한";
    let shop = import(
        &db,
        &json!({"kind":"shop","text":csv,"apply":true,"character_id":1}),
    )
    .unwrap();
    assert_eq!(shop["offers"][0]["qty"], 1);
    assert_eq!(shop["offers"][0]["cost"], 1200);
    assert_eq!(shop["offers"][0]["npc"], "과일, 채소");
    assert_eq!(shop["offers"][0]["possible"], false);
}

#[test]
fn invalid_data_and_unsafe_products_cannot_modify_existing_offers() {
    let db = db();
    save_offer(&db, shop());
    for (key, val) in [
        ("region", json!(" ")),
        ("price", json!(-2)),
        ("limit", json!(null)),
        ("qty", json!(0)),
        ("period", json!("unlimited")),
        ("scope", json!("other")),
        ("inputs", trade()["inputs"].clone()),
    ] {
        let mut item = shop();
        item["id"] = 1.into();
        item[key] = val;
        assert!(save(&db, &json!({"offer":item})).is_err(), "{key}");
    }
    assert!(save(&db, &json!({"offer":shop()})).is_err());
    let mut item = shop();
    item["id"] = 1.into();
    item["price"] = 1_000_000_000.into();
    let req = json!({"offer":item,"needs":[{"name":"천","qty":500_000_000}]});
    assert!(save(&db, &req).is_err());
    assert_eq!(read(&db, &json!({})).unwrap()["offers"][0]["price"], 300);
    for bad in [
        record_for(1, 1, 0),
        record_for(1, 1, -1),
        record_for(4, 1, 1),
        record_for(1, 6, 1),
    ] {
        assert!(record(&db, &bad).is_err());
    }
}

#[test]
fn two_simultaneous_server_records_cannot_both_claim_the_last_unit() {
    use std::sync::{Arc, Barrier};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("offer.db");
    let db = init(Connection::open(&path).unwrap());
    let mut offer = trade();
    offer["scope"] = "server".into();
    offer["limit"] = 1.into();
    save_offer(&db, offer);
    let gate = Arc::new(Barrier::new(2));
    let workers: Vec<_> = (1..=2)
        .map(|cid| {
            let path = path.clone();
            let gate = gate.clone();
            std::thread::spawn(move || {
                let conn = Connection::open(path).unwrap();
                gate.wait();
                run(
                    &conn,
                    &record_for(1, cid, 1),
                    Action::Record,
                    Some(iso("2027-01-04T12:00:00Z")),
                )
            })
        })
        .collect();
    let results: Vec<_> = workers.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert!(results
        .iter()
        .any(|r| r.as_ref().is_err_and(|e| e.contains("남은 횟수"))));
}
