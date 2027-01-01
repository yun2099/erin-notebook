use super::*;
use crate::cli::{catalog::Catalog, tests::engine};

fn manifest() -> Value {
    json!({"commands":[
        {"Command":"get_items","Description":"List owned items in a test","OutputExample":"DisplayName Count Location inventory character_storage account_storage","BodyExample":"filtered sample, not executable"},
        {"Command":"get_currencies","Description":"Query my main currency balances in a test","OutputExample":"DisplayName Amount","BodyExample":""},
        {"Command":"get_alterable_items","Description":"List altering recipes in a test","OutputExample":"DisplayName ProducedPerWork MissingIngredients","BodyExample":"가상 항목"},
        {"Command":"get_craftable_items","Description":"List crafting recipes in a test","OutputExample":"DisplayName ProducedPerCraft Ingredients","BodyExample":"가상 항목"},
        {"Command":"get_inventory","Description":"Query current/max inventory weight","OutputExample":"CurrentInventoryWeight MaxInventoryWeight"},
        {"Command":"execute_crafting","Description":"List crafting recipes","OutputExample":"DisplayName ProducedPerCraft Ingredients","readOnly":true},
        {"Command":"get_other","Description":"List crafting recipes","OutputExample":"DisplayName ProducedPerCraft Ingredients"},
        {"Command":"complete_altering_work","Description":"Collect completed works","OutputExample":"{}"}
    ]})
}
fn profile() -> Profile {
    Profile {
        account: "가상".into(),
        server: "서버".into(),
        character: "캐릭터".into(),
    }
}
fn items() -> Value {
    json!([
        {"DisplayName":"양털","Location":"inventory","Count":11},
        {"DisplayName":"양털","Location":"inventory","Count":7,"IsLocked":true},
        {"DisplayName":"양털","Location":"character_storage","Count":"2"},
        {"DisplayName":"양털","Location":"account_storage","Count":3}
    ])
}

#[test]
fn official_names_do_not_bypass_permissions_signatures_or_required_args() {
    let catalog = Catalog::parse(&manifest());
    assert_eq!(catalog.reads.len(), 5);
    assert_eq!(catalog.skipped.len(), 3);
    assert!(!catalog.supports("execute_crafting"));
    for (key, value) in [
        ("action", json!(true)),
        ("Metadata", json!({"requiresConfirm":true})),
        ("readOnly", json!(false)),
        ("mode", json!("write")),
        ("Command", json!("get_items --all")),
        ("Description", json!("Change inventory")),
        ("OutputExample", json!("Count")),
        ("name", json!("move")),
        ("inputSchema", json!({"required":["id"]})),
    ] {
        let mut data = manifest();
        data["commands"][0][key] = value;
        assert!(!Catalog::parse(&data).supports("get_items"), "{key}");
    }
    let mut data = manifest();
    data["commands"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"GET_ITEMS","action":true}));
    assert!(!Catalog::parse(&data).supports("get_items"));
}

#[tokio::test]
async fn loading_is_not_cached_and_weight_is_not_a_stock_snapshot() {
    let mut weights = manifest();
    weights["commands"].as_array_mut().unwrap().remove(0);
    let cli = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, json!({"loading":true,"commands":[]})),
        ("status", 0, Value::Null),
        ("capabilities", 0, weights),
    ]);
    assert_eq!(cli.check().await["capabilities_ready"], false);
    let state = cli.check().await;
    assert_eq!(state["inventory_ready"], false);
    assert_eq!(state["master_ready"], true);
}

#[tokio::test]
async fn scoped_reads_store_three_locations_and_gold_and_reuse_the_manifest() {
    let cli = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, manifest()),
        (
            "get_currencies",
            0,
            json!({"Data":[{"DisplayName":"골드","Amount":0},{"DisplayName":"데카","Amount":777}]}),
        ),
        (
            "get_items",
            0,
            json!({"Command":"get_items","Body":items().to_string()}),
        ),
        ("status", 0, Value::Null),
        ("get_alterable_items", 0, json!({"items":[]})),
        (
            "get_craftable_items",
            0,
            json!({"result":{"craftingUnlocked":true,"items":[]}}),
        ),
    ]);
    let read = cli.read_stock(Some(profile())).await.unwrap();
    assert_eq!(read.gold, Some(0));
    assert!(read.warning.is_none());
    let mut db = rusqlite::Connection::open_in_memory().unwrap();
    inventory::initialize(&db).unwrap();
    inventory::sync_with_gold(&mut db, &read.payload, read.gold).unwrap();
    let data = inventory::inventory(&db, 1, None).unwrap();
    assert_eq!(data["gold"], 0);
    let r = &data["rows"][0];
    assert_eq!(r["bag"], 18);
    assert_eq!(r["personal"], 2);
    assert_eq!(r["shared"], 3);
    assert_eq!(r["total"], 23);
    let master = cli.read_master().await.unwrap();
    assert_eq!(master.craft.unwrap()["craftingUnlocked"], true);
    assert!(master.alter.is_some());
    assert!(master.warnings.is_empty());
}

#[test]
fn reject_ambiguous_incomplete_or_invalid_stock() {
    for value in [
        json!({"Success":false,"Data":items()}),
        json!({"Command":"get_inventory","Result":items()}),
        json!({"body":items(),"pagination":{"hasMore":true}}),
        json!({"complete":false,"items":items()}),
        json!({"items":items(),"nextCursor":"more"}),
        json!({"items":items(),"category":"Ingredient"}),
        json!({"data":items(),"totalCount":6}),
        json!({"items":items(),"total":1}),
        json!([]),
        json!([{"DisplayName":"풀","Count":1,"Location":"other"}]),
        json!([{"DisplayName":"풀","Count":-1,"Location":"inventory"}]),
        json!([{"DisplayName":"풀","Count":2.5,"Location":"inventory"}]),
        json!({"CurrentInventoryWeight":10}),
    ] {
        assert!(extract(value, "get_items")
            .and_then(|body| stock(profile(), &body, &now()))
            .is_err());
    }
}

#[tokio::test]
async fn failed_gold_does_not_erase_inventory_or_guess_from_other_currencies() {
    assert!(gold(&json!([{"DisplayName":"데카","Amount":123}])).is_none());
    assert!(
        gold(&json!([{"DisplayName":"골드","Amount":5},{"DisplayName":"Gold","Amount":3}]))
            .is_none()
    );
    let cli = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, manifest()),
        ("get_currencies", 2, Value::Null),
        ("get_items", 0, items()),
    ]);
    let read = cli.read_stock(Some(profile())).await.unwrap();
    assert_eq!(read.gold, None);
    assert!(read.warning.is_some());
    assert_eq!(read.payload["locations"]["shared"]["items"][0]["qty"], 3);
}
