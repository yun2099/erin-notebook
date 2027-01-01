use super::*;
use crate::master;

fn db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    db
}

fn craft(name: &str, variant: Value, qty: i64, required: i64) -> Value {
    json!({"DisplayName":name,"Variant":variant,"Craftable":true,"ProducedPerCraft":qty,
        "Ingredients":[{"DisplayName":"천","Required":required,"Owned":30}]})
}

fn refresh(db: &mut Connection, items: Vec<Value>) {
    master::save(
        db,
        Some(json!({"craftingUnlocked":true,"items":items})),
        Some(
            json!({"items":[{"DisplayName":"천", "Alterable":false,"ProducedPerWork":2,
         "MissingIngredients":[{"DisplayName":"실","Required":5,"Owned":2}]}]}),
        ),
    )
    .unwrap();
}

fn row(data: &Value, name: &str) -> Value {
    data["recipes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap()
        .clone()
}

fn manual(name: &str) -> Value {
    json!({"kind":"alter","name":name,"yield_qty":2,"seconds":0,
           "inputs":[{"name":"실","qty":2}]})
}

#[test]
fn time_only_edit_follows_new_official_yields_and_complete_inputs() {
    let mut db = db();
    refresh(&mut db, vec![craft("옷", Value::Null, 1, 2)]);
    let snapshot = master::read(&db).unwrap();
    let data = read(&db).unwrap();
    let mut item = row(&data, "옷");
    let id = item["id"].clone();
    assert_eq!(item["inputs"], json!([{"name":"천","qty":2}]));
    assert_eq!(item["official"], true);
    assert_eq!(item["edited"], false);
    assert!(item["seconds"].is_null());
    assert!(remove(&mut db, id.as_str().unwrap()).is_err());
    item["seconds"] = json!(120);
    item["facility"] = json!("방직기");
    item["levels"] = json!([{"level":3,"reduction_sec":18},{"level":2,"reduction_sec":8}]);
    let saved = row(&save(&mut db, &item).unwrap(), "옷");
    assert_eq!(saved["edited"], true);
    assert_eq!(saved["levels"][0]["level"], 2);
    assert_eq!(master::read(&db).unwrap(), snapshot);
    refresh(&mut db, vec![craft("옷", Value::Null, 3, 8)]);
    initialize(&db).unwrap();
    let latest = row(&read(&db).unwrap(), "옷");
    assert_eq!(latest["id"], id);
    assert_eq!(latest["seconds"], 120);
    assert_eq!(latest["yield_qty"], 3);
    assert_eq!(latest["inputs"][0]["qty"], 8);
    let reverted = row(&remove(&mut db, id.as_str().unwrap()).unwrap(), "옷");
    assert_eq!(reverted["edited"], false);
    assert_eq!(reverted["yield_qty"], 3);
    assert!(reverted["seconds"].is_null());
}

#[test]
fn shortage_is_never_an_input_and_manual_fields_survive_refresh() {
    let mut db = db();
    refresh(&mut db, vec![craft("옷", Value::Null, 1, 2)]);
    let data = read(&db).unwrap();
    let item = row(&data, "천");
    assert_eq!(item["inputs"], json!([]));
    assert_eq!(item["yield_qty"], 2);
    let id = item["id"].clone();
    save(
        &mut db,
        &json!({"id":id,"seconds":0,"inputs":[{"name":"솜","qty":4}]}),
    )
    .unwrap();
    save(&mut db, &json!({"id":row(&data,"옷")["id"],"yield_qty":8})).unwrap();
    refresh(&mut db, vec![craft("옷", Value::Null, 5, 10)]);
    let latest = read(&db).unwrap();
    assert_eq!(row(&latest, "옷")["yield_qty"], 8);
    assert_eq!(row(&latest, "옷")["inputs"][0]["qty"], 10);
    assert_eq!(row(&latest, "천")["inputs"], json!([{"name":"솜","qty":4}]));
    assert_eq!(row(&latest, "천")["seconds"], 0);
    assert!(save(&mut db, &json!({"id":id,"name":"다른 천"})).is_err());
    let reverted = remove(&mut db, id.as_str().unwrap()).unwrap();
    assert_eq!(row(&reverted, "천"), item);
}

#[test]
fn manual_crud_and_duplicate_rejection_are_atomic() {
    let mut db = db();
    let original = save(&mut db, &manual("실뭉치")).unwrap();
    let item = row(&original, "실뭉치");
    assert_eq!(item["official"], false);
    assert_eq!(item["edited"], false);
    assert_eq!(item["seconds"], 0);
    assert!(save(&mut db, &manual("실뭉치")).is_err());
    let mut renamed = item.clone();
    renamed["name"] = json!(" 천 ");
    let changed = save(&mut db, &renamed).unwrap();
    let mut changed = row(&changed, "천");
    assert_ne!(item["id"], changed["id"]);
    assert!(remove(&mut db, item["id"].as_str().unwrap()).is_err());
    let before = save(&mut db, &manual("실뭉치")).unwrap();
    changed["name"] = json!("실뭉치");
    assert!(save(&mut db, &changed).is_err());
    assert_eq!(before, read(&db).unwrap());
    assert_eq!(
        remove(&mut db, changed["id"].as_str().unwrap()).unwrap(),
        original
    );
    assert_eq!(
        remove(&mut db, item["id"].as_str().unwrap()).unwrap(),
        json!({"recipes":[]})
    );
}

#[test]
fn numeric_and_text_variants_keep_distinct_ids_and_spreadsheet_targets() {
    let mut db = db();
    refresh(
        &mut db,
        vec![craft("옷", json!(1), 1, 2), craft("옷", json!("1"), 2, 3)],
    );
    let data = read(&db).unwrap();
    let find = |data: &Value, tag: &str| {
        data["recipes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["variant_type"] == tag)
            .unwrap()
            .clone()
    };
    let mut number = find(&data, "number");
    let text = find(&data, "text");
    assert_ne!(number["id"], text["id"]);
    assert_eq!(number["variant"], "1");
    number.as_object_mut().unwrap().remove("variant_type");
    number["seconds"] = json!(9);
    save(&mut db, &number).unwrap();
    let header = "종류,산출물,변형,기본시간(초)";
    let ambiguous = format!("{header}\n제작,옷,1,20");
    assert!(import(&mut db, &ambiguous, true).is_err());
    let values = format!("{header}\n제작,옷,문자:1,20\n제작,옷,숫자:1,10");
    let result = import(&mut db, &values, true).unwrap();
    assert_eq!(find(&result, "number")["seconds"], 10);
    assert_eq!(find(&result, "text")["seconds"], 20);
    assert_eq!(find(&result, "number")["id"], number["id"]);
    assert_eq!(find(&result, "text")["id"], text["id"]);
}

#[test]
fn pasted_table_merges_nonempty_metadata_and_previews_only_changes() {
    let mut db = db();
    refresh(&mut db, vec![craft("옷", json!(3), 1, 2)]);
    let text="\u{feff}종류\t산출물\t산출량\t재료명\t재료량\t시설\t기본시간(초)\t레벨별단축(초)\t변형\r\n\
        제작\t옷\t\t\t\t작업대\t0\t\t3\r\n\
        가공\t천\t\t실\t1,000\t방직기\t120\t3:20|2:10\t\r\n\
        가공\t천\t\t솜\t2\t\t\t\t\r\n";
    let before = read(&db).unwrap();
    let preview = import(&mut db, text, false).unwrap();
    assert_eq!(read(&db).unwrap(), before);
    let cloth = row(&preview, "천");
    assert_eq!(
        cloth["inputs"],
        json!([{"name":"실","qty":1000},{"name":"솜","qty":2}])
    );
    assert_eq!(cloth["yield_qty"], 2);
    assert_eq!(cloth["levels"][0], json!({"level":2,"reduction_sec":10}));
    assert_eq!(row(&preview, "옷")["inputs"], row(&before, "옷")["inputs"]);
    assert_eq!(preview, import(&mut db, text, true).unwrap());
    assert_eq!(import(&mut db, text, false).unwrap(), json!({"recipes":[]}));
    let replace = "산출물,종류,재료명,재료량\n천,가공,\"천, 조각\",3";
    let changes = import(&mut db, replace, false).unwrap();
    assert_eq!(changes["recipes"].as_array().unwrap().len(), 1);
    let result = import(&mut db, replace, true).unwrap();
    let updated = row(&result, "천");
    assert_eq!(updated["inputs"], json!([{"name":"천, 조각","qty":3}]));
    assert_eq!(updated["facility"], "방직기");
    assert_eq!(updated["seconds"], 120);
}

#[test]
fn invalid_tables_never_commit_the_valid_prefix() {
    let mut db = db();
    let before = save(&mut db, &manual("시작")).unwrap();
    let prefix="종류,산출물,산출량,재료명,재료량,시설,기본시간(초),레벨별단축(초),변형\n가공,가,2,재료,1,시설,100,1:0,\n";
    for bad in [
        "가공,나,0,재료,1,시설,100,1:0,",
        "가공,나,2,재료,1,시설,100,1:101,",
        "가공,나,2,재료,1,시설,100,2:10|2:20,",
        "가공,가,2,재료,1,시설,100,1:0,",
        "가공,가,3,조각,1,시설,100,1:0,",
        "가공,나,2,재료,,시설,100,,",
        "가공,나,2,재료,1,시설,100,,\"",
        "가공,나,2,재료,1,시설,100",
    ] {
        let text = format!("{prefix}{bad}");
        assert!(import(&mut db, &text, false).is_err(), "{bad}");
        assert!(import(&mut db, &text, true).is_err(), "{bad}");
        assert_eq!(read(&db).unwrap(), before);
    }
    for text in [
        "",
        "종류,산출물,산출물\n제작,옷,옷",
        "종류,산출물,재료명\n제작,옷,천",
        "종류,산출물,가격\n제작,옷,2",
    ] {
        assert!(import(&mut db, text, false).is_err());
    }
    let valid = format!("{prefix}가공,나,2,재료,1,시설,100,1:100,");
    let result = import(&mut db, &valid, true).unwrap();
    assert_eq!(result["recipes"].as_array().unwrap().len(), 3);
}

#[test]
fn rejects_invalid_numbers_bad_lists_and_duplicate_materials() {
    let mut db = db();
    let record = manual("천");
    for (key, value) in [
        ("yield_qty", json!(0)),
        ("yield_qty", json!(1_000_000_000_001_i64)),
        ("seconds", json!(-1)),
        ("seconds", json!("2")),
        ("seconds", json!(3.5)),
        (
            "inputs",
            json!([{"name":"실","qty":2},{"name":" 실 ","qty":1}]),
        ),
        ("inputs", json!([{"name":"실","qty":0}])),
        ("inputs", json!([["실", 4]])),
        ("levels", json!([{"level":101,"reduction_sec":0}])),
        ("levels", json!([{"level":1,"reduction_sec":1}])),
        (
            "levels",
            json!([{"level":2,"reduction_sec":0},{"level":2,"reduction_sec":0}]),
        ),
    ] {
        let mut bad = record.clone();
        bad[key] = value;
        assert!(save(&mut db, &bad).is_err(), "{bad}");
    }
    assert_eq!(read(&db).unwrap(), json!({"recipes":[]}));
}

#[test]
fn later_cli_match_reuses_manual_identity_and_only_keeps_supplied_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recipes.sqlite");
    let mut db = Connection::open(&path).unwrap();
    initialize(&db).unwrap();
    let saved = save(
        &mut db,
        &json!({
            "kind": "craft",
            "name": "옷",
            "yield_qty": 9,
            "facility": "재봉대",
            "inputs": [],
            "seconds": null
        }),
    )
    .unwrap();
    let saved = row(&saved, "옷");
    assert_eq!(saved["official"], false);
    assert_eq!(saved["inputs"], json!([]));
    assert!(saved["seconds"].is_null());
    drop(db);

    let mut db = Connection::open(&path).unwrap();
    initialize(&db).unwrap();
    refresh(&mut db, vec![craft("옷", Value::Null, 1, 3)]);
    let data = read(&db).unwrap();
    assert_eq!(data["recipes"].as_array().unwrap().len(), 2);
    let item = row(&data, "옷");
    assert_eq!(item["id"], saved["id"]);
    assert_eq!(item["official"], true);
    assert_eq!(item["edited"], true);
    assert_eq!(item["yield_qty"], 9);
    assert_eq!(item["facility"], "재봉대");
    assert_eq!(item["inputs"], json!([{"name":"천","qty":3}]));
    let reverted = remove(&mut db, item["id"].as_str().unwrap()).unwrap();
    let original = row(&reverted, "옷");
    assert_eq!(original["yield_qty"], 1);
    assert_eq!(original["facility"], "");
    assert_eq!(original["edited"], false);
}

#[test]
fn lowering_base_time_revalidates_untouched_level_reductions() {
    let mut db = db();
    let first = import(
        &mut db,
        "종류,산출물,산출량,기본시간(초),레벨별단축(초)\n가공,천,1,30,100:30",
        true,
    )
    .unwrap();
    let id = row(&first, "천")["id"].clone();
    assert!(save(&mut db, &json!({"id":id,"seconds":29})).is_err());
    assert!(save(&mut db, &json!({"id":id,"seconds":null})).is_err());
    assert_eq!(read(&db).unwrap(), first);
    let cleared = save(&mut db, &json!({"id":id,"seconds":null,"levels":[]})).unwrap();
    assert!(row(&cleared, "천")["seconds"].is_null());
    assert_eq!(row(&cleared, "천")["levels"], json!([]));
}
