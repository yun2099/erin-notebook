//! Local official MCP only. The concrete names, fields and arguments are
//! configuration, not guesses about a particular game version.
use rmcp::{
    model::{CallToolRequestParams, PaginatedRequestParams, Tool},
    service::RunningService,
    transport::{
        streamable_http_client::StreamableHttpClientTransportConfig, StreamableHttpClientTransport,
        TokioChildProcess,
    },
    Peer, RoleClient, ServiceExt,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time::timeout};

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    transport: String,
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    url: Option<String>,
    account: Option<String>,
    server: Option<String>,
    character: Option<String>,
    #[serde(default)]
    inventory: BTreeMap<String, Mapping>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mapping {
    tool: String,
    #[serde(default)]
    arguments: Map<String, Value>,
    server: String,
    character: String,
    complete: String,
    items: String,
    name: String,
    qty: String,
    external_id: Option<String>,
    variant: Option<String>,
}

fn load(path: &Path) -> Result<Settings, String> {
    let text = std::fs::read_to_string(path).map_err(|_| "공식 커넥터 설정 파일을 확인하세요.")?;
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("connector.json {}행의 설정을 확인하세요.", e.line()))
}

fn local_url(text: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(text).map_err(|_| "MCP URL을 확인하세요.")?;
    if url.scheme() != "http"
        || !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        || url.password().is_some()
        || !url.username().is_empty()
        || url.fragment().is_some()
    {
        return Err("같은 PC의 공식 MCP 서버에 등록된 로컬 HTTP 주소만 사용할 수 있습니다.".into());
    }
    Ok(url)
}

impl Settings {
    fn validate_inventory(&self) -> Result<(), String> {
        if [&self.account, &self.server, &self.character]
            .into_iter()
            .any(|v| v.as_deref().is_none_or(|s| s.trim().is_empty()))
            || self.inventory.is_empty()
            || self
                .inventory
                .keys()
                .any(|k| !matches!(k.as_str(), "bag" | "personal" | "shared"))
        {
            return Err("계정, 서버, 캐릭터 및 재고 매핑을 확인하세요.".into());
        }
        // One response can contain multiple arrays, but counting one array
        // under two locations would inflate the inventory total.
        let mut sources = HashSet::new();
        for spec in self.inventory.values() {
            if !sources.insert((&spec.tool, &spec.arguments, &spec.items)) {
                return Err("두 보관 위치가 같은 도구의 동일한 인수와 items 경로를 사용합니다. 위치별 매핑을 확인하세요.".into());
            }
        }
        Ok(())
    }

    async fn client(&self) -> Result<RunningService<RoleClient, ()>, String> {
        let failed = "공식 MCP 세션을 시작할 수 없습니다. 등록 방식과 게임 접속 상태를 확인하세요.";
        match self.transport.as_str() {
            "stdio" => {
                let exe = self
                    .command
                    .as_deref()
                    .filter(|s| Path::new(s).is_absolute())
                    .ok_or("등록된 공식 MCP 프로그램의 절대 경로를 지정하세요.")?;
                let mut command = Command::new(exe);
                command.args(&self.args).kill_on_drop(true);
                let (transport, _) = TokioChildProcess::builder(command)
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|_| failed)?;
                ().serve(transport).await.map_err(|_| failed.into())
            }
            "streamable-http" => {
                let url = local_url(self.url.as_deref().unwrap_or(""))?;
                let client = reqwest::Client::builder()
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none())
                    .connect_timeout(Duration::from_secs(4))
                    .build()
                    .map_err(|_| failed)?;
                let config = StreamableHttpClientTransportConfig::with_uri(url.as_str().to_owned());
                let transport = StreamableHttpClientTransport::with_client(client, config);
                ().serve(transport).await.map_err(|_| failed.into())
            }
            _ => Err("공식 연결 방식은 stdio 또는 streamable-http로 지정하세요.".into()),
        }
    }
}

pub fn availability(path: &Path) -> (bool, bool) {
    (
        path.is_file(),
        load(path).is_ok_and(|s| s.validate_inventory().is_ok()),
    )
}

/// Follow the entire tool catalogue. A partial catalogue is never used to
/// authorize a call. This is separate from pagination of inventory results.
async fn list(peer: &Peer<RoleClient>) -> Result<Vec<Tool>, String> {
    let mut seen = HashSet::new();
    let mut tools = Vec::new();
    let mut params = None;
    loop {
        let page = peer
            .list_tools(params)
            .await
            .map_err(|_| "공식 도구 명세를 가져올 수 없습니다.")?;
        tools.extend(page.tools);
        let Some(cursor) = page.next_cursor.filter(|c| !c.is_empty()) else {
            return Ok(tools);
        };
        if !seen.insert(cursor.clone()) || seen.len() > 1000 {
            return Err("도구 페이지가 반복되거나 너무 많아 중단했습니다.".into());
        }
        params = Some(PaginatedRequestParams::default().with_cursor(Some(cursor)));
    }
}

