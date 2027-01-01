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
    inventory::initialize(&Connection::open(&path).unwrap()).unwrap();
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
