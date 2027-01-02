//! In-process HTTP tests. These use real middleware and SQLite, without binding a socket.
use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    response::Response,
    Router,
};
use erin_notebook::{http::router, inventory};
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
    inventory::initialize(&db).unwrap();
    erin_notebook::stats::initialize(&db).unwrap();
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

#[tokio::test]
async fn rates_preview_apply_revisions_and_atomic_rejection() {
    let (_dir, api, _) = app();
    let target = json!({"activity":"가상 채집","item":"가상 원목","percent":7.5});
    let history = || post("/api/stats/rate-history", &target);
    let start = ok(&api, post("/api/stats/rate", &target)).await;
    assert_eq!(start["summary"][0]["sample_count"], 0);
    assert!(start["summary"][0]["yield_per_attempt"].is_null());
    let csv="\u{feff}활동,아이템,공식 확률(%),출처,적용일\r\n가상 채집,가상 원목,20%,\"예시, 첫 장\",2026-05-06\r\n가상 채집,가상 가지,0,,";
    let load = |text: &str, apply| post("/api/stats/import", &json!({"text":text,"apply":apply}));
    let preview = ok(&api, load(csv, false)).await;
    assert_eq!(preview["rates"][0]["change"], "update");
    assert_eq!(preview["rates"][1]["change"], "add");
    assert_eq!(
        ok(&api, history()).await["history"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let bad = format!("{csv}\r\n가상 채집,예시 도구,125%,,");
    assert_eq!(send(&api, load(&bad, true)).await.status(), 422);
    assert_eq!(ok(&api, post("/api/stats/read", &json!({}))).await, start);
    let end = ok(&api, load(csv, true)).await;
    assert_eq!(end["summary"].as_array().unwrap().len(), 2);
    assert_eq!(ok(&api, load(csv, false)).await["rates"], json!([]));
    let tsv = "활동\t아이템\t공식 확률(%)\n가상 채집\t가상 원목\t21";
    ok(&api, load(tsv, true)).await;
    let rows = ok(&api, history()).await;
    assert_eq!(rows["history"][0]["percent"], 21.0);
    assert_eq!(rows["history"][1]["source"], "예시, 첫 장");
    assert_eq!(rows["history"][1]["effective_date"], "2026-05-06");
    assert_eq!(rows["history"][2]["percent"], 7.5);
    assert_eq!(
        send(&api, post("/api/stats/delete", &target))
            .await
            .status(),
        404
    );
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
async fn drop_intervals_are_rechecked_on_write_and_reusable_after_cancel() {
    let (_dir, api, _) = app();
    for (day, places) in [
        (4, json!({"bag":place(6)})),
        (3, json!({"shared":place(2)})),
        (2, json!({"bag":place(10)})),
        (1, json!({"bag":place(20),"shared":{"complete":false}})),
    ] {
        ok(
            &api,
            post("/api/sync", &stock_sample("가상 하나", day, places)),
        )
        .await;
    }
    let delta = |a, b| {
        post(
            "/api/stats/delta",
            &json!({"character_id":1,"before_run":a,"after_run":b}),
        )
    };
    for (a, b) in [(1, 2), (3, 1), (3, 3), (1, 4)] {
        assert_eq!(send(&api, delta(a, b)).await.status(), 422);
    }
    let diff = ok(&api, delta(1, 3)).await;
    assert_eq!(
        diff["changed"],
        json!([{"item":"가상 원목","before":6,"after":10,"change":4}])
    );
    let mut data = json!({"character_id":1,"before_run":1,"after_run":3,
        "item":"가상 원목","activity":"가상 채집","attempts":6,"quantity":3,"successes":2});
    let observe = |d: &Value| post("/api/stats/observe", d);
    assert_eq!(ok(&api, post("/api/stats/delta", &data)).await["change"], 4);
    assert_eq!(send(&api, observe(&data)).await.status(), 422);
    data["confirmed"] = true.into();
    data["after_run"] = 2.into();
    assert_eq!(send(&api, observe(&data)).await.status(), 422);
    data["after_run"] = 3.into();
    let first = ok(&api, observe(&data)).await;
    let row = &first["observations"][0];
    assert_eq!(row["raw_change"], 4);
    assert_eq!(row["quantity"], 3);
    assert_eq!(send(&api, observe(&data)).await.status(), 422);
    let mut other = data.clone();
    other["item"] = "가상 가지".into();
    other["quantity"] = 0.into();
    other["successes"] = 0.into();
    other["attempts"] = 7.into();
    assert_eq!(send(&api, observe(&other)).await.status(), 422);
    other["attempts"] = 6.into();
    ok(&api, observe(&other)).await;
    let cancel = || {
        post(
            "/api/stats/cancel",
            &json!({"character_id":1,"observation_id":row["id"]}),
        )
    };
    let after = ok(&api, cancel()).await;
    assert_eq!(after["observations"].as_array().unwrap().len(), 1);
    assert_eq!(send(&api, cancel()).await.status(), 422);
    let redo = ok(&api, observe(&data)).await;
    assert_ne!(redo["observations"][0]["id"], row["id"]);
    assert_eq!(redo["observations"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn drop_scope_controls_incomplete_success_counts_and_wilson_interval() {
    let (_dir, api, _) = app();
    for actor in ["가상 하나", "가상 둘"] {
        ok(
            &api,
            post(
                "/api/sync",
                &stock_sample(actor, 1, json!({"bag":place(1)})),
            ),
        )
        .await;
    }
    let mut input = json!({"activity":"가상 채집","condition":"예시 도구","item":"가상 원목",
        "percent":50,"character_id":1,"attempts":10,"quantity":15,"successes":5});
    ok(&api, post("/api/stats/rate", &input)).await;
    let a = ok(&api, post("/api/stats/observe", &input)).await;
    let stats = &a["summary"][0];
    assert_eq!(stats["within_ci"], true);
    assert_eq!(stats["success_percent"], 50.0);
    assert_eq!(stats["yield_per_attempt"], 1.5);
    assert!((stats["ci_low_percent"].as_f64().unwrap() - 23.6593).abs() < 0.0001);
    input["character_id"] = 2.into();
    input["successes"] = Value::Null;
    input["scope"] = "all".into();
    let b = ok(&api, post("/api/stats/observe", &input)).await;
    assert_eq!(b["summary"][0]["attempts"], 20);
    assert_eq!(b["summary"][0]["sample_count"], 2);
    for key in [
        "successes",
        "success_percent",
        "ci_low_percent",
        "ci_high_percent",
        "within_ci",
    ] {
        assert_eq!(b["summary"][0].get(key), Some(&Value::Null));
    }
    assert_eq!(b["observations"][0]["server"], "가상 서버");
    assert_eq!(b["observations"][0]["character"], "가상 둘");
    assert_eq!(b["observations"][0]["account"], "연습");
    let selected = post("/api/stats/read", &json!({"character_id":1}));
    assert_eq!(ok(&api, selected).await, a);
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
