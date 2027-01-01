use super::*;

fn database() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    db
}

fn craft_item() -> Value {
    json!({
        "DisplayName": "가상 실",
        "Craftable": false,
        "ProducedPerCraft": 2,
        "SuccessRate": 87.25,
        "CriticalSuccessRate": 0,
        "Reason": "not_enough_ingredient",
        "Ingredients": [{"DisplayName":"가상 잎", "Required": 3, "Owned": 0}]
    })
}

fn alter_item() -> Value {
    json!({
        "DisplayName": "가상 실",
        "Alterable": false,
        "ProducedPerWork": 3,
        "Reason": "queue_full",
        "MissingIngredients": [{"DisplayName":"가상 꽃", "Required": 5, "Owned": 2}]
    })
}

fn crafting(items: Vec<Value>) -> Option<Value> {
    Some(json!({"craftingUnlocked":true,"items":items}))
}

fn altering() -> Option<Value> {
    Some(json!({"items":[alter_item()]}))
}

#[test]
fn initializes_empty_and_does_not_reset_on_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("master.sqlite");
    let mut db = Connection::open(&path).unwrap();
    initialize(&db).unwrap();
    let empty = json!({"count":0,"updated_at":null,"items":[]});
    assert_eq!(read(&db).unwrap(), json!({"craft": empty,"alter": empty}));
    let saved = save(&mut db, crafting(vec![craft_item()]), altering()).unwrap();
    assert_eq!(saved["warnings"], json!([]));
    assert_eq!(saved["craft"]["count"], 1);
    assert_eq!(saved["alter"]["count"], 1);
    assert_eq!(saved["craft"]["items"], json!([craft_item()]));
    assert_eq!(saved["alter"]["items"], json!([alter_item()]));
    chrono::DateTime::parse_from_rfc3339(saved["craft"]["updated_at"].as_str().unwrap()).unwrap();
    drop(db);
    let mut db = Connection::open(&path).unwrap();
    initialize(&db).unwrap();
    let current = read(&db).unwrap();
    assert!(current.get("warnings").is_none());
    assert_eq!(current["craft"], saved["craft"]);
    assert_eq!(current["alter"], saved["alter"]);
    assert_eq!(save(&mut db, None, None).unwrap(), saved);
}

#[test]
fn merge_only_observed_variants_and_replace_their_whole_snapshots() {
    let mut db = database();
    let mut first = craft_item();
    first["Variant"] = json!("염색");
    let mut second = craft_item();
    second["Variant"] = json!(1);
    let mut third = craft_item();
    third["Variant"] = json!("1");
    let items = vec![first.clone(), second.clone(), third.clone(), craft_item()];
    save(&mut db, crafting(items), altering()).unwrap();

    first["Craftable"] = json!(true);
    first["Ingredients"][0]["Owned"] = json!(4);
    first["SuccessRate"] = json!(100);
    first.as_object_mut().unwrap().remove("Reason");
    first.as_object_mut().unwrap().remove("CriticalSuccessRate");
    let alterable = json!({"DisplayName":"가상 실","Alterable":true,"ProducedPerWork":1});
    let changed = save(
        &mut db,
        crafting(vec![first.clone()]),
        Some(json!({"items":[alterable]})),
    )
    .unwrap();
    assert_eq!(changed["warnings"], json!([]));
    let items = changed["craft"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 4);
    for expected in [first, second, third, craft_item()] {
        assert!(items.contains(&expected));
    }
    assert_eq!(changed["alter"]["items"], json!([alterable]));
    assert!(changed["alter"]["items"][0]
        .get("MissingIngredients")
        .is_none());
}

