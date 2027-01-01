//! Explicit, parameterized market queries. Never expose them in a diagnostic
//! bundle, accept raw CLI bodies, or derive command arguments from BodyExample.
mod cache;
mod quotes;
#[cfg(test)]
mod tests;

use super::{catalog::Catalog, now, offline, windows, Engine, Snapshot};
pub(crate) use cache::{entry, initialize, read, save};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeSet, time::Duration};
use tokio::time::{sleep_until, Instant};

pub(super) const PRICES: &str = "get_market_prices";
pub(super) const DETAIL: &str = "get_market_price_detail";
type Result<T> = std::result::Result<T, String>;

pub(super) fn is_reviewed(name: &str, spec: &Value) -> bool {
    let (description, fields): (_, &[&str]) = match name {
        PRICES => (
            "Look up market entries and lowest unit prices",
            &[
                "Results",
                "Query",
                "Matched",
                "Rows",
                "DisplayName",
                "InStock",
                "MinUnitPrice",
            ],
        ),
        DETAIL => (
            "Look up the detailed price summary and price tiers",
            &[
                "DisplayName",
                "MinAskUnitPrice",
                "PriceTiers",
                "UnitPrice",
                "Count",
            ],
        ),
        _ => return false,
    };
    spec["Command"] == name
        && spec["Description"]
            .as_str()
            .is_some_and(|s| s.starts_with(description))
        && spec["OutputExample"]
            .as_str()
            .is_some_and(|s| fields.iter().all(|word| s.contains(word)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    names: Vec<String>,
    #[serde(default)]
    exact: bool,
}
impl Search {
    fn parse(input: &Value) -> Result<Self> {
        let mut search: Self = serde_json::from_value(input.clone())
            .map_err(|_| "검색할 거래소 품목명과 일치 옵션을 확인하세요.")?;
        if !(1..=20).contains(&search.names.len()) || (!search.exact && search.names.len() != 1) {
            return Err("일반 검색은 한 품목, 정확한 이름 검색은 최대 20개까지 가능합니다.".into());
        }
        let mut seen = BTreeSet::new();
        for name in &mut search.names {
            *name = name.trim().to_owned();
            if !(2..=160).contains(&name.chars().count())
                || name.contains('"')
                || name.chars().any(char::is_control)
            {
                return Err("품목명은 큰따옴표 없이 2~160자로 입력하세요.".into());
            }
            if !seen.insert(name.as_str()) {
                return Err("중복된 거래소 품목명이 있습니다.".into());
            }
        }
        Ok(search)
    }

    fn body(&self) -> Value {
        if self.exact {
            let names: Vec<_> = self.names.iter().map(|s| format!("\"{s}\"")).collect();
            json!({"names":names})
        } else {
            json!({"names":self.names})
        }
    }
}

fn error_message(v: &Value) -> Option<&'static str> {
    for part in [v, &v["body"], &v["data"], &v["result"], &v["response"]] {
        let code = part["error"]
            .as_str()
            .or_else(|| part["error"]["code"].as_str())
            .or_else(|| part["code"].as_str());
        let error = match code {
            Some("market_locked") => "게임에서 거래소를 먼저 개방하세요.",
            Some("market_unavailable") => {
                "현재 거래소를 이용할 수 없습니다. 잠시 후 다시 시도하세요."
            }
            Some("rate_limited") => {
                "거래소 상세 조회는 1초 간격으로 가능합니다. 잠시 후 다시 조회하세요."
            }
            Some("not_found" | "ambiguous_item") => {
                "거래소 항목이 바뀌었거나 중복됩니다. 목록을 다시 조회하세요."
            }
            Some("invalid_body" | "name_too_short") => {
                "거래소 검색 조건을 확인하세요. 품목명은 두 글자 이상이어야 합니다."
            }
            _ => continue,
        };
        return Some(error);
    }
    None
}

impl Engine {
    // Serialize with every other CLI call, including the shared fallback file.
    // Retry exit code 4 only when the refreshed descriptor is identical.
    async fn market_query(&self, command: &'static str, body: Value) -> Result<Value> {
        let _guard = self.serial.lock().await;
        let state = self.refresh().await;
        let (Some(exe), Some(raw)) = (state.exe, state.capabilities) else {
            return Err(state.message);
        };
        let catalog = Catalog::parse(&raw);
        let revision = catalog
            .market_revision(command)
            .ok_or("공식 CLI가 이 거래소 조회를 지원하는지 확인하세요.")?;
        let args = [command.to_owned(), body.to_string()];
        for retry in [false, true] {
            if command == DETAIL {
                let mut next = self.next_detail.lock().await;
                if let Some(at) = *next {
                    sleep_until(at).await;
                }
                *next = Some(Instant::now() + Duration::from_secs(1));
            }
            let reply = self.call(&exe, &args).await?;
            match reply.code {
                4 if !retry => {
                    let fresh = match self.load(&exe).await {
                        Ok(c) => Snapshot::connected(&exe, c),
                        Err(e) => e,
                    };
                    let matched = fresh.capabilities.as_ref().is_some_and(|v| {
                        Catalog::parse(v).market_revision(command) == Some(revision)
                    });
                    self.snapshot.send_replace(fresh);
                    if !matched {
                        return Err(
                            "거래소 명세가 바뀌었습니다. 연결을 확인하고 다시 조회하세요.".into(),
                        );
                    }
                }
                4 => {
                    self.snapshot
                        .send_replace(Snapshot::new("connected", "명령 목록을 다시 확인하세요."));
                    return Err("거래소 명세 오류가 반복되어 조회를 중지했습니다.".into());
                }
                5 => {
                    let fresh = offline(reply.json.as_ref());
                    let message = fresh.message.clone();
                    self.snapshot.send_replace(fresh);
                    return Err(message);
                }
                code => {
                    let value = reply
                        .json
                        .ok_or("거래소 응답을 UTF-8 JSON으로 읽지 못했습니다.")?;
                    if let Some(message) = error_message(&value) {
                        return Err(message.into());
                    }
                    if code != 0 {
                        return Err(format!("거래소를 조회하지 못했습니다. 종료 코드 {code}"));
                    }
                    return windows::extract(value, command);
                }
            }
        }
        unreachable!()
    }

    pub async fn market_prices(&self, input: &Value) -> Result<Value> {
        let search = Search::parse(input)?;
        let payload = self.market_query(PRICES, search.body()).await?;
        quotes::prices(&search, &payload, &now())
    }

    pub async fn market_detail(&self, selected: &Value) -> Result<Value> {
        let body = quotes::detail_body(selected)?;
        let payload = self.market_query(DETAIL, body).await?;
        quotes::detail(selected, &payload, &now())
    }
}
