//! Synthetic MCP transcripts over a duplex memory stream. No game or socket.
use super::*;
use tokio::io::{duplex, split, AsyncBufReadExt, AsyncWriteExt, BufReader};

fn config() -> Value {
    json!({
        "transport":"stdio", "account":"예시 계정","server":"가상 서버","character":"시험",
        "inventory":{"bag":{
            "tool":"fixture", "arguments":{"region":"test","scope":"all"},
            "server":"actor.world", "character":"actor.name", "complete":"finished",
            "items":"data.pouch", "name":"label", "qty":"count", "external_id":"key", "variant":"color"
        }}
    })
}

fn response() -> Value {
    json!({
        "actor":{"world":"가상 서버","name":"시험"}, "finished":true,
        "data":{"pouch":[{"label":"시험 광석","count":5,"key":123,"color":"은색"}],"store":[]}
    })
}

#[tokio::test]
async fn repeated_array_disables_direct_sync_before_opening_transport() {
    let mut input = config();
    let mut other = input["inventory"]["bag"].clone();
    other["arguments"] = json!({"scope":"all","region":"test"});
    other["qty"] = json!("otherCount");
    input["inventory"]["shared"] = other;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("connector.json");
    std::fs::write(&path, input.to_string()).unwrap();
    assert_eq!(availability(&path), (true, false));
    assert!(request(&path, true).await.unwrap_err().contains("items"));

    for (key, value) in [
        ("items", json!("data.store")),
        ("arguments", json!({"scope":"shared"})),
        ("tool", json!("other_fixture")),
    ] {
        let mut valid = input.clone();
        valid["inventory"]["shared"][key] = value;
        let settings: Settings = serde_json::from_value(valid).unwrap();
        settings.validate_inventory().unwrap();
    }
}

#[test]
fn normalization_checks_identity_completion_and_result_shape() {
    let settings: Settings = serde_json::from_value(config()).unwrap();
    let map = &settings.inventory["bag"];
    let normalize_result = |v: &Value| normalize(v, map, &settings);
    assert_eq!(
        normalize_result(&response()).unwrap(),
        json!({
            "complete":true,"items":[{"name":"시험 광석","qty":5,"external_id":"123","variant":"은색"}]
        })
    );
    for (path, bad) in [
        ("/actor/name", json!("다른 캐릭터")),
        ("/actor/world", json!("다른 서버")),
        ("/actor/name", Value::Null),
        ("/finished", json!(false)),
        ("/finished", json!("true")),
        ("/data/pouch", json!({})),
        ("/data/pouch/0", json!({"label":"누락"})),
    ] {
        let mut data = response();
        *data.pointer_mut(path).unwrap() = bad;
        assert!(normalize_result(&data).is_err(), "{path}");
    }
    for key in ["nextCursor", "next_cursor"] {
        let mut data = response();
        data[key] = json!("page2");
        assert!(normalize_result(&data).is_err());
        data[key] = Value::Null;
        assert!(normalize_result(&data).is_ok());
    }
}

#[test]
fn only_loopback_http_addresses_are_accepted() {
    for host in ["127.0.0.1", "localhost", "[::1]"] {
        assert!(local_url(&format!("http://{host}:4000/mcp")).is_ok());
    }
    for url in [
        "https://localhost/mcp",
        "http://external.invalid/mcp",
        "http://192.0.2.1/mcp",
        "http://user@localhost/mcp",
        "http://localhost/mcp#fragment",
    ] {
        assert!(local_url(url).is_err(), "{url}");
    }
}

async fn transcript(repeat_cursor: bool) {
    let (wire, mock) = duplex(8192);
    let server = tokio::spawn(async move {
        let (rx, mut tx) = split(mock);
        let mut lines = BufReader::new(rx).lines();
        let (mut pages, mut calls) = (0, 0);
        while let Some(line) = lines.next_line().await.unwrap() {
            let msg: Value = serde_json::from_str(&line).unwrap();
            let result = match msg["method"].as_str().unwrap() {
                "initialize" => json!({
                    "protocolVersion":msg["params"]["protocolVersion"],
                    "capabilities":{"tools":{}},"serverInfo":{"name":"fixture","version":"1"}
                }),
                "notifications/initialized" => continue,
                "tools/list" => {
                    pages += 1;
                    if pages == 1 {
                        assert!(msg["params"]["cursor"].is_null());
                        json!({"tools":[{"name":"unknown","inputSchema":{"type":"object"}}],"nextCursor":"more"})
                    } else {
                        assert_eq!(msg["params"]["cursor"], "more");
                        assert_eq!(pages, 2);
                        json!({"tools":[{"name":"fixture","inputSchema":{"type":"object"},
                            "outputSchema":{"type":"object"},"annotations":{"readOnlyHint":true}}],
                            "nextCursor":repeat_cursor.then_some("more")})
                    }
                }
                "tools/call" => {
                    calls += 1;
                    assert_eq!(msg["params"]["name"], "fixture");
                    assert_eq!(msg["params"]["arguments"]["scope"], "all");
                    json!({"content":[],"structuredContent":response()})
                }
                other => panic!("Unexpected method: {other}"),
            };
            let reply = json!({"jsonrpc":"2.0","id":msg["id"],"result":result});
            tx.write_all(format!("{reply}\n").as_bytes()).await.unwrap();
        }
        (pages, calls)
    });
    let client = ().serve(wire).await.unwrap();
    let result = list(&client).await;
    if repeat_cursor {
        assert!(result.unwrap_err().contains("반복"));
    } else {
        let tools = result.unwrap();
        assert_eq!(tools.len(), 2);
        assert!(tools[1].output_schema.is_some());
        let mut cfg = config();
        cfg["inventory"]["shared"] = cfg["inventory"]["bag"].clone();
        cfg["inventory"]["shared"]["items"] = json!("data.store");
        let mut settings: Settings = serde_json::from_value(cfg).unwrap();
        settings.validate_inventory().unwrap();
        let payload = read_inventory(&client, &settings, &tools).await.unwrap();
        crate::inventory::validate(&payload).unwrap();
        assert_eq!(payload["locations"]["bag"]["items"][0]["qty"], 5);
        assert_eq!(payload["locations"]["shared"]["items"], json!([]));
        // A tool without a read-only declaration must never receive a call.
        settings.inventory.get_mut("shared").unwrap().tool = "unknown".into();
        assert!(read_inventory(&client, &settings, &tools).await.is_err());
    }
    client.cancel().await.unwrap();
    assert_eq!(server.await.unwrap(), (2, usize::from(!repeat_cursor)));
}

#[tokio::test]
async fn rmcp_follows_pages_reuses_distinct_arrays_and_rejects_repeating_cursors() {
    for repeat in [false, true] {
        timeout(Duration::from_secs(5), transcript(repeat))
            .await
            .unwrap();
    }
}
