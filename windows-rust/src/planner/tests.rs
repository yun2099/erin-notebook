use super::*;
use crate::master;

fn database(items: Vec<Value>) -> Connection {
    let mut db = Connection::open_in_memory().unwrap();
    inventory::initialize(&db).unwrap();
    master::initialize(&db).unwrap();
    let result = master::save(
        &mut db,
        Some(json!({"craftingUnlocked":true, "items":items})),
        Some(
            json!({"items":[{"DisplayName":"원목","Alterable":false,"ProducedPerWork":2,
            "MissingIngredients":[{"DisplayName":"나뭇가지","Required":5,"Owned":2}]}]}),
        ),
    )
    .unwrap();
    assert_eq!(result["warnings"], json!([]));
    db
}

fn craft(name: &str, yield_qty: Count, inputs: &[(&str, Count)]) -> Value {
    let parts = inputs
        .iter()
        .map(|(n, q)| {
            json!({
                "DisplayName":n,"Required":q,"Owned":9999
            })
        })
        .collect::<Vec<_>>();
    json!({"DisplayName":name,"Craftable":false,"ProducedPerCraft":yield_qty,"Ingredients":parts})
}

fn request(data: Value) -> Request {
    serde_json::from_value(data).unwrap()
}

fn id(db: &Connection, name: &str, variant: &str) -> String {
    let catalog = recipes::read(db).unwrap();
    let row = catalog["recipes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name && r["variant"] == variant)
        .unwrap();
    row["id"].as_str().unwrap().to_owned()
}

fn sync(db: &mut Connection, name: &str, locations: Value) {
    inventory::sync(
        db,
        &json!({"account":"계정","server":"테스트","character":name,
        "locations":locations}),
    )
    .unwrap();
}

#[test]
fn joins_demand_across_stages_before_deducting_stock_and_rounding_once() {
    let mut box_recipe = craft("상자", 1, &[("판재", 2), ("못", 1), ("주괴", 1)]);
    box_recipe["SuccessRate"] = json!(87.25);
    box_recipe["CriticalSuccessRate"] = json!(0);
    let mut db = database(vec![
        box_recipe,
        craft("판재", 1, &[("주괴", 2), ("원목", 3)]),
        craft("못", 2, &[("주괴", 3)]),
        craft("주괴", 4, &[("광석", 5)]),
    ]);
    sync(
        &mut db,
        "A",
        json!({
            "bag":{"complete":true,"items":[{"name":"상자","qty":1},{"name":"판재","qty":1}]},
            "personal":{"complete":true,"items":[{"name":"주괴","qty":1},{"name":"원목","qty":3}]},
            "shared":{"complete":true,"items":[{"name":"광석","qty":2}]}
        }),
    );
    db.execute_batch("PRAGMA query_only=ON").unwrap();
    let by_name = request(json!({"name":"상자","qty":2,"character_id":1}));
    let by_id = request(json!({"recipe_id":id(&db,"상자",""),"qty":2,"character_id":1}));
    let plan = calculate(&db, &by_id).unwrap();
    assert_eq!(plan, calculate(&db, &by_name).unwrap());
    assert_eq!(plan["warnings"], json!([]));
    assert_eq!(plan["used"], 1);
    assert_eq!(plan["used_stock"].as_array().unwrap().len(), 5);
    let steps = plan["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 4);
    assert_eq!(
        steps[0],
        json!({
            "name":"주괴","id":id(&db,"주괴",""),"variant":"","variant_type":"none","stage":1,"needed":6,"used":1,
            "missing":5,"batches":2,"produced":8,"extra":3,"inputs":[{"name":"광석","qty":10}]
        })
    );
    assert_eq!(steps[1]["stage"], 2);
    assert_eq!(steps[2]["stage"], 2);
    assert_eq!(steps[3]["stage"], 3);
    assert_eq!(steps[3]["success_rate"], 87.25);
    assert_eq!(steps[3]["critical_success_rate"], 0);
    assert_eq!(
        plan["raw"],
        json!([{"name":"광석","needed":10,"used":2,"missing":8}])
    );
    let covered = request(json!({"name":"상자","qty":1,"character_id":1}));
    let plan = calculate(&db, &covered).unwrap();
    assert_eq!(plan["steps"], json!([]));
    assert_eq!(plan["raw"], json!([]));
    assert_eq!(
        plan["used_stock"],
        json!([{"name":"상자","needed":1,"used":1,"missing":0}])
    );
}

#[test]
fn alter_is_a_raw_material_never_a_target_or_choice() {
    let db = database(vec![craft("판재", 2, &[("원목", 3)])]);
    let req = request(json!({"name":"판재","qty":3}));
    let plan = calculate(&db, &req).unwrap();
    assert_eq!(plan["steps"].as_array().unwrap().len(), 1);
    assert_eq!(
        plan["raw"],
        json!([{"name":"원목","needed":6,"used":0,"missing":6}])
    );
    assert!(plan["warnings"][0].as_str().unwrap().contains("캐릭터"));
    let alter_id = id(&db, "원목", "");
    for bad in [
        json!({"name":"원목","qty":1}),
        json!({"recipe_id":alter_id,"qty":1}),
        json!({"name":"판재","qty":1,"choices":{"원목":alter_id}}),
    ] {
        assert!(calculate(&db, &request(bad)).is_err());
    }
}

#[test]
fn failed_location_uses_last_success_and_shared_stock_is_counted_once() {
    let mut db = database(vec![craft("판재", 2, &[("원목", 5)])]);
    sync(
        &mut db,
        "A",
        json!({
            "bag":{"complete":true,"items":[{"name":"원목","qty":1}]},
            "personal":{"complete":true,"items":[{"name":"원목","qty":2,"variant":"고급"}]},
            "shared":{"complete":true,"items":[{"name":"원목","qty":1}]}
        }),
    );
    sync(
        &mut db,
        "B",
        json!({
            "bag":{"complete":true,"items":[{"name":"원목","qty":30}]},
            "shared":{"complete":true,"items":[{"name":"원목","qty":4}]}
        }),
    );
    sync(&mut db, "A", json!({"bag":{"complete":false}}));
    let req = request(json!({"name":"판재","qty":6,"character_id":1}));
    let plan = calculate(&db, &req).unwrap();
    assert_eq!(
        plan["raw"],
        json!([{"name":"원목","needed":15,"used":7,"missing":8}])
    );
    assert!(plan["warnings"].to_string().contains("이름이 같은"));
    assert!(plan["warnings"].to_string().contains("실패한 위치"));
    let other = request(json!({"name":"판재","qty":6,"character_id":2}));
    let plan = calculate(&db, &other).unwrap();
    assert_eq!(plan["raw"], json!([]));
    assert!(plan["warnings"].to_string().contains("미조회"));
}

#[test]
fn variant_selection_controls_cycles_and_warns_only_on_auto_selection() {
    let mut cyclic = craft("나", 1, &[("가", 1)]);
    cyclic["Variant"] = json!(2);
    let mut valid = craft("나", 1, &[("원료", 2)]);
    valid["Variant"] = json!(1);
    let db = database(vec![craft("가", 1, &[("나", 1)]), cyclic, valid]);
    let mut req = request(json!({"name":"가","qty":1}));
    let auto = calculate(&db, &req).unwrap();
    assert_eq!(auto["steps"][0]["variant"], "1");
    assert_eq!(auto["steps"][0]["variant_type"], "number");
    assert_eq!(auto["raw"][0]["missing"], 2);
    assert!(auto["warnings"].to_string().contains("자동 선택"));
    req.choices.insert("나".into(), id(&db, "나", "2"));
    assert!(calculate(&db, &req).unwrap_err().contains("가 → 나 → 가"));
    req.choices.insert("나".into(), id(&db, "나", "1"));
    let selected = calculate(&db, &req).unwrap();
    assert_eq!(selected["steps"], auto["steps"]);
    assert!(!selected["warnings"].to_string().contains("자동 선택"));
    let target = request(json!({"recipe_id":id(&db,"나","1"),"qty":1}));
    assert!(!calculate(&db, &target).unwrap()["warnings"]
        .to_string()
        .contains("자동 선택"));
}

#[test]
fn rejects_ambiguous_targets_and_overflow() {
    let db = database(vec![craft("가", 1, &[("나", 1_000_000_000)])]);
    for bad in [
        json!({"name":"가","qty":0}),
        json!({"name":"가","qty":1_000_000_000}),
        json!({"name":"가","recipe_id":id(&db,"가",""),"qty":1}),
        json!({"qty":1}),
    ] {
        assert!(calculate(&db, &request(bad)).is_err());
    }
}
