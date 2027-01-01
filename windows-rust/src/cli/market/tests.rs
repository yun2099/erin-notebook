use super::*;
use crate::cli::tests::engine;
use rusqlite::Connection;

const PRICES_CALL: &str = "get_market_prices\t{\"names\":[\"\\\"가상 원목\\\"\"]}";
const DETAIL_CALL: &str = "get_market_price_detail\t{\"displayName\":\"가상 원목\"}";

fn manifest() -> Value {
    json!({"commands":[
        {"Command":PRICES,"Description":"Look up market entries and lowest unit prices in a test",
         "OutputExample":"Results Query Matched Rows DisplayName InStock MinUnitPrice",
         "BodyExample":"{\"names\":[\"not the requested item\"]}"},
        {"Command":DETAIL,"Description":"Look up the detailed price summary and price tiers",
         "OutputExample":"DisplayName MinAskUnitPrice PriceTiers UnitPrice Count"},
        {"Command":"buy_item","readOnly":true}
    ]})
}
fn query() -> Value {
    json!({"names":["가상 원목"],"exact":true})
}
fn logs() -> Value {
    json!({"Results":[{"Query":"\"가상 원목\"","Matched":true,"Rows":[
        {"DisplayName":"가상 원목","InStock":true,"MinUnitPrice":"12","Favorite":true,"other":"omit"}
    ]}]})
}
fn levels() -> Value {
    json!({"DisplayName":"가상 원목","MinAskUnitPrice":13,"MaxAskUnitPrice":90,
        "PriceTiers":[{"UnitPrice":13,"Count":4},{"UnitPrice":17,"Count":2}]})
}
fn db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    initialize(&db).unwrap();
    db
}

#[test]
fn market_descriptors_are_never_diagnostic_bundle_reads() {
    let catalog = Catalog::parse(&manifest());
    assert!(catalog.market_revision(PRICES).is_some());
    assert!(catalog.market_revision(DETAIL).is_some());
    assert!(catalog.reads.is_empty());
    assert_eq!(catalog.skipped.len(), 3);
    for (key, problem) in [
        ("isAction", json!(true)),
        ("name", json!("buy")),
        ("annotations", json!({"readOnlyHint":false})),
        ("Description", json!("Buy something")),
        ("OutputExample", json!("Rows")),
    ] {
        let mut v = manifest();
        v["commands"][0][key] = problem;
        assert!(
            Catalog::parse(&v).market_revision(PRICES).is_none(),
            "{key}"
        );
    }
    let mut v = manifest();
    v["commands"][2] = json!({"name":"GET_MARKET_PRICES"});
    assert!(Catalog::parse(&v).market_revision(PRICES).is_none());
}

#[tokio::test]
async fn invalid_inputs_are_rejected_before_starting_any_process() {
    let cli = engine(vec![]);
    for v in [
        json!({"names":["목"]}),
        json!({"names":["x\"y"]}),
        json!({"names":[]}),
        json!({"names":["가상 원목"," 가상 원목"],"exact":true}),
        json!({"names":["가상 원목"],"command":"buy"}),
        json!({"names":["가상 원목"],"args":[]}),
        json!({"favorites":true}),
    ] {
        assert!(cli.market_prices(&v).await.is_err(), "{v}");
    }
    let db = db();
    let fake = json!({"id":"a".repeat(64)});
    assert!(entry(&db, &fake).is_err());
    assert!(entry(&db, &json!({"id":"a".repeat(64),"name":"other"})).is_err());
}

