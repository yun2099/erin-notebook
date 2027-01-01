//! One explicitly requested export. Never reach the inventory database or
//! execute a raw command/argument supplied by the HTTP client.
use super::{
    catalog::{Catalog, Selection},
    now, offline, Engine, Snapshot,
};
use serde_json::{json, Value};

impl Engine {
    fn cached_catalog(&self) -> Result<Catalog, String> {
        let raw = self
            .capabilities()
            .ok_or("공식 CLI의 명령 목록을 먼저 확인하세요.")?;
        Ok(Catalog::parse(&raw))
    }

    pub fn overview(&self) -> Result<Value, String> {
        self.cached_catalog().map(|c| c.overview())
    }

    pub async fn bundle(&self, selection: &Selection) -> Result<Value, String> {
        let _guard = self.serial.lock().await;
        // Validate the complete selection before starting any process. Refresh
        // capabilities in this same critical section before running the reads.
        self.cached_catalog()?.select(selection)?;
        let state = self.refresh_with(true).await;
        self.run_selected(state, selection).await
    }

    // Both paths use the same serialized, revision-checked execution loop.
    // Inventory and master sync reuse the catalog until CLI exit code 4.
    pub(super) async fn windows_reads(&self, names: &[&str]) -> Result<Value, String> {
        let _guard = self.serial.lock().await;
        let state = self.refresh().await;
        let raw = state
            .capabilities
            .as_ref()
            .ok_or_else(|| state.message.clone())?;
        let catalog = Catalog::parse(raw);
        if names.contains(&"get_items") && !catalog.supports("get_items") {
            return Err("공식 CLI에서 전체 재고 조회 명령을 확인할 수 없습니다.".into());
        }
        let selection = catalog.windows_selection(names);
        if selection.ids.is_empty() {
            return Err("공식 CLI에서 요청한 조회 명령을 확인할 수 없습니다.".into());
        }
        let mut file = self.run_selected(state, &selection).await?;
        Ok(file["results"].take())
    }

    async fn run_selected(&self, state: Snapshot, selection: &Selection) -> Result<Value, String> {
        let (Some(exe), Some(raw)) = (state.exe, state.capabilities) else {
            return Err(state.message);
        };
        let mut catalog = Catalog::parse(&raw);
        let chosen = catalog.select(selection)?;
        for item in &catalog.reads {
            if !selection.ids.contains(&item.id) {
                catalog
                    .skipped
                    .push(json!({"name":item.name,"reason":"선택하지 않은 조회 명령입니다."}));
            }
        }
        let started = now();
        let mut results = vec![];
        let mut stopped = None;
        for name in &chosen {
            if let Some(reason) = stopped {
                catalog.skipped.push(json!({"name":name,"reason":reason}));
                continue;
            }
            let mut retried = false;
            let result = loop {
                let reply = match self.call(&exe, std::slice::from_ref(name)).await {
                    Ok(r) => r,
                    Err(e) => {
                        break json!({"name":name,"ok":false,"exit_code":null,"response":null,"error":e})
                    }
                };
                if reply.code == 4 && !retried {
                    retried = true;
                    let fresh = match self.load(&exe).await {
                        Ok(c) => Snapshot::connected(&exe, c),
                        Err(e) => e,
                    };
                    let matched = fresh.capabilities.as_ref().is_some_and(|v| {
                        Catalog::parse(v)
                            .select(selection)
                            .is_ok_and(|names| names == chosen)
                    });
                    self.snapshot.send_replace(fresh);
                    if matched {
                        continue;
                    }
                    stopped =
                        Some("명령 명세가 변경되었거나 재확인할 수 없어 조회를 중지했습니다.");
                } else if reply.code == 4 {
                    stopped = Some("명령 명세 오류가 반복되어 조회를 중지했습니다.");
                    self.snapshot
                        .send_replace(Snapshot::new("connected", "명령 목록을 다시 확인하세요."));
                } else if reply.code == 5 {
                    self.snapshot.send_replace(offline(reply.json.as_ref()));
                    stopped = Some("게임 연결이 끊겨 남은 명령을 실행하지 않았습니다.");
                }
                let mut item = json!({"name":name,"exit_code":reply.code,"retried":retried});
                let ok = reply.code == 0
                    && reply
                        .json
                        .as_ref()
                        .is_some_and(|v| !v.is_null() && !super::windows::failed(v));
                item["ok"] = ok.into();
                if !ok {
                    item["error"] = Value::String(if let Some(reason) = stopped {
                        reason.to_owned()
                    } else if reply.code != 0 {
                        format!("CLI 종료 코드 {}", reply.code)
                    } else if reply.json.is_none() {
                        "UTF-8 JSON 응답이 없습니다.".into()
                    } else {
                        "조회 오류 응답입니다.".into()
                    });
                }
                item["response"] = reply.json.unwrap_or(Value::Null);
                break item;
            };
            results.push(result);
        }
        let mut file = json!({
            "format":"erin-notebook/cli-bundle-v1","version":env!("CARGO_PKG_VERSION"),
            "started_at":started,"finished_at":now(),"selected":chosen,"stopped_reason":stopped
        });
        file["capabilities"] = (*raw).clone();
        file["results"] = Value::Array(results);
        file["skipped"] = Value::Array(catalog.skipped);
        Ok(file)
    }
}
