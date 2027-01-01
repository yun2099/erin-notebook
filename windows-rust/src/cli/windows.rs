//! Adapters for the Windows Command/Description/OutputExample manifest.
//! Never use BodyExample as data, infer a character from Title, or treat
//! a filtered search/paginated response as a full inventory snapshot.
use super::{now, Engine};
use crate::inventory;
use serde::Deserialize;
use serde_json::{json, Value};
#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Profile {
    account: String,
    server: String,
    character: String,
}

pub(crate) struct StockRead {
    pub payload: Value,
    pub gold: Option<i64>,
    pub warning: Option<String>,
}

pub(crate) struct MasterRead {
    pub craft: Option<Value>,
    pub alter: Option<Value>,
    pub warnings: Vec<String>,
}

pub(super) fn failed(v: &Value) -> bool {
    ["ok", "Ok", "success", "Success"]
        .iter()
        .any(|k| v[k] == false)
        || ["isError", "IsError"].iter().any(|k| v[k] == true)
        || ["error", "Error"]
            .iter()
            .any(|k| !v[k].is_null() && v[k] != false && v[k] != "" && v[k] != 0)
}

fn incomplete(v: &Value) -> bool {
    ["complete", "Complete", "isComplete", "IsComplete"]
        .iter()
        .any(|k| v[k] == false)
        || [
            "hasMore",
            "HasMore",
            "has_more",
            "truncated",
            "Truncated",
            "partial",
            "Partial",
            "loading",
            "Loading",
            "filtered",
            "Filtered",
        ]
        .iter()
        .any(|k| v[k] == true)
        || [
            "next",
            "Next",
            "nextCursor",
            "NextCursor",
            "next_cursor",
            "nextPage",
            "NextPage",
            "nextPageToken",
            "NextPageToken",
            "continuationToken",
            "ContinuationToken",
        ]
        .iter()
        .any(|k| !v[k].is_null() && v[k] != "" && v[k] != false && v[k] != 0)
}

// Accept direct JSON and common CLI envelopes. Check every wrapper before
// walking down to avoid accepting stale inner rows from a failed request.
fn extract(mut v: Value, command: &str) -> Result<Value, String> {
    let mut total = None;
    for _ in 0..6 {
        if v.is_null()
            || failed(&v)
            || incomplete(&v)
            || ["pagination", "Pagination", "pageInfo", "PageInfo"]
                .iter()
                .any(|k| incomplete(&v[k]))
        {
            return Err(format!("{command} 응답이 실패했거나 일부만 도착했습니다."));
        }
        if command == "get_items" {
            if [
                "category", "Category", "filter", "Filter", "location", "Location",
            ]
            .iter()
            .any(|k| !v[k].is_null() && v[k] != "")
            {
                return Err("필터가 적용된 재고 응답은 전체 재고에 반영하지 않습니다.".into());
            }
            for container in [&v, &v["pagination"], &v["Pagination"]] {
                for key in ["total", "Total", "totalCount", "TotalCount"] {
                    if let Some(number) = container.get(key) {
                        let value = number
                            .as_u64()
                            .ok_or("재고 응답의 전체 항목 수를 확인할 수 없습니다.")?;
                        if total.replace(value).is_some_and(|old| old != value) {
                            return Err("재고 응답의 전체 항목 수가 일치하지 않습니다.".into());
                        }
                    }
                }
            }
        }
        if let Some(s) = v.as_str() {
            v = serde_json::from_str(s.trim_start_matches('\u{feff}'))
                .map_err(|_| format!("{command} 응답을 JSON으로 읽을 수 없습니다."))?;
            continue;
        }
        if ["Command", "command"]
            .iter()
            .any(|k| v.get(k).is_some_and(|n| n != command))
        {
            return Err(format!("{command} 응답의 명령 이름이 다릅니다."));
        }
        if v.is_array()
            || v.get("items").is_some()
            || v.get("Items").is_some()
            || v.get("craftingUnlocked").is_some()
        {
            if total.is_some_and(|n| rows(&v).is_none_or(|list| list.len() as u64 != n)) {
                return Err("전체 재고가 도착하지 않아 저장하지 않았습니다.".into());
            }
            return Ok(v);
        }
        let Some(field) = [
            "data", "Data", "result", "Result", "body", "Body", "response", "Response", "payload",
            "Payload",
        ]
        .into_iter()
        .find(|k| v[*k].is_object() || v[*k].is_array() || v[*k].is_string()) else {
            break;
        };
        v = v[field].take();
    }
    Err(format!(
        "{command} 응답 형식을 확인할 수 없습니다. CLI 묶음에서 원본을 확인하세요."
    ))
}