#[tokio::test]
async fn official_query_and_tiers_survive_restart_and_full_refresh_discards_old_tiers() {
    let cli = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, manifest()),
        (PRICES_CALL, 4, Value::Null),
        ("capabilities", 0, manifest()),
        (
            PRICES_CALL,
            0,
            json!({"Command":PRICES,"Body":logs().to_string()}),
        ),
        ("status", 0, Value::Null),
        (DETAIL_CALL, 0, json!({"result":levels()})),
    ]);
    let report = cli.market_prices(&query()).await.unwrap();
    assert_eq!(cli.status()["market_ready"], true);
    assert_eq!(cli.status()["market_detail_ready"], true);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("test.db");
    let db = Connection::open(&path).unwrap();
    initialize(&db).unwrap();
    save(&db, &report).unwrap();
    let quote = &report["entries"][0];
    let row = &quote["rows"][0];
    assert_eq!(row["unit_price"], 12);
    assert_eq!(row["in_stock"], true);
    assert!(row["tiers"].as_array().unwrap().is_empty());
    assert!(!report.to_string().contains("Favorite"));
    assert!(!report.to_string().contains("omit"));
    chrono::DateTime::parse_from_rfc3339(quote["checked_at"].as_str().unwrap()).unwrap();
    let selected = entry(&db, &json!({"id":row["id"]})).unwrap();
    let detail = cli.market_detail(&selected).await.unwrap();
    save(&db, &detail).unwrap();
    drop(db);
    let db = Connection::open(&path).unwrap();
    initialize(&db).unwrap();
    assert_eq!(read(&db).unwrap(), detail);
    let updated = &detail["entries"][0]["rows"][0];
    assert_eq!(updated["unit_price"], 13);
    assert_eq!(
        updated["tiers"],
        json!([{"unit_price":13,"qty":4},{"unit_price":17,"qty":2}])
    );
    assert!(updated["detail_at"].is_string());
    let input = Search::parse(&query()).unwrap();
    let fresh = quotes::prices(&input, &logs(), "new").unwrap();
    save(&db, &fresh).unwrap();
    assert_eq!(read(&db).unwrap(), fresh);
}

#[test]
fn exact_multi_name_search_keeps_no_match_distinct_from_sold_out_and_rejects_partial_results() {
    let input = Search::parse(&json!({"names":["원목","양털","철광석"],"exact":true})).unwrap();
    assert_eq!(
        input.body(),
        json!({"names":["\"원목\"","\"양털\"","\"철광석\""]})
    );
    let mut raw = json!({"Results":[
        {"Query":"철광석","Matched":true,"Rows":[{"DisplayName":"철광석","InStock":true,"MinUnitPrice":22}]},
        {"Query":"\"원목\"","Matched":true,"Rows":[{"DisplayName":"원목","InStock":false}]},
        {"Query":"양털","Matched":false}
    ]});
    let report = quotes::prices(&input, &raw, "now").unwrap();
    let rows = report["entries"].as_array().unwrap();
    let by_name = |name: &str| rows.iter().find(|e| e["name"] == name).unwrap();
    assert_eq!(by_name("철광석")["rows"][0]["unit_price"], 22);
    assert_eq!(by_name("원목")["matched"], true);
    assert_eq!(by_name("원목")["rows"][0]["in_stock"], false);
    assert!(by_name("원목")["rows"][0]["unit_price"].is_null());
    assert_eq!(by_name("양털")["matched"], false);
    assert_eq!(by_name("양털")["rows"], json!([]));
    let db = db();
    save(&db, &report).unwrap();
    assert_eq!(read(&db).unwrap()["entries"].as_array().unwrap().len(), 3);
    for (field, error) in [
        ("DisplayName", json!("다른 철광석")),
        ("MinUnitPrice", json!(-3)),
        ("MinUnitPrice", Value::Null),
        ("InStock", json!(false)),
    ] {
        let mut bad = raw.clone();
        bad["Results"][0]["Rows"][0][field] = error;
        assert!(quotes::prices(&input, &bad, "now").is_err());
    }
    raw["Results"].as_array_mut().unwrap().pop();
    assert!(quotes::prices(&input, &raw, "now").is_err());
}

