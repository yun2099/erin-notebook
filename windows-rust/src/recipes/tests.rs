use super::*;
use crate::master;

fn database() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    master::initialize(&db).unwrap();
    db
}

fn craft(variant: Value, required: u64) -> Value {
    json!({"DisplayName":"옷","Variant":variant,"Craftable":true,"ProducedPerCraft":1,
        "SuccessRate":87.25,"CriticalSuccessRate":0,
        "Ingredients":[{"DisplayName":"천","Required":required,"Owned":30}]})
}

fn refresh(db: &mut Connection, items: Vec<Value>) {
    let response = master::save(
        db,
        Some(json!({"craftingUnlocked":true,"items":items})),
        Some(
            json!({"items":[{"DisplayName":"천","Alterable":false,"ProducedPerWork":2,
            "Reason":"not_enough_ingredient",
            "MissingIngredients":[{"DisplayName":"실","Required":5,"Owned":2}]}]}),
        ),
    )
    .unwrap();
    assert_eq!(response["warnings"], json!([]));
}

#[test]
fn official_snapshots_ignore_legacy_overrides_and_custom_rows() {
    let mut db = database();
    assert_eq!(read(&db).unwrap(), json!({"recipes":[]}));
    refresh(&mut db, vec![craft(Value::Null, 2)]);
    let expected = read(&db).unwrap();
    db.execute_batch(
        r#"CREATE TABLE recipe_edits(topic TEXT, display_name TEXT, variant TEXT, patch_json TEXT,
               PRIMARY KEY(topic, display_name, variant)) WITHOUT ROWID;
           INSERT INTO recipe_edits VALUES
              ('craft','옷','null','{"yield_qty":99,"inputs":[]}'),
              ('alter','천','null','{"inputs":[{"name":"솜","qty":9}]}'),
              ('craft','옛 항목','null','{"yield_qty":1}');
           PRAGMA query_only=ON;"#,
    )
    .unwrap();
    let data = read(&db).unwrap();
    assert_eq!(data, expected);
    assert_eq!(data["recipes"].as_array().unwrap().len(), 2);
    let alter = &data["recipes"][0];
    assert_eq!(alter["kind"], "alter");
    assert_eq!(alter["available"], false);
    assert_eq!(alter["reason"], "not_enough_ingredient");
    assert_eq!(alter["inputs"], json!([]));
    assert_eq!(
        alter["missing_inputs"],
        json!([{"name":"실","qty":5,"owned":2}])
    );
    assert!(alter.get("success_rate").is_none());
    let craft = &data["recipes"][1];
    assert_eq!(craft["kind"], "craft");
    assert_eq!(craft["yield_qty"], 1);
    assert_eq!(craft["inputs"], json!([{"name":"천","qty":2}]));
    assert_eq!(craft["missing_inputs"], json!([]));
    assert_eq!(craft["success_rate"], 87.25);
    assert_eq!(craft["critical_success_rate"], 0);
}

#[test]
fn refresh_preserves_ids_and_distinguishes_number_from_text() {
    let mut db = database();
    refresh(&mut db, vec![craft(json!("1"), 2), craft(json!(1), 3)]);
    let data = read(&db).unwrap();
    let numeric = &data["recipes"][1];
    let text = &data["recipes"][2];
    assert_eq!(numeric["variant"], "1");
    assert_eq!(numeric["variant_type"], "number");
    assert_eq!(text["variant"], "1");
    assert_eq!(text["variant_type"], "text");
    assert_ne!(numeric["id"], text["id"]);
    refresh(&mut db, vec![craft(json!(1), 7)]);
    let latest = read(&db).unwrap();
    assert_eq!(latest["recipes"][1]["id"], numeric["id"]);
    assert_eq!(latest["recipes"][1]["inputs"][0]["qty"], 7);
    assert_eq!(latest["recipes"][2], *text);
}