fn response(results: &mut Value, name: &str) -> Result<Value, String> {
    let item = results
        .as_array_mut()
        .and_then(|rows| rows.iter_mut().find(|v| v["name"] == name))
        .ok_or_else(|| format!("{name} 조회가 지원되지 않거나 중단되었습니다."))?;
    if item["ok"] != true {
        let message = item["error"].as_str().unwrap_or("조회 실패");
        return Err(format!("{name} 조회 실패 · {message}"));
    }
    extract(item["response"].take(), name)
}

fn rows(v: &Value) -> Option<&[Value]> {
    if let Some(rows) = v.as_array() {
        return Some(rows);
    }
    let rows = v["items"].as_array().or_else(|| v["Items"].as_array())?;
    if ["total", "Total", "totalCount", "TotalCount"]
        .iter()
        .any(|k| {
            v.get(k)
                .is_some_and(|n| n.as_u64() != Some(rows.len() as u64))
        })
    {
        return None;
    }
    Some(rows)
}

fn quantity(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| {
            let s = v.as_str()?;
            if !s.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            s.parse().ok()
        })
        .filter(|x| *x >= 0)
}

fn gold(v: &Value) -> Option<i64> {
    let mut matched = rows(v)?.iter().filter(|row| {
        row["DisplayName"]
            .as_str()
            .is_some_and(|s| s.trim() == "골드" || s.trim().eq_ignore_ascii_case("gold"))
    });
    let amount = quantity(&matched.next()?["Amount"])?;
    matched.next().is_none().then_some(amount)
}

fn stock(profile: Profile, items: &Value, at: &str) -> Result<Value, String> {
    let list = rows(items)
        .filter(|a| !a.is_empty())
        .ok_or("get_items가 비어 있거나 불완전합니다. 기존 재고를 유지합니다.")?;
    let mut bag = vec![];
    let mut personal = vec![];
    let mut shared = vec![];
    for item in list {
        let into = match item["Location"].as_str() {
            Some("inventory") => &mut bag,
            Some("character_storage") => &mut personal,
            Some("account_storage") => &mut shared,
            _ => {
                return Err(
                    "get_items에 알 수 없는 보관 위치가 있습니다. 기존 재고를 유지합니다.".into(),
                )
            }
        };
        let name = item["DisplayName"]
            .as_str()
            .ok_or("get_items에 품목명이 없습니다.")?;
        let qty = quantity(&item["Count"]).ok_or("get_items 수량을 확인할 수 없습니다.")?;
        // Locked stacks are still owned. Storage merges equal stacks by location.
        into.push(json!({"name":name,"qty":qty}));
    }
    let data = json!({"account":profile.account,"server":profile.server,"character":profile.character,
    "source":"cli","captured_at":at,"locations":{
        "bag":{"complete":true,"items":bag},
        "personal":{"complete":true,"items":personal},
        "shared":{"complete":true,"items":shared}
    }});
    inventory::validate(&data)?;
    Ok(data)
}

impl Engine {
    pub async fn read_stock(&self, profile: Option<Profile>) -> Result<StockRead, String> {
        let Some(profile) = profile else {
            return Ok(StockRead {
                payload: self.read().await?,
                gold: None,
                warning: None,
            });
        };
        if [&profile.account, &profile.server, &profile.character]
            .iter()
            .any(|s| {
                s.trim().is_empty()
                    || s.chars().count() > 160
                    || s.chars().any(|c| c.is_ascii_control())
            })
        {
            return Err("계정 별칭과 서버, 캐릭터를 한 줄씩 160자 이내로 입력하세요.".into());
        }
        let at = now();
        let mut results = self.windows_reads(&["get_items", "get_currencies"]).await?;
        let items = response(&mut results, "get_items")?;
        let payload = stock(profile, &items, &at)?;
        let amount = response(&mut results, "get_currencies")
            .ok()
            .as_ref()
            .and_then(gold);
        Ok(StockRead {
            payload,
            gold: amount,
            warning: amount.is_none().then(|| {
                "재고를 저장했습니다. 골드 잔액을 확인할 수 없어 이전 금액을 유지합니다.".into()
            }),
        })
    }

    pub async fn read_master(&self) -> Result<MasterRead, String> {
        let mut results = self
            .windows_reads(&["get_craftable_items", "get_alterable_items"])
            .await?;
        let mut warnings = vec![];
        let mut take = |name| match response(&mut results, name) {
            Ok(data) => Some(data),
            Err(e) => {
                warnings.push(e);
                None
            }
        };
        let craft = take("get_craftable_items");
        let alter = take("get_alterable_items");
        if craft.is_none() && alter.is_none() {
            return Err(warnings.join(" "));
        }
        Ok(MasterRead {
            craft,
            alter,
            warnings,
        })
    }
}