#[test]
fn partial_names_keep_variants_distinct_and_detail_cannot_price_a_different_variant() {
    let input = Search::parse(&json!({"names":["ㅇㅁ"]})).unwrap();
    assert_eq!(input.body(), json!({"names":["ㅇㅁ"]}));
    let report = quotes::prices(&input,&json!({"Results":[{"Query":"ㅇㅁ","Matched":true,"Rows":[
        {"DisplayName":"가상 원목","InStock":true,"MinUnitPrice":10},
        {"DisplayName":"가상 원목","InStock":true,"MinUnitPrice":90,"Star":2,"Rarity":"희귀","Season":"겨울"},
        {"DisplayName":"다른 원목","InStock":false}
    ]}]}),"now").unwrap();
    let db = db();
    save(&db, &report).unwrap();
    let variants = &report["entries"][0]["rows"];
    assert_ne!(variants[0]["id"], variants[1]["id"]);
    let plain = entry(&db, &json!({"id":variants[0]["id"]})).unwrap();
    assert_eq!(
        quotes::detail_body(&plain).unwrap(),
        json!({"displayName":"가상 원목","star":0})
    );
    let rare = entry(&db, &json!({"id":variants[1]["id"]})).unwrap();
    assert_eq!(
        quotes::detail_body(&rare).unwrap(),
        json!({"displayName":"가상 원목","star":2,"rarity":"희귀","season":"겨울"})
    );
    assert!(quotes::detail(&rare, &levels(), "now").is_err());
    let refreshed = quotes::detail(
        &plain,
        &json!({"DisplayName":"가상 원목","PriceTiers":[]}),
        "new",
    )
    .unwrap();
    assert_eq!(refreshed["entries"][0]["rows"][0]["in_stock"], false);
    assert_eq!(refreshed["entries"][0]["rows"][1], variants[1]);
}

#[test]
fn inconsistent_levels_and_incomplete_transfers_do_not_overwrite_prices() {
    let db = db();
    let report = quotes::prices(&Search::parse(&query()).unwrap(), &logs(), "now").unwrap();
    save(&db, &report).unwrap();
    let entry = entry(&db, &json!({"id":report["entries"][0]["rows"][0]["id"]})).unwrap();
    for (pointer, bad) in [
        ("/DisplayName", json!("다른 원목")),
        ("/MinAskUnitPrice", json!(12)),
        ("/PriceTiers/0/Count", json!(0)),
        ("/PriceTiers/1/UnitPrice", json!(11)),
        ("/MaxAskUnitPrice", json!(16)),
        ("/PriceTiers", json!([])),
    ] {
        let mut v = levels();
        *v.pointer_mut(pointer).unwrap() = bad;
        assert!(quotes::detail(&entry, &v, "later").is_err());
    }
    let mut invalid = report.clone();
    invalid["entries"][0]["checked_at"] = json!("later");
    invalid["entries"].as_array_mut().unwrap().push(Value::Null);
    assert!(save(&db, &invalid).is_err());
    assert_eq!(read(&db).unwrap(), report);
    assert!(windows::extract(json!({"data":logs(),"partial":true}), PRICES).is_err());
    assert!(windows::extract(json!({"Command":PRICES,"data":levels()}), DETAIL).is_err());
}

#[tokio::test]
async fn changed_descriptors_are_not_retried_and_disconnect_invalidates_capability() {
    let mut changed = manifest();
    changed["commands"][0]["BodyExample"] = json!("different");
    let cli = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, manifest()),
        (PRICES_CALL, 4, Value::Null),
        ("capabilities", 0, changed),
        ("status", 0, Value::Null),
        (PRICES_CALL, 2, json!({"error":{"code":"market_locked"}})),
        ("status", 0, Value::Null),
        (PRICES_CALL, 5, json!({"connectorEnabled":false})),
    ]);
    assert!(cli
        .market_prices(&query())
        .await
        .unwrap_err()
        .contains("명세"));
    assert!(cli
        .market_prices(&query())
        .await
        .unwrap_err()
        .contains("개방"));
    assert!(cli.market_prices(&query()).await.is_err());
    assert_eq!(cli.status()["market_ready"], false);
    assert_eq!(cli.status()["state"], "connector_off");
}