#[test]
fn filtered_items_and_ingredients_never_store_unknown_or_private_fields() {
    let mut db = database();
    let mut craft = craft_item();
    craft["UserId"] = json!("private");
    craft["Ingredients"][0]["Token"] = json!("private");
    craft["Reason"] = json!("private diagnostic");
    let mut alter = alter_item();
    alter["Ingredients"] = json!([{"DisplayName":"private"}]);
    alter["MissingIngredients"][0]["Account"] = json!("private");
    let result = save(
        &mut db,
        crafting(vec![craft]),
        Some(json!({"character":"private","items":[alter]})),
    )
    .unwrap();
    let mut expected = craft_item();
    expected.as_object_mut().unwrap().remove("Reason");
    assert_eq!(result["craft"]["items"], json!([expected]));
    assert_eq!(result["alter"]["items"], json!([alter_item()]));
    let leaks: i64 = db
        .query_row(
            "SELECT count(*) FROM master_items WHERE instr(item_json, 'private') > 0",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(leaks, 0);
}

#[test]
fn locked_empty_or_failed_results_keep_previous_items_and_timestamps() {
    let mut db = database();
    save(&mut db, crafting(vec![craft_item()]), altering()).unwrap();
    let previous = read(&db).unwrap();
    for craft in [
        json!({"craftingUnlocked":false,"items":[]}),
        json!({"craftingUnlocked":true,"items":[]}),
        json!({"craftingUnlocked":true,"items":[craft_item()],"error":"private"}),
        json!({"craftingUnlocked":true,"items":[craft_item()],"ok":false}),
        json!({"craftingUnlocked":true,"items":[craft_item(),craft_item()]}),
        json!({"items":[craft_item()]}),
        Value::Null,
    ] {
        let result = save(&mut db, Some(craft), Some(json!({"items":[]}))).unwrap();
        assert_eq!(result["warnings"].as_array().unwrap().len(), 2);
        assert!(!result.to_string().contains("private"));
        assert_eq!(read(&db).unwrap(), previous);
    }
}

#[test]
fn invalid_item_skips_entire_affected_topic_and_allows_other_topic() {
    let mut db = database();
    let previous = save(&mut db, crafting(vec![craft_item()]), None).unwrap();
    let mut other = craft_item();
    other["DisplayName"] = json!("가상 천");
    for (path, value) in [
        ("/Ingredients/0/Owned", json!(-1)),
        ("/Ingredients/0/Required", json!(0)),
        ("/Ingredients/0/DisplayName", json!(" ")),
        ("/Ingredients", Value::Null),
        ("/Craftable", json!("true")),
        ("/ProducedPerCraft", json!(1.5)),
        ("/SuccessRate", json!(101)),
        ("/CriticalSuccessRate", json!(-1)),
    ] {
        let mut broken = craft_item();
        *broken.pointer_mut(path).unwrap() = value;
        let result = save(&mut db, crafting(vec![other.clone(), broken]), altering()).unwrap();
        assert_eq!(result["warnings"].as_array().unwrap().len(), 1);
        assert_eq!(result["craft"], previous["craft"]);
        assert_eq!(result["alter"]["items"], json!([alter_item()]));
    }
    let prev = read(&db).unwrap();
    let mut bad = alter_item();
    bad["MissingIngredients"] = json!("private");
    let result = save(&mut db, crafting(vec![other]), Some(json!({"items":[bad]}))).unwrap();
    assert_eq!(result["warnings"].as_array().unwrap().len(), 1);
    assert_eq!(result["craft"]["count"], 2);
    assert_eq!(result["alter"], prev["alter"]);
}

#[test]
fn storage_failure_rolls_back_all_writes_and_hides_sqlite_details() {
    let mut db = database();
    let original = read(&db).unwrap();
    db.execute_batch(
        "CREATE TRIGGER reject_alter BEFORE INSERT ON master_items
         WHEN NEW.topic='alter' BEGIN SELECT RAISE(ABORT, 'private'); END;",
    )
    .unwrap();
    let message = save(&mut db, crafting(vec![craft_item()]), altering()).unwrap_err();
    assert!(!message.contains("private"));
    assert_eq!(read(&db).unwrap(), original);
}