fn value<'a>(root: &'a Value, path: &str) -> Result<&'a Value, String> {
    path.split('.').try_fold(root, |v, k| {
        v.get(k)
            .ok_or_else(|| "설정한 응답 필드가 없습니다. 조회 매핑을 확인하세요.".to_owned())
    })
}

fn normalize(data: &Value, mapping: &Mapping, settings: &Settings) -> Result<Value, String> {
    if value(data, &mapping.server)?.as_str() != settings.server.as_deref()
        || value(data, &mapping.character)?.as_str() != settings.character.as_deref()
    {
        return Err("접속 서버 또는 캐릭터가 다릅니다. 재고는 변경되지 않았습니다.".into());
    }
    if value(data, &mapping.complete)?.as_bool() != Some(true)
        || ["nextCursor", "next_cursor"]
            .iter()
            .any(|k| data.get(k).is_some_and(|c| !c.is_null() && c != ""))
    {
        return Err(
            "재고 조회가 끝나지 않았습니다. 모든 페이지를 확인한 뒤 JSON으로 전달하세요.".into(),
        );
    }
    let rows = value(data, &mapping.items)?
        .as_array()
        .ok_or("재고 응답 형식이 목록과 다릅니다.")?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let mut item = json!({"name":value(row,&mapping.name)?,"qty":value(row,&mapping.qty)?});
        if let Some(key) = &mapping.external_id {
            let raw = value(row, key)?;
            item["external_id"] = if raw.is_number() {
                json!(raw.to_string())
            } else {
                raw.clone()
            };
        }
        if let Some(key) = &mapping.variant {
            item["variant"] = value(row, key)?.clone();
        }
        items.push(item);
    }
    Ok(json!({"complete":true,"items":items}))
}

async fn read_inventory(
    peer: &Peer<RoleClient>,
    settings: &Settings,
    tools: &[Tool],
) -> Result<Value, String> {
    for spec in settings.inventory.values() {
        let mut candidates = tools.iter().filter(|t| t.name == spec.tool);
        let annotations = candidates.next().and_then(|t| t.annotations.as_ref());
        if candidates.next().is_some()
            || !annotations
                .is_some_and(|a| a.read_only_hint == Some(true) && a.destructive_hint != Some(true))
        {
            return Err(
                "한 가지로 식별되는 읽기 전용 재고 조회만 허용합니다. JSON 가져오기를 이용하세요."
                    .into(),
            );
        }
    }
    let captured = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
    let mut locations = Map::new();
    // One call may contain separate arrays for all three locations.
    let mut cache = HashMap::new();
    for (kind, spec) in &settings.inventory {
        let key = (&spec.tool, &spec.arguments);
        let location = if let Some(data) = cache.get(&key) {
            normalize(data, spec, settings)?
        } else {
            let params = CallToolRequestParams::new(spec.tool.clone())
                .with_arguments(spec.arguments.clone());
            let result = peer
                .call_tool(params)
                .await
                .map_err(|_| "공식 커넥터의 재고 조회에 실패했습니다.")?;
            if result.is_error == Some(true) {
                return Err("공식 재고 도구가 오류를 반환했습니다.".into());
            }
            let data = match result.structured_content {
                Some(data) => data,
                None if result.content.len() == 1 => {
                    let text = serde_json::to_value(&result.content[0])
                        .map_err(|_| "응답을 해석할 수 없습니다.")?;
                    serde_json::from_str(text["text"].as_str().unwrap_or(""))
                        .map_err(|_| "JSON 형식의 재고 응답이 필요합니다.")?
                }
                _ => return Err("재고 응답 구조를 확인하세요.".into()),
            };
            let loc = normalize(&data, spec, settings)?;
            cache.insert(key, data);
            loc
        };
        locations.insert(kind.clone(), location);
    }
    Ok(
        json!({"account":settings.account,"server":settings.server,"character":settings.character,
        "source":"mcp","captured_at":captured,"locations":locations}),
    )
}

pub async fn request(path: &Path, read: bool) -> Result<Value, String> {
    let settings = load(path)?;
    if read {
        settings.validate_inventory()?;
    }
    timeout(Duration::from_secs(30), async {
        let client = settings.client().await?;
        let result = async {
            let tools = list(&client).await?;
            if read {
                read_inventory(&client, &settings, &tools).await
            } else {
                Ok(json!({"tools":tools}))
            }
        }
        .await;
        let _ = client.cancel().await;
        result
    })
    .await
    .map_err(|_| "공식 커넥터가 30초 이내에 응답하지 않았습니다.")?
}
