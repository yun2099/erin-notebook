//! Automatic, read-only connection to the locally installed official CLI.
//! Commands share a last-response file, so only one may run at a time.
mod bundle;
#[cfg(test)]
mod bundle_tests;
mod catalog;
pub(crate) mod market;
mod plan;
mod process;
#[cfg(test)]
mod tests;
mod windows;

pub(crate) use catalog::Selection as BundleSelection;
use chrono::{SecondsFormat, Utc};
use plan::Plan;
use process::Reply;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::{watch, Mutex};
pub(crate) use windows::Profile;

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true)
}

#[derive(Clone)]
struct Snapshot {
    state: &'static str,
    message: String,
    checked_at: Option<String>,
    exe: Option<PathBuf>,
    capabilities: Option<Arc<Value>>,
    plan: Option<Arc<Plan>>,
    profile_required: bool,
    master_ready: bool,
    works_ready: bool,
    realm_ready: bool,
    weight_ready: bool,
    market_ready: bool,
    market_detail_ready: bool,
}

impl Snapshot {
    fn new(state: &'static str, message: impl Into<String>) -> Self {
        Self {
            state,
            message: message.into(),
            checked_at: Some(now()),
            exe: None,
            capabilities: None,
            plan: None,
            profile_required: false,
            master_ready: false,
            works_ready: false,
            realm_ready: false,
            weight_ready: false,
            market_ready: false,
            market_detail_ready: false,
        }
    }

    fn connected(exe: &Path, catalog: Arc<Value>) -> Self {
        let reads = catalog::Catalog::parse(&catalog);
        let profile_required = reads.supports("get_items");
        let master_ready =
            reads.supports("get_craftable_items") || reads.supports("get_alterable_items");
        let plan = if profile_required {
            None
        } else {
            Plan::select(&catalog).map(Arc::new)
        };
        let message = if profile_required {
            "가방·개인보관함·공용보관함을 조회할 수 있습니다. 게임 캐릭터와 저장 대상을 일치시켜 주세요."
        } else if plan.is_some() {
            "공식 CLI에 연결되었습니다. 가방·보관함 조회를 시작할 수 있습니다."
        } else {
            "명령 목록을 불러왔습니다. 재고 조회 명령과 응답 형식을 확인해야 합니다. 기존 재고는 유지됩니다."
        };
        Self {
            exe: Some(exe.to_owned()),
            capabilities: Some(catalog),
            plan,
            profile_required,
            master_ready,
            works_ready: reads.supports("get_altering_works"),
            realm_ready: reads.supports("get_my_info"),
            weight_ready: reads.supports("get_inventory"),
            market_ready: reads.market_revision(market::PRICES).is_some(),
            market_detail_ready: reads.market_revision(market::DETAIL).is_some(),
            ..Self::new("connected", message)
        }
    }

    fn error(e: impl Into<String>) -> Self {
        Self::new("error", e)
    }
}

// Code 5 alone is ambiguous. Only refine the label when a machine-readable
// field explicitly explains why. Never expose raw status messages or identity.
fn offline(data: Option<&Value>) -> Snapshot {
    let mut game_off = false;
    let mut connector_off = false;
    if let Some(root) = data {
        for v in [root, &root["error"], &root["data"], &root["result"]] {
            game_off |= ["gameRunning", "game_running", "isGameRunning"]
                .iter()
                .any(|k| v[k] == false);
            connector_off |= [
                "connectorEnabled",
                "aiConnectorEnabled",
                "connector_enabled",
                "ai_connector_enabled",
            ]
            .iter()
            .any(|k| v[k] == false);
            for text in [
                v.as_str(),
                v["reason"].as_str(),
                v["code"].as_str(),
                v["status"].as_str(),
                v["state"].as_str(),
            ]
            .into_iter()
            .flatten()
            {
                match text
                    .trim()
                    .to_ascii_lowercase()
                    .replace([' ', '-'], "_")
                    .as_str()
                {
                    "game_off" | "game_not_running" | "game_closed" | "게임_미실행" => {
                        game_off = true
                    }
                    "connector_off"
                    | "ai_connector_off"
                    | "connector_disabled"
                    | "ai_connector_disabled"
                    | "ai_커넥터_꺼짐" => connector_off = true,
                    _ => {}
                }
            }
        }
    }
    if game_off {
        Snapshot::new(
            "game_off",
            "마비노기 모바일 PC 버전을 실행한 뒤 캐릭터에 접속하세요.",
        )
    } else if connector_off {
        Snapshot::new("connector_off", "게임 환경 설정에서 AI 커넥터를 켜 주세요.")
    } else {
        Snapshot::new(
            "unavailable",
            "게임 실행과 AI 커넥터 설정을 확인하세요. 종료 코드 5만으로 원인을 구분할 수 없습니다.",
        )
    }
}

