use super::*;
use std::collections::VecDeque;
use std::sync::Mutex as StdMutex;

pub(super) struct Mock {
    pub path: Option<PathBuf>,
    steps: StdMutex<VecDeque<(&'static str, Reply)>>,
}
impl Mock {
    pub fn invoke(&self, args: &[String]) -> Result<Reply, String> {
        let (expected, next) = self
            .steps
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected CLI invocation");
        // Tests specify one expected argv element per tab. JSON bodies never
        // contain literal tabs, and must arrive as a single argument.
        assert_eq!(args, expected.split('\t').collect::<Vec<_>>());
        Ok(next)
    }
}
pub(super) fn engine(rows: Vec<(&'static str, i32, Value)>) -> Engine {
    let steps = rows
        .into_iter()
        .map(|(k, code, v)| {
            (
                k,
                Reply {
                    code,
                    json: (!v.is_null()).then_some(v),
                },
            )
        })
        .collect();
    Engine {
        mock: Some(Mock {
            path: Some("fixture".into()),
            steps: StdMutex::new(steps),
        }),
        ..Engine::new()
    }
}

fn catalog() -> Value {
    // Synthetic descriptor and response, not a proposed game command.
    json!({"commands":[{
        "name":"get_inventory","readOnly":true, "inputSchema":{"type":"object"},
        "outputSchema":{"type":"object","properties":{
            "account":{"type":"string"},"character":{"type":"string"},"server":{"type":"string"},
            "locations":{"type":"object","properties":{"bag":{"properties":{
                "complete":{"type":"boolean"},
                "items":{"type":"array","items":{"properties":{"name":{"type":"string"},"qty":{"type":"integer"}}}}
            }}}}
        }}
    }]})
}

#[tokio::test]
async fn connection_and_capabilities_are_distinct_and_cache_resets_after_disconnect() {
    let caps = json!({"commands":[{"name":"unknown"}]});
    let app = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
        ("status", 0, Value::Null),
        ("status", 5, Value::Null),
        ("status", 0, Value::Null),
        ("capabilities", 0, caps.clone()),
    ]);
    let view = app.check().await;
    assert_eq!(view["state"], "connected");
    assert_eq!(view["inventory_ready"], false);
    assert!(app.read().await.is_err());
    assert_eq!(*app.capabilities().unwrap(), caps);
    assert_eq!(app.check().await["state"], "unavailable");
    assert!(app.capabilities().is_none());
    assert_eq!(app.check().await["capabilities_ready"], true);
    let mut missing = engine(vec![]);
    missing.mock.as_mut().unwrap().path = None;
    assert_eq!(missing.check().await["state"], "not_found");
}

#[test]
fn code_five_needs_positive_evidence_to_disambiguate() {
    assert_eq!(offline(None).state, "unavailable");
    assert_eq!(
        offline(Some(&json!({"reason":"other"}))).state,
        "unavailable"
    );
    assert_eq!(
        offline(Some(&json!({"error":{"code":"GAME_NOT_RUNNING"}}))).state,
        "game_off"
    );
    assert_eq!(
        offline(Some(&json!({"data":{"aiConnectorEnabled":false}}))).state,
        "connector_off"
    );
}

#[tokio::test]
async fn stale_schema_triggers_bounded_reload_for_status_capabilities_and_query() {
    let stock = json!({"account":"연습","character":"사람","server":"지역",
        "locations":{"bag":{"complete":true,"items":[{"name":"모래","qty":7}]}}});
    let app = engine(vec![
        ("status", 4, Value::Null),
        ("capabilities", 4, Value::Null),
        ("capabilities", 0, catalog()),
        ("status", 0, Value::Null),
        ("get_inventory", 4, Value::Null),
        ("capabilities", 0, catalog()),
        ("get_inventory", 0, stock),
    ]);
    let payload = app.read().await.unwrap();
    assert_eq!(payload["source"], "cli");
    assert_eq!(payload["locations"]["bag"]["items"][0]["qty"], 7);
    assert_eq!(app.status()["inventory_ready"], true);
    let app = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 4, Value::Null),
        ("capabilities", 4, Value::Null),
    ]);
    assert_eq!(app.check().await["capabilities_ready"], false);
}

#[tokio::test]
async fn stale_command_is_not_repeated_if_it_disappears() {
    let app = engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, catalog()),
        ("get_inventory", 4, Value::Null),
        ("capabilities", 0, json!({"commands":[]})),
    ]);
    assert!(app.read().await.is_err());
    assert_eq!(app.status()["inventory_ready"], false);
}

#[test]
fn rejects_unconfirmed_ambiguous_or_destructive_commands_and_partial_responses() {
    let mut data = catalog();
    let plan = Plan::select(&data).unwrap();
    assert!(plan
        .normalize(json!({"locations":{"bag":{"complete":false}}}), "")
        .is_err());
    for (key, v) in [
        ("name", json!("--help")),
        ("name", json!("move")),
        ("kind", json!("action")),
        ("args", json!([{"required":true}])),
        ("readOnly", json!(false)),
        ("destructive", json!(true)),
        (
            "inputSchema",
            json!({"type":"object","required":["something"]}),
        ),
    ] {
        let mut sample = catalog();
        sample["commands"][0][key] = v;
        assert!(Plan::select(&sample).is_none());
    }
    let duplicate = data["commands"][0].clone();
    data["commands"].as_array_mut().unwrap().push(duplicate);
    assert!(Plan::select(&data).is_none());
}

#[tokio::test]
async fn http_click_refreshes_then_commits_only_complete_cli_snapshots() {
    use crate::{http, inventory};
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let good = json!({"account":"화면","server":"테스트","character":"하나",
        "locations":{"bag":{"complete":true,"items":[{"name":"광석","qty":3}]}}});
    let mut bad = good.clone();
    bad["locations"]["bag"]["complete"] = json!(false);
    let cli = Arc::new(engine(vec![
        ("status", 0, Value::Null),
        ("capabilities", 0, catalog()),
        ("get_inventory", 0, good),
        ("status", 0, Value::Null),
        ("get_inventory", 0, bad),
        ("status", 5, Value::Null),
    ]));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stock.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    inventory::initialize(&db).unwrap();
    let app = http::router_with_cli(path, 8010, watch::channel(false).0, cli.clone());
    let request = |s: &str| {
        Request::post("/api/sync/cli")
            .header("host", "127.0.0.1:8010")
            .header("content-type", "application/json")
            .body(Body::from(s.to_owned()))
            .unwrap()
    };
    assert_eq!(
        app.clone()
            .oneshot(request(r#"{"command":"not_permitted"}"#))
            .await
            .unwrap()
            .status(),
        422
    );
    {
        let _guard = cli.syncing.lock().await;
        assert_eq!(
            app.clone().oneshot(request("{}")).await.unwrap().status(),
            409
        );
    }
    for expected in [200, 422, 422] {
        assert_eq!(
            app.clone().oneshot(request("{}")).await.unwrap().status(),
            expected
        );
    }
    let saved = inventory::inventory(&db, 1, None).unwrap();
    assert_eq!(saved["rows"][0]["bag"], 3);
    assert_eq!(saved["locations"]["bag"]["source"], "cli");
    assert_eq!(
        inventory::history(&db, 1)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
