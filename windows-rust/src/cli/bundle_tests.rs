//! All names and responses in these tests are synthetic.
use super::{
    catalog::{Catalog, Selection},
    tests::engine,
};
use serde_json::{json, Value};

fn selection(raw: &Value) -> Selection {
    let cat = Catalog::parse(raw);
    Selection {
        revision: cat.overview()["revision"].as_str().unwrap().to_owned(),
        ids: cat.reads.into_iter().map(|c| c.id).collect(),
    }
}

#[test]
fn recognizes_explicit_reads_across_topics_and_known_containers() {
    let raw = json!({"data":{"commands":[
        {"name":"get_inventory","readOnly":true},
        {"command":"get_personal_storage","access":"read"},
        {"name":"shared-storage.list","annotations":{"readOnlyHint":true}},
        {"name":"getCharacterInfo","type":"query"},
        {"name":"get_gold","read_only":true,"args":[{"name":"limit","optional":true}]},
        {"name":"list_processing_recipes","kind":"query","parameters":{"type":"object","properties":{"filter":{"type":"string"}}}},
        {"name":"get_processing_status","metadata":{"isReadOnly":true}},
        {"name":"get_barter_list","permissions":["read"]},
        {"name":"get_gold_shop","mode":"read-only"}
    ], "queries":{"get_wallet":{}}, "readOnlyCommands":["bag"],
       "examples":{"commands":[{"name":"get_bank","readOnly":true}]}
    }});
    let cat = Catalog::parse(&raw);
    assert_eq!(cat.reads.len(), 11, "{:?}", cat.skipped);
    assert!(cat.skipped.is_empty());
    let overview = cat.overview();
    assert_eq!(overview["groups"].as_array().unwrap().len(), 8);
    assert_eq!(cat.select(&selection(&raw)).unwrap().len(), 11);
}

#[test]
fn rejects_actions_even_with_query_annotations_and_excludes_ambiguous_inputs() {
    let mut commands: Vec<_> = [
        "gather",
        "craft",
        "start_crafting",
        "register_processing",
        "move",
        "use_item",
        "buy",
        "shop.purchase",
        "barter",
        "exchange",
        "exchange_all",
        "barter_all",
        "get_inventory --all",
        "get_inventory;move",
        "unknown",
        "inventory.sort",
        "get_bag_and_use",
        "get_recipes_and_craft",
        "claim",
        "--shop",
        "sell",
        "trade",
        "equip",
        "delete",
    ]
    .map(|name| json!({"name":name,"readOnly":true}))
    .into();
    commands.extend([
        json!({"name":"get_bag","description":"read only"}),
        json!({"name":"get_personal_storage","kind":"query","annotations":{"readOnlyHint":false}}),
        json!({"name":"get_shared_storage","readOnly":true,"metadata":{"action":true}}),
        json!({"name":"get_gold","readOnly":true,"type":"action"}),
        json!({"name":"get_shop","readOnly":true,"permissions":["read","write"]}),
        json!({"name":"list_recipes","readOnly":true,"inputSchema":{"required":["id"]}}),
        json!({"name":"get_currency","readOnly":true,"args":[{"optional":true,"required":true}]}),
        json!({"name":"get_wallet","readOnly":true,"arguments":["id"]}),
        json!({"name":"get_processing_status","readOnly":true,"parameters":{"oneOf":[]}}),
        json!({"name":"get_warehouse","readOnly":true,"command":"move"}),
        json!({"name":"get_character","readOnly":true,"requiresConfirmation":true}),
        json!({"name":"get_barter_list","readOnly":true,"destructive":true}),
        json!({"name":"list_gold_shops","access":"read","flags":["write"]}),
        json!({"name":"get_items","readOnly":true}),
        json!({"name":"get-items","readOnly":false}),
    ]);
    let raw = json!({"commands":commands,
        "actions":[{"queries":["list_shops"]},{"name":"get_storage","readOnly":true}],
        "queries":[{"name":"get_recipes","isWrite":true}],
        "tools":[{"name":"shop","type":"action","commands":[{"name":"get_shop_items","readOnly":true}]}]
    });
    let cat = Catalog::parse(&raw);
    assert!(cat.reads.is_empty(), "{:?}", cat.overview());
    assert_eq!(cat.skipped.len(), commands.len() + 4);
    assert!(cat.skipped.iter().all(|v| v["reason"].is_string()));
}