pub(crate) struct Engine {
    snapshot: watch::Sender<Snapshot>,
    serial: Mutex<()>,
    next_detail: Mutex<Option<tokio::time::Instant>>,
    // Held through the SQLite commit, including while waiting for a polling call.
    pub(crate) syncing: Mutex<()>,
    #[cfg(test)]
    mock: Option<tests::Mock>,
}

impl Engine {
    pub fn new() -> Self {
        let initial = Snapshot {
            checked_at: None,
            ..Snapshot::new("checking", "공식 CLI를 찾고 있습니다.")
        };
        Self {
            snapshot: watch::channel(initial).0,
            serial: Mutex::new(()),
            next_detail: Mutex::new(None),
            syncing: Mutex::new(()),
            #[cfg(test)]
            mock: None,
        }
    }

    pub fn status(&self) -> Value {
        let s = self.snapshot.borrow();
        json!({"state":s.state,"message":s.message,"checked_at":s.checked_at,
            "capabilities_ready":s.capabilities.is_some(),"inventory_ready":s.plan.is_some() || s.profile_required,
            "profile_required":s.profile_required,"master_ready":s.master_ready,
            "works_ready":s.works_ready,"realm_ready":s.realm_ready,"weight_ready":s.weight_ready,
            "market_ready":s.market_ready,"market_detail_ready":s.market_detail_ready,
            "busy":self.syncing.try_lock().is_err()})
    }

    pub fn capabilities(&self) -> Option<Arc<Value>> {
        self.snapshot.borrow().capabilities.clone()
    }

    async fn discover(&self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(mock) = &self.mock {
            return mock.path.clone();
        }
        tokio::task::spawn_blocking(process::discover)
            .await
            .ok()
            .flatten()
    }

    async fn call(&self, exe: &Path, args: &[String]) -> Result<Reply, String> {
        #[cfg(test)]
        if let Some(mock) = &self.mock {
            return mock.invoke(args);
        }
        process::invoke(exe, args).await
    }

    pub async fn monitor(&self) {
        loop {
            if let Ok(_guard) = self.serial.try_lock() {
                self.refresh().await;
            }
            tokio::time::sleep(Duration::from_secs(15)).await;
        }
    }

    pub async fn check(&self) -> Value {
        // An ongoing check already has the freshest result, so coalesce clicks.
        if let Ok(_guard) = self.serial.try_lock() {
            self.refresh().await;
        } else {
            let _guard = self.serial.lock().await;
        }
        self.status()
    }

    async fn refresh(&self) -> Snapshot {
        self.refresh_with(false).await
    }

    async fn refresh_with(&self, reload: bool) -> Snapshot {
        let result = match self.discover().await {
            None => Snapshot::new(
                "not_found",
                r"MabinogiMobile_CLI.exe를 찾지 못했습니다. C:\Nexon\MabinogiMobile 또는 PATH를 확인하세요.",
            ),
            Some(exe) => self.probe(&exe, reload).await,
        };
        self.snapshot.send_replace(result.clone());
        result
    }

