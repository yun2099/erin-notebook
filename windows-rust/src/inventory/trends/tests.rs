use super::*;
use crate::inventory::{initialize, inventory, sync_with_gold};

fn db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    db
}
fn at(day: i64) -> String {
    let date = Utc::now().date_naive() - TimeDelta::days(day);
    utc(date.and_hms_opt(0, 0, 0).unwrap().and_utc())
}
fn place(n: i64) -> Value {
    json!({"complete":true,"items":[{"name":"가상 원목","qty":n}]})
}
fn store(db: &mut Connection, actor: &str, day: i64, places: Value, gold: Option<i64>) {
    sync_with_gold(
        db,
        &json!({"account":"가상","server":"연습","character":actor,
        "captured_at":at(day),"locations":places}),
        gold,
    )
    .unwrap();
}

#[test]
fn cutoff_carries_each_location_and_keeps_failed_reads_out() {
    let mut db = db();
    store(
        &mut db,
        "가",
        15,
        json!({"personal":place(3),"bag":place(8)}),
        Some(100),
    );
    store(
        &mut db,
        "가",
        4,
        json!({"shared":place(4),"personal":{"complete":false}}),
        Some(101),
    );
    store(
        &mut db,
        "가",
        3,
        json!({"bag":{"complete":false}}),
        Some(900),
    );
    store(
        &mut db,
        "가",
        1,
        json!({"bag":place(0),"shared":{"complete":false}}),
        None,
    );
    let result = read(&db, 1, Some(7), Some("가상 원목"), None).unwrap();
    let item = &result["item"];
    assert_eq!(
        item["points"],
        json!([
            {"run_id":2,"captured_at":at(4),"bag":8,"personal":3,"shared":4,"total":15,"subtotal":15},
            {"run_id":4,"captured_at":at(1),"bag":0,"personal":3,"shared":4,"total":7,"subtotal":7}
        ])
    );
    for (k, v) in [
        ("count", 2),
        ("min", 7),
        ("max", 15),
        ("latest", 7),
        ("net_change", -8),
    ] {
        assert_eq!(item[k], v);
    }
    assert_eq!(result["gold"]["count"], 1);
    assert_eq!(result["gold"]["latest"], 101);
    assert!(result["gold"]["net_change"].is_null());
    let all = read(&db, 1, None, Some("가상 원목"), None).unwrap();
    assert_eq!(all["item"]["points"][0]["subtotal"], 11);
    assert!(all["item"]["points"][0]["total"].is_null());
    assert!(all["item"]["points"][0]["shared"].is_null());
}

#[test]
fn shared_changes_across_characters_but_gold_and_private_items_do_not() {
    let mut db = db();
    store(
        &mut db,
        "가",
        12,
        json!({"bag":place(5),"personal":place(2),"shared":place(6)}),
        Some(75),
    );
    store(
        &mut db,
        "나",
        7,
        json!({"bag":{"complete":true,"items":[{"name":"가상 도구","qty":4}]},"shared":place(12)}),
        Some(400),
    );
    store(&mut db, "가", 1, json!({"bag":place(3)}), Some(70));
    let result = read(&db, 1, None, Some("가상 원목"), None).unwrap();
    assert_eq!(result["items"], json!(["가상 원목"]));
    assert_eq!(result["item"]["count"], 3);
    assert_eq!(result["item"]["points"][1]["total"], 19);
    assert_eq!(result["item"]["latest"], 17);
    assert_eq!(result["gold"]["count"], 2);
    assert_eq!(result["gold"]["min"], 70);
    assert_eq!(result["gold"]["max"], 75);
    assert_eq!(result["gold"]["net_change"], -5);
    assert!(read(&db, 1, None, Some("가상 도구"), None).is_err());
    assert!(read(&db, 1, None, None, Some(2)).is_err());
    let other = read(&db, 2, None, None, None).unwrap();
    assert_eq!(other["gold"]["latest"], 400);
    assert_eq!(other["items"], json!(["가상 도구", "가상 원목"]));
    assert!(other["item"].is_null());
}

#[test]
fn late_import_cannot_rewrite_earlier_run_and_same_time_is_ordered_by_run() {
    let mut db = db();
    store(&mut db, "가", 10, json!({"personal":place(2)}), None);
    store(&mut db, "가", 3, json!({"bag":place(5)}), None);
    store(
        &mut db,
        "가",
        6,
        json!({"personal":place(8),"shared":place(4)}),
        None,
    );
    store(&mut db, "가", 3, json!({"bag":place(9)}), None);
    let data = read(&db, 1, None, Some("가상 원목"), None).unwrap();
    let points = data["item"]["points"].as_array().unwrap();
    assert_eq!(
        points
            .iter()
            .map(|p| p["run_id"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        vec![1, 3, 2, 4]
    );
    for point in points {
        let actual = inventory(&db, 1, point["run_id"].as_i64()).unwrap();
        for key in ["bag", "personal", "shared", "subtotal", "total"] {
            assert_eq!(point[key], actual["rows"][0][key]);
        }
    }
}

#[test]
fn name_aggregates_variants_and_id_is_exact_even_after_zero_balance() {
    let mut db = db();
    store(
        &mut db,
        "가",
        9,
        json!({"bag":{"complete":true,"items":[
            {"name":"가상 원목","qty":2},{"name":"가상 원목","qty":5,"external_id":"other"}
        ]}}),
        None,
    );
    store(&mut db, "가", 8, json!({"bag":place(0)}), None);
    let name = read(&db, 1, None, Some("가상 원목"), None).unwrap();
    assert_eq!(name["item"]["multiple_variants"], true);
    assert_eq!(name["item"]["max"], 7);
    assert_eq!(name["item"]["latest"], 0);
    let id = read(&db, 1, None, None, Some(2)).unwrap();
    assert_eq!(id["item"]["multiple_variants"], false);
    assert_eq!(id["item"]["max"], 5);
    let recent = read(&db, 1, Some(1), Some("가상 원목"), None).unwrap();
    assert_eq!(recent["items"], json!(["가상 원목"]));
    for series in ["item", "gold"] {
        assert_eq!(recent[series]["count"], 0);
        assert!(recent[series]["latest"].is_null());
        assert!(recent[series]["min"].is_null());
        assert!(recent[series]["max"].is_null());
        assert!(recent[series]["net_change"].is_null());
    }
}

#[test]
fn rejects_invalid_days_ambiguous_selector_and_unknown_character() {
    let mut db = db();
    store(&mut db, "가", 1, json!({"bag":place(2)}), None);
    for day in [0, -1, 3651, i64::MAX] {
        assert!(read(&db, 1, Some(day), None, None).is_err());
    }
    assert!(read(&db, 1, Some(3650), None, None).is_ok());
    assert!(read(&db, 1, None, Some("가상 원목"), Some(1)).is_err());
    assert!(read(&db, 2, None, None, None).is_err());
}