#[tokio::test]
async fn only_selected_reads_run_and_complete_responses_survive_errors() {
    let caps = json!({"commands":{"get_bag":{"isReadOnly":true},"get_shop":{"kind":"query"},
        "get_gold":{"readOnly":true},"get_barter_list":{"kind":"query"},"move":{"kind":"action"}}});
    let stock: Value = serde_json::from_str(
        r#"{"rows":[{"name":"옷감","id":18446744073709551617001},2,3,4,5],"next":"A"}"#,
    )
    .unwrap();
    let app = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("get_bag", 0, stock.clone()),
        ("get_gold", 7, json!({"error":{"code":7}})),
        ("get_shop", 0, json!([{"price":123}])),
    ]);
    app.check().await;
    let mut pick = selection(&caps);
    pick.ids.remove(1);
    let file = app.bundle(&pick).await.unwrap();
    assert_eq!(file["capabilities"], caps);
    assert_eq!(file["selected"], json!(["get_bag", "get_gold", "get_shop"]));
    assert_eq!(file["results"][0]["response"], stock);
    assert!(file.to_string().contains("18446744073709551617001"));
    assert_eq!(file["results"][1]["ok"], false);
    assert_eq!(file["results"][1]["response"]["error"]["code"], 7);
    assert_eq!(file["results"][2]["response"][0]["price"], 123);
    assert_eq!(file["skipped"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn rejects_invalid_mixed_and_duplicate_identifiers_before_invocation_and_checks_for_changes()
{
    let caps = json!({"queries":["get_inventory"]});
    let app = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("status", 0, Value::Null),
        ("capabilities", 0, json!({"actions":["get_inventory"]})),
    ]);
    app.check().await;
    let mut pick = selection(&caps);
    let id = pick.ids[0].clone();
    for invalid in ["get_inventory".to_owned(), "use_item".to_owned(), id] {
        pick.ids.push(invalid);
        assert!(app.bundle(&pick).await.is_err());
        pick.ids.pop();
    }
    assert!(app.bundle(&pick).await.is_err());
    assert_eq!(app.overview().unwrap()["groups"], json!([]));
}

#[tokio::test]
async fn unknown_manifest_and_empty_selection_still_export_capabilities_only() {
    for caps in [
        json!({"unknown":{"commands":["get_bag"]}}),
        json!({"queries":["get_inventory"]}),
    ] {
        let app = engine(vec![
            ("status", 0, Value::Null),
            ("capabilities", 0, caps.clone()),
            ("status", 0, Value::Null),
            ("capabilities", 0, caps.clone()),
        ]);
        app.check().await;
        let mut pick = selection(&caps);
        pick.ids.clear();
        let file = app.bundle(&pick).await.unwrap();
        assert_eq!(file["capabilities"], caps);
        assert_eq!(file["results"], json!([]));
    }
}

#[tokio::test]
async fn retry_only_after_revalidation_and_keep_completed_responses_after_disconnect() {
    let caps = json!({"queries":["get_bag","get_gold","get_shop"]});
    let app = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("get_bag", 4, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("get_bag", 0, json!({"items":[]})),
        ("get_gold", 5, json!({"gameRunning":false})),
    ]);
    app.check().await;
    let file = app.bundle(&selection(&caps)).await.unwrap();
    assert_eq!(file["results"][0]["retried"], true);
    assert_eq!(file["results"][0]["ok"], true);
    assert_eq!(file["results"][1]["exit_code"], 5);
    assert_eq!(file["skipped"][0]["name"], "get_shop");
    assert_eq!(app.status()["state"], "game_off");
}

#[tokio::test]
async fn never_retry_after_permissions_change() {
    let caps = json!({"queries":["get_bag","get_gold"]});
    let app = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("get_bag", 4, Value::Null),
        (
            "capabilities",
            0,
            json!({"actions":["get_bag"],"queries":["get_gold"]}),
        ),
    ]);
    app.check().await;
    let file = app.bundle(&selection(&caps)).await.unwrap();
    assert!(file["stopped_reason"].is_string());
    assert_eq!(file["results"][0]["ok"], false);
    assert_eq!(file["skipped"][0]["name"], "get_gold");
}

#[tokio::test]
async fn http_download_rejects_raw_command_fields_and_never_opens_a_database() {
    use axum::{
        body::{to_bytes, Body},
        http::Request,
    };
    use std::sync::Arc;
    use tower::ServiceExt;
    let caps = json!({"queries":["get_bag"],"actions":["use_item"]});
    let cli = Arc::new(engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("get_bag", 0, json!({"items":[]})),
    ]));
    cli.check().await;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("unused.db");
    let api = crate::http::router_with_cli(
        path.clone(),
        8011,
        tokio::sync::watch::channel(false).0,
        cli.clone(),
    );
    let pick = selection(&caps);
    let args = json!({"revision":pick.revision,"ids":pick.ids});
    let request = |body: &Value| {
        Request::post("/api/cli/bundle")
            .header("host", "127.0.0.1:8011")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    for key in ["command", "args", "exe"] {
        let mut bad = args.clone();
        bad[key] = json!("use_item");
        assert_eq!(
            api.clone().oneshot(request(&bad)).await.unwrap().status(),
            422
        );
    }
    {
        let _busy = cli.syncing.lock().await;
        assert_eq!(
            api.clone().oneshot(request(&args)).await.unwrap().status(),
            409
        );
    }
    let response = api.oneshot(request(&args)).await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.headers()["content-disposition"],
        r#"attachment; filename="cli-bundle.json""#
    );
    assert_eq!(response.headers()["cache-control"], "no-store");
    let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
    let file: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(file["capabilities"], caps);
    assert_eq!(file["results"][0]["response"], json!({"items":[]}));
    assert!(!path.exists());
}