    async fn probe(&self, exe: &Path, reload: bool) -> Snapshot {
        let mut catalog = None;
        for retry in [false, true] {
            let reply = match self.call(exe, &["status".into()]).await {
                Ok(r) => r,
                Err(e) => return Snapshot::error(e),
            };
            match reply.code {
                0 => break,
                5 => return offline(reply.json.as_ref()),
                4 if !retry => {
                    self.snapshot.send_replace(Snapshot::new(
                        "checking",
                        "명령 목록을 다시 확인하고 있습니다.",
                    ));
                    match self.load(exe).await {
                        Ok(c) => catalog = Some(c),
                        Err(e) => return e,
                    }
                }
                code => {
                    return Snapshot::error(format!(
                        "CLI 연결 확인에 실패했습니다. 종료 코드 {code}"
                    ))
                }
            }
        }
        if let Some(c) = catalog {
            return Snapshot::connected(exe, c);
        }
        if !reload {
            let prev = self.snapshot.borrow();
            if prev.exe.as_deref() == Some(exe) && prev.capabilities.is_some() {
                return Snapshot {
                    checked_at: Some(now()),
                    ..prev.clone()
                };
            }
        }
        if !reload {
            self.snapshot.send_replace(Snapshot::new(
                "connected",
                "공식 CLI에 연결되어 명령 목록을 불러오고 있습니다.",
            ));
        }
        match self.load(exe).await {
            Ok(c) => Snapshot::connected(exe, c),
            Err(e) => e,
        }
    }

    async fn load(&self, exe: &Path) -> Result<Arc<Value>, Snapshot> {
        // A stale schema may be reported by capabilities itself. Retry once.
        for retry in [false, true] {
            let reply = self
                .call(exe, &["capabilities".into()])
                .await
                .map_err(|e| Snapshot::new("connected", e))?;
            match reply.code {
                0 => {
                    if reply
                        .json
                        .as_ref()
                        .is_some_and(|v| v["loading"] == true || v["Loading"] == true)
                    {
                        return Err(Snapshot::new(
                            "connected",
                            "게임 명령 목록을 준비 중입니다. 캐릭터로 접속한 뒤 다시 확인하세요.",
                        ));
                    }
                    let data = reply.json.filter(|v| {
                        v.is_array()
                            || (v.is_object()
                                && v["success"] != false
                                && v["ok"] != false
                                && v["error"].is_null())
                    });
                    return data.map(Arc::new).ok_or_else(|| {
                        Snapshot::new(
                            "connected",
                            "지원 명령 목록을 UTF-8 JSON으로 읽지 못했습니다. 잠시 후 다시 시도합니다.",
                        )
                    });
                }
                4 if !retry => continue,
                5 => return Err(offline(reply.json.as_ref())),
                code => {
                    return Err(Snapshot::new(
                        "connected",
                        format!("명령 목록을 읽지 못했습니다. 종료 코드 {code}"),
                    ))
                }
            }
        }
        unreachable!()
    }

    pub async fn read(&self) -> Result<Value, String> {
        let _guard = self.serial.lock().await;
        let mut state = self.refresh().await;
        for retry in [false, true] {
            if state.profile_required {
                return Err("재고를 저장할 계정 별칭, 서버와 캐릭터를 지정하세요.".into());
            }
            let (Some(exe), Some(plan)) = (&state.exe, &state.plan) else {
                return Err(state.message);
            };
            let at = now();
            let result = self.call(exe, &plan.args).await?;
            match result.code {
                0 => {
                    return plan.normalize(
                        result
                            .json
                            .ok_or("재고 응답을 UTF-8 JSON으로 읽지 못했습니다.")?,
                        &at,
                    )
                }
                4 => {
                    self.snapshot.send_replace(Snapshot::new(
                        "connected",
                        "명령 목록이 변경되어 다시 확인합니다.",
                    ));
                    if retry {
                        return Err(
                            "명령 목록을 갱신해도 조회할 수 없습니다. 재고를 유지합니다.".into(),
                        );
                    }
                    state = match self.load(exe).await {
                        Ok(c) => Snapshot::connected(exe, c),
                        Err(e) => e,
                    };
                    self.snapshot.send_replace(state.clone());
                }
                5 => {
                    let fresh = offline(result.json.as_ref());
                    let message = fresh.message.clone();
                    self.snapshot.send_replace(fresh);
                    return Err(message);
                }
                code => return Err(format!("재고를 조회하지 못했습니다. 종료 코드 {code}")),
            }
        }
        unreachable!()
    }
}
