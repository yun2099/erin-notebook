use super::*;
use crate::cli::{catalog::Catalog, tests::engine};

fn manifest() -> Value {
    json!({"commands":[
        {"Command":"get_items","Description":"List owned items in a test","OutputExample":"DisplayName Count Location inventory character_storage account_storage","BodyExample":"filtered sample, not executable"},
        {"Command":"get_currencies","Description":"Query my main currency balances in a test","OutputExample":"DisplayName Amount","BodyExample":""},
        {"Command":"get_alterable_items","Description":"List altering recipes in a test","OutputExample":"DisplayName ProducedPerWork MissingIngredients","BodyExample":"가상 항목"},
        {"Command":"get_craftable_items","Description":"List crafting recipes in a test","OutputExample":"DisplayName ProducedPerCraft Ingredients","BodyExample":"가상 항목"},
        {"Command":"get_inventory","Description":"Query current/max inventory weight","OutputExample":"CurrentInventoryWeight MaxInventoryWeight"},
        {"Command":"get_my_info","Description":"Query my character in a test","OutputExample":"RealmName LivingSkills"},
        {"Command":"get_altering_works","Description":"Query in-progress and completed altering works in a test","OutputExample":"works RemainingSeconds"},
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
    assert_eq!(catalog.reads.len(), 7);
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
    assert_eq!(state["weight_ready"], true);
}

#[tokio::test]
async fn independent_queries_share_only_the_manifest_and_expose_minimal_fields() {
    let works = json!({"completedCount":1, "works":[
        {"FacilityName":"연습장","DisplayName":"천","State":"NotStarted","IsCompleted":false,"RemainingSeconds":0},
        {"FacilityName":"연습장","DisplayName":"실","State":"InProgress","IsCompleted":false,"RemainingSeconds":27},
        {"FacilityName":"연습장","DisplayName":"가죽","State":"Completed","IsCompleted":true,"RemainingSeconds":0,"other":"ignore"}
    ]});
    let cli = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, manifest()),
        (
            "get_altering_works",
            0,
            json!({"Command":"get_altering_works","Body":works.to_string()}),
        ),
        ("status", 0, Value::Null),
        (
            "get_my_info",
            0,
            json!({"result":{"RealmName":" 가상 서버 ","Title":"가상 칭호","LivingSkills":[]}}),
        ),
        ("status", 0, Value::Null),
        (
            "get_inventory",
            0,
            json!({"CurrentInventoryWeight":1234,"MaxInventoryWeight":2000,
            "CurrentInventoryWeightAsDecimal":"12.34","MaxInventoryWeightAsDecimal":20.0}),
        ),
        ("status", 5, Value::Null),
    ]);
    let ready = ["works_ready", "realm_ready", "weight_ready"];
    assert!(ready.iter().all(|key| cli.status()[key] == false));
    assert_eq!(
        cli.works().await.unwrap(),
        json!({"completed_count":1,"works":[
            {"facility":"연습장","name":"천","state":"NotStarted","completed":false,"remaining_sec":0},
            {"facility":"연습장","name":"실","state":"InProgress","completed":false,"remaining_sec":27},
            {"facility":"연습장","name":"가죽","state":"Completed","completed":true,"remaining_sec":0}
        ]})
    );
    assert!(ready.iter().all(|key| cli.status()[key] == true));
    assert_eq!(cli.realm().await.unwrap(), json!({"server":"가상 서버"}));
    assert_eq!(
        cli.weight().await.unwrap(),
        json!({"current":12.34,"max":20.0})
    );
    let state = cli.check().await;
    assert!(ready.iter().all(|key| state[key] == false));
}

#[tokio::test]
async fn unverified_reads_are_disabled_even_if_a_similarly_named_command_exists() {
    let cli = engine(vec![
        ("status", 0, Value::Null),
        (
            "capabilities",
            0,
            json!({"commands":[
                {"name":"get_inventory","readOnly":true},
                {"Command":"get_my_info","Description":"Query my character","OutputExample":"Title"},
                {"Command":"get_altering_works","Description":"Query in-progress and completed altering works",
                    "OutputExample":"works RemainingSeconds","action":true}
            ]}),
        ),
        ("status", 0, Value::Null),
        ("status", 0, Value::Null),
    ]);
    assert!(cli.works().await.is_err());
    assert!(cli.realm().await.is_err());
    assert!(cli.weight().await.is_err());
    assert_eq!(cli.status()["works_ready"], false);
    assert_eq!(cli.status()["realm_ready"], false);
    assert_eq!(cli.status()["weight_ready"], false);
}

#[tokio::test]
async fn errors_from_supplementary_queries_do_not_block_stock() {
    let cli = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, manifest()),
        (
            "get_my_info",
            0,
            json!({"Title":"가상 칭호","RealmName":"\n"}),
        ),
        ("status", 0, Value::Null),
        ("get_altering_works", 0, json!({"hasMore":true,"works":[]})),
        ("status", 0, Value::Null),
        (
            "get_inventory",
            2,
            json!({"CurrentInventoryWeight":1,"MaxInventoryWeight":10}),
        ),
        ("status", 0, Value::Null),
        (
            "get_currencies",
            0,
            json!([{"DisplayName":"골드","Amount":123}]),
        ),
        ("get_items", 0, items()),
    ]);
    assert!(cli.realm().await.is_err());
    assert!(cli.works().await.is_err());
    assert!(cli.weight().await.is_err());
    let stock = cli.read_stock(Some(profile())).await.unwrap();
    assert_eq!(stock.gold, Some(123));
    assert_eq!(stock.payload["locations"]["bag"]["items"][0]["qty"], 11);
}

#[test]
fn empty_work_list_is_valid_but_inconsistent_completion_is_not() {
    assert_eq!(
        work_report(&json!({"works":[]})).unwrap(),
        json!({"works":[],"completed_count":0})
    );
    let valid = json!({"FacilityName":"연습장","DisplayName":"실","State":"Completed","IsCompleted":true,"RemainingSeconds":0});
    assert!(work_report(&json!({"works":[valid],"completedCount":0})).is_err());
    for (key, value) in [
        ("FacilityName", json!(" ")),
        ("DisplayName", json!(null)),
        ("State", json!("Pending")),
        ("IsCompleted", json!(false)),
        ("RemainingSeconds", json!(-1)),
        ("RemainingSeconds", json!(42)),
    ] {
        let mut row = valid.clone();
        row[key] = value;
        assert!(work_report(&json!({"works":[row]})).is_err(), "{key}");
    }
}

#[test]
fn weights_can_be_over_capacity_but_must_use_one_consistent_scale() {
    let v = json!({"CurrentInventoryWeight":32,"MaxInventoryWeight":31});
    assert_eq!(
        weight_report(&v).unwrap(),
        json!({"current":32.0,"max":31.0})
    );
    for invalid in [
        json!({"CurrentInventoryWeight":-1,"MaxInventoryWeight":10}),
        json!({"CurrentInventoryWeight":1,"MaxInventoryWeight":0}),
        json!({"CurrentInventoryWeightAsDecimal":1,"MaxInventoryWeight":10}),
        json!({"CurrentInventoryWeight":"inf","MaxInventoryWeight":10}),
        json!({"CurrentInventoryWeight":1,"MaxInventoryWeight":"NaN"}),
    ] {
        assert!(weight_report(&invalid).is_err());
    }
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
