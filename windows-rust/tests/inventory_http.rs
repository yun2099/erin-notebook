//! In-process HTTP tests. These use real middleware and SQLite, without binding a socket.
use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    response::Response,
    Router,
};
use erin_notebook::{http::router, initialize_database, inventory};
use rusqlite::Connection;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::sync::watch;
use tower::ServiceExt;

const HOST: &str = "127.0.0.1:49101";

fn app() -> (TempDir, Router, watch::Receiver<bool>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("테스트.sqlite3");
    let db = Connection::open(&path).unwrap();
    initialize_database(&db).unwrap();
    let (tx, rx) = watch::channel(false);
    (dir, router(path, 49101, tx), rx)
}

fn post(path: &str, data: &Value) -> Request<Body> {
    Request::post(path)
        .header("host", HOST)
        .header("content-type", "application/json; charset=utf-8")
        .body(Body::from(data.to_string()))
        .unwrap()
}

fn get(path: &str) -> Request<Body> {
    Request::get(path)
        .header("host", HOST)
        .body(Body::empty())
        .unwrap()
}

async fn send(app: &Router, req: Request<Body>) -> Response {
    app.clone().oneshot(req).await.unwrap()
}

async fn ok(app: &Router, req: Request<Body>) -> Value {
    let res = send(app, req).await;
    let status = res.status();
    let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    assert_eq!(status, StatusCode::OK, "{bytes:?}");
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn json_preview_sync_retry_and_partial_history() {
    let (_dir, api, _) = app();
    let mut payload = json!({
        "account":"시험", "server":"예시", "character":"테스터", "request_id":"one",
        "locations":{"bag":{"complete":true,"items":[{"name":"양털","qty":7}]}}
    });
    let preview = ok(&api, post("/api/sync/preview", &payload)).await;
    let session = ok(&api, get("/api/session")).await;
    assert!(session["latest"].is_null());
    assert_eq!(session["direct"], false);
    let result = ok(&api, post("/api/sync", &preview)).await;
    assert_eq!(result, json!({"character_id":1,"run_id":1,"status":"ok"}));
    assert_eq!(ok(&api, post("/api/sync", &payload)).await, result);
    payload["request_id"] = json!("two");
    payload["locations"]["bag"]["items"][0]["qty"] = json!(-1);
    assert_eq!(send(&api, post("/api/sync", &payload)).await.status(), 422);
    payload["locations"] = json!({
        "bag":{"complete":false,"error":"조회 중단"}, "shared":{"complete":true,"items":[]}
    });
    assert_eq!(
        ok(&api, post("/api/sync", &payload)).await["status"],
        "partial"
    );
    let history = ok(&api, get("/api/history?character_id=1")).await;
    assert_eq!(history.as_array().unwrap().len(), 2);
    assert_eq!(history[0]["locations"]["bag"]["error"], "조회 중단");
    let stock = ok(&api, get("/api/inventory?character_id=1")).await;
    assert_eq!(stock["locations"]["bag"]["run_id"], 1);
    assert_eq!(stock["rows"][0]["subtotal"], 7);
    assert!(stock["rows"][0]["total"].is_null());
    let before = ok(&api, get("/api/inventory?character_id=1&run_id=1")).await;
    assert_eq!(before["locations"]["shared"]["status"], "missing");
}

#[tokio::test]
async fn spreadsheet_preview_download_and_reimport() {
    let (_dir, api, _) = app();
    let mut sheet = json!({
        "account":"시험","server":"예시","character":"테스터",
        "text":"아이템명\t가방\t개인보관함\t공용보관함\r\n철광석\t7\t2\t1"
    });
    let preview = ok(&api, post("/api/sync/csv", &sheet)).await;
    assert!(ok(&api, get("/api/session")).await["latest"].is_null());
    ok(&api, post("/api/sync", &preview)).await;
    let export = send(&api, get("/api/inventory.csv?character_id=1")).await;
    assert_eq!(export.status(), 200);
    assert!(export.headers()["content-disposition"]
        .to_str()
        .unwrap()
        .contains("inventory.csv"));
    let csv = to_bytes(export.into_body(), 4096).await.unwrap();
    assert!(csv.starts_with(&[0xef, 0xbb, 0xbf]) && csv.ends_with(b"\r\n"));
    sheet["text"] = json!(std::str::from_utf8(&csv).unwrap());
    let restored = ok(&api, post("/api/sync/csv", &sheet)).await;
    assert_eq!(restored["source"], "csv");
    ok(&api, post("/api/sync", &restored)).await;
    let current = ok(&api, get("/api/inventory?character_id=1")).await;
    assert_eq!(current["rows"][0]["name"], "철광석");
    assert_eq!(current["rows"][0]["total"], 10);
}

#[tokio::test]
async fn only_local_json_can_signal_shutdown() {
    let (_dir, api, stop) = app();
    let shutdown = || post("/api/shutdown", &json!({}));
    for (header, value, status) in [
        ("host", "other.invalid:49101", 403),
        ("origin", "http://127.0.0.1:49102", 403),
        ("content-type", "text/plain", 415),
    ] {
        let mut req = shutdown();
        req.headers_mut().insert(header, value.parse().unwrap());
        assert_eq!(send(&api, req).await.status(), status);
        assert!(!*stop.borrow());
    }
    let mut req = shutdown();
    req.headers_mut()
        .insert("origin", "http://127.0.0.1:49101".parse().unwrap());
    assert_eq!(ok(&api, req).await["status"], "stopping");
    assert!(*stop.borrow());
}

fn stock_sample(actor: &str, days_ago: i64, places: Value) -> Value {
    let at = chrono::Utc::now() - chrono::TimeDelta::days(days_ago);
    json!({"account":"연습","server":"가상 서버","character":actor,
        "captured_at":at.to_rfc3339(),"locations":places})
}

fn place(qty: i64) -> Value {
    json!({"complete":true,"items":[{"name":"가상 원목","qty":qty}]})
}

#[tokio::test]
async fn trends_carry_prior_stock_share_only_storage_and_filter_gold() {
    let (dir, api, _) = app();
    let mut db = Connection::open(dir.path().join("테스트.sqlite3")).unwrap();
    for (actor, day, places, gold) in [
        (
            "가상 하나",
            20,
            json!({"bag":place(6),"personal":place(4)}),
            5,
        ),
        (
            "가상 둘",
            5,
            json!({"shared":place(3),"bag":place(80)}),
            999,
        ),
        ("가상 하나", 4, json!({"bag":place(10)}), 90),
        ("가상 하나", 1, json!({"bag":place(0)}), 70),
    ] {
        inventory::sync_with_gold(&mut db, &stock_sample(actor, day, places), Some(gold)).unwrap();
    }
    let url = "/api/trends?character_id=1&days=7";
    let all = ok(&api, get(url)).await;
    assert_eq!(all["items"], json!(["가상 원목"]));
    assert!(all["item"].is_null());
    assert_eq!(all["gold"]["count"], 2);
    assert_eq!(all["gold"]["net_change"], -20);
    let by_id = ok(&api, get(&format!("{url}&item_id=1"))).await;
    let item = &by_id["item"];
    assert_eq!(item["points"][0]["total"], 13);
    assert_eq!(item["max"], 17);
    assert_eq!(item["latest"], 7);
    assert_eq!(item["net_change"], -6);
    let by_name = ok(
        &api,
        get(&format!("{url}&item=%EA%B0%80%EC%83%81+%EC%9B%90%EB%AA%A9")),
    )
    .await;
    assert_eq!(by_name["item"]["points"], item["points"]);
    for query in [
        "days=0",
        "days=3651",
        "days=-1",
        "item_id=999",
        "item_id=1&item=x",
    ] {
        assert_eq!(
            send(&api, get(&format!("/api/trends?character_id=1&{query}")))
                .await
                .status(),
            422
        );
    }
}

const LEGACY_TABLES: [&str; 10] = [
    "recipe_edits",
    "merchant_offers",
    "merchant_usage",
    "merchant_cancellations",
    "merchant_reset",
    "activities",
    "official_rates",
    "observations",
    "observation_items",
    "observation_cancellations",
];

#[tokio::test]
async fn new_database_omits_retired_features_and_unknown_routes_are_not_found() {
    let (dir, api, _) = app();
    let db = Connection::open(dir.path().join("테스트.sqlite3")).unwrap();
    for name in LEGACY_TABLES {
        assert!(!db.table_exists(None, name).unwrap(), "{name}");
    }
    assert_eq!(ok(&api, get("/api/market")).await, json!({"entries":[]}));
    assert_eq!(ok(&api, get("/api/recipes")).await, json!({"recipes":[]}));
    for path in [
        "/api/stats/read",
        "/api/stats/observe",
        "/api/merchant/read",
        "/api/merchant/record",
        "/api/recipes/save",
        "/api/recipes/import",
        "/api/recipes/remove",
    ] {
        for req in [
            post(path, &json!({})),
            get(path),
            Request::post(path)
                .header("host", HOST)
                .body(Body::empty())
                .unwrap(),
        ] {
            assert_eq!(
                send(&api, req).await.status(),
                StatusCode::NOT_FOUND,
                "{path}"
            );
        }
    }
    for path in [
        "stats.js",
        "stats-forms.js",
        "stats.css",
        "merchant.js",
        "supply.js",
        "supply.css",
    ] {
        assert_eq!(
            send(&api, get(&format!("/static/{path}"))).await.status(),
            404,
            "{path}"
        );
    }
    for path in [
        "chart.js",
        "chart.css",
        "market-page.js",
        "market.css",
        "planner.js",
        "recipes.js",
    ] {
        assert_eq!(
            send(&api, get(&format!("/static/{path}"))).await.status(),
            200,
            "{path}"
        );
    }
}

// Compare all persisted columns, including the old settings and cancelled rows.
fn legacy_contents(db: &Connection) -> Vec<Vec<Vec<rusqlite::types::Value>>> {
    LEGACY_TABLES
        .iter()
        .map(|name| {
            let mut stmt = db
                .prepare(&format!("SELECT * FROM {name} ORDER BY 1,2"))
                .unwrap();
            let columns = stmt.column_count();
            let rows = stmt
                .query_map([], |row| {
                    (0..columns)
                        .map(|i| row.get(i))
                        .collect::<rusqlite::Result<Vec<_>>>()
                })
                .unwrap();
            let records = rows.collect::<rusqlite::Result<Vec<_>>>().unwrap();
            assert!(!records.is_empty(), "{name}");
            records
        })
        .collect()
}

#[tokio::test]
async fn reopening_v050_preserves_old_rows_and_active_caches_through_sync() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v050.sqlite3");
    let before = {
        let mut db = Connection::open(&path).unwrap();
        initialize_database(&db).unwrap();
        let mut data = stock_sample(
            "가상 하나",
            2,
            json!({"bag":place(4),"personal":place(2),"shared":place(1)}),
        );
        data["source"] = "cli".into();
        inventory::sync_with_gold(&mut db, &data, Some(1400)).unwrap();
        db.execute_batch(
            r#"
            INSERT INTO master_items VALUES ('craft','가상 판자','null','2025-02-01T00:00:00Z',
                '{"DisplayName":"가상 판자","ProducedPerCraft":2,"Craftable":true,"SuccessRate":95,
                "Ingredients":[{"DisplayName":"가상 원목","Required":5,"Owned":7}]}');
            INSERT INTO market_cache VALUES ('가상 원목','2025-02-01T00:00:00Z',
                '[{"in_stock":true,"unit_price":120,"tiers":[{"unit_price":120,"qty":3}]}]');
        "#,
        )
        .unwrap();
        db.execute_batch(include_str!("fixtures/v0_5_0.sql"))
            .unwrap();
        legacy_contents(&db)
    };
    let db = Connection::open(&path).unwrap();
    initialize_database(&db).unwrap();
    let (stop, _) = watch::channel(false);
    let api = router(path, 49101, stop);
    let market = ok(&api, get("/api/market")).await;
    assert_eq!(market["entries"][0]["rows"][0]["tiers"][0]["qty"], 3);
    let master = ok(&api, get("/api/master")).await;
    assert_eq!(master["craft"]["count"], 1);
    let list = ok(&api, get("/api/recipes")).await;
    let entries = list["recipes"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["yield_qty"], 2);
    let stock = ok(&api, get("/api/inventory?character_id=1")).await;
    assert_eq!(stock["gold"], 1400);
    assert_eq!(stock["rows"][0]["total"], 7);
    let request = json!({"character_id":1,"qty":4,"recipe_id":entries[0]["id"]});
    let plan = ok(&api, post("/api/plan", &request)).await;
    assert_eq!(
        plan["raw"],
        json!([{"name":"가상 원목","needed":10,"used":7,"missing":3}])
    );
    assert_eq!(plan["steps"][0]["batches"], 2);
    for field in ["work_sec", "elapsed_sec", "times", "schedule"] {
        assert!(plan.get(field).is_none(), "{field}");
    }
    let bad = json!({"name":"가상 판자","qty":1,"slots":3});
    assert_eq!(send(&api, post("/api/plan", &bad)).await.status(), 422);
    assert_eq!(ok(&api, get("/api/inventory?character_id=1")).await, stock);

    let data = stock_sample("가상 하나", 1, json!({"bag":place(9)}));
    ok(&api, post("/api/sync", &data)).await;
    let trends = ok(&api, get("/api/trends?character_id=1&item_id=1")).await;
    assert_eq!(trends["item"]["latest"], 12);
    assert_eq!(trends["gold"]["latest"], 1400);
    assert_eq!(
        ok(&api, post("/api/plan", &request)).await["raw"],
        json!([])
    );
    assert_eq!(ok(&api, get("/api/master")).await, master);
    assert_eq!(ok(&api, get("/api/market")).await, market);
    assert_eq!(
        ok(&api, get("/api/inventory?character_id=1&run_id=1")).await["rows"],
        stock["rows"]
    );
    assert_eq!(legacy_contents(&db), before);
    assert!(!db
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .exists([])
        .unwrap());
}
