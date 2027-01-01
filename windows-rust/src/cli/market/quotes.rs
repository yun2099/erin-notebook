//! Keep only market identity, price and supply. Never persist favorites, raw
//! CLI envelopes, or a speculative tier amount beyond the listed quantities.
use super::{
    windows::{label, quantity},
    Result, Search,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "거래소 시세 응답이 불완전합니다. 이전 조회 내역은 유지됩니다.";
const WRONG: &str = "요청과 다른 거래소 항목이 도착했습니다. 목록을 다시 조회하세요.";

fn positive(v: &Value) -> Result<i64> {
    quantity(v)
        .filter(|x| (1..=9_007_199_254_740_991).contains(x))
        .ok_or_else(|| BAD.into())
}
fn optional_label(v: &Value) -> Result<Option<&str>> {
    if v.is_null() || v == "" {
        Ok(None)
    } else {
        label(v).map(Some).ok_or_else(|| BAD.into())
    }
}
fn identity(v: &Value) -> Result<Value> {
    let name = label(&v["DisplayName"]).ok_or(BAD)?;
    let rarity = optional_label(&v["Rarity"])?;
    let season = optional_label(&v["Season"])?;
    let star = if v["Star"].is_null() {
        None
    } else {
        quantity(&v["Star"])
            .and_then(|n| u32::try_from(n).ok())
            .ok_or(BAD)
            .map(Some)?
    };
    let key = json!([name, rarity, star.unwrap_or(0), season]);
    let id = format!("{:x}", Sha256::digest(key.to_string()));
    Ok(json!({
        "id":id, "name":name, "rarity":rarity, "star":star, "season":season,
        "main_attribute_range":label(&v["MainAttributeRange"])
    }))
}

fn listing(v: &Value) -> Result<Value> {
    let mut result = identity(v)?;
    let in_stock = v["InStock"].as_bool().ok_or(BAD)?;
    let unit = if in_stock {
        Some(positive(&v["MinUnitPrice"])?)
    } else {
        if !v["MinUnitPrice"].is_null() && quantity(&v["MinUnitPrice"]) != Some(0) {
            return Err(BAD.into());
        }
        None
    };
    result["in_stock"] = in_stock.into();
    result["unit_price"] = unit.into();
    result["tiers"] = json!([]);
    result["detail_at"] = Value::Null;
    Ok(result)
}

pub(super) fn prices(search: &Search, payload: &Value, at: &str) -> Result<Value> {
    let results = payload["Results"].as_array().ok_or(BAD)?;
    let mut wanted: BTreeSet<_> = search.names.iter().map(String::as_str).collect();
    let mut groups: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    let mut ids = BTreeSet::new();
    for result in results {
        let query = result["Query"].as_str().ok_or(BAD)?.trim();
        let query = if search.exact {
            query
                .strip_prefix('"')
                .and_then(|q| q.strip_suffix('"'))
                .unwrap_or(query)
        } else {
            query
        };
        if !wanted.remove(query) {
            return Err(WRONG.into());
        }
        let matched = result["Matched"].as_bool().ok_or(BAD)?;
        let rows = match &result["Rows"] {
            Value::Array(v) if matched != v.is_empty() => v.as_slice(),
            Value::Null if !matched => &[],
            _ => return Err(BAD.into()),
        };
        // A negative result replaces obsolete quotes only for exact queries.
        if search.exact {
            groups.entry(query).or_default();
        }
        for item in rows {
            let name = label(&item["DisplayName"]).ok_or(BAD)?;
            if search.exact && name != query {
                return Err(WRONG.into());
            }
            let row = listing(item)?;
            if !ids.insert(row["id"].as_str().ok_or(BAD)?.to_owned()) {
                return Err(BAD.into());
            }
            groups.entry(name).or_default().push(row);
        }
    }
    if !wanted.is_empty() {
        return Err(BAD.into());
    }
    let entries: Vec<_> = groups.into_iter().map(|(name, rows)| {
        json!({"name":name, "checked_at":at, "matched":!rows.is_empty(), "rows":rows})
    }).collect();
    Ok(json!({"entries":entries}))
}

fn selected_row(entry: &Value) -> Result<(&[Value], usize)> {
    let rows = entry["rows"].as_array().ok_or(WRONG)?;
    let index = rows
        .iter()
        .position(|r| r["id"] == entry["selected_id"])
        .ok_or(WRONG)?;
    Ok((rows.as_slice(), index))
}

pub(super) fn detail_body(entry: &Value) -> Result<Value> {
    let (rows, index) = selected_row(entry)?;
    let row = &rows[index];
    let name = label(&row["name"]).ok_or(WRONG)?;
    let mut args = json!({"displayName":name});
    for key in ["rarity", "season"] {
        if let Some(text) = optional_label(&row[key])? {
            args[key] = text.into();
        }
    }
    if let Some(star) = row["star"].as_u64() {
        args["star"] = star.into();
    } else if rows.iter().any(|v| v["star"].is_number()) {
        // A name with both engraved and unengraved variants needs explicit 0.
        args["star"] = 0.into();
    }
    Ok(args)
}

pub(super) fn detail(selected: &Value, payload: &Value, at: &str) -> Result<Value> {
    let (rows, index) = selected_row(selected)?;
    if identity(payload)?["id"] != rows[index]["id"] {
        return Err(WRONG.into());
    }
    let levels = payload["PriceTiers"]
        .as_array()
        .filter(|v| v.len() <= 3)
        .ok_or(BAD)?;
    let mut tiers = Vec::new();
    let mut last = 0;
    let mut minimum = None;
    for level in levels {
        let unit = positive(&level["UnitPrice"])?;
        let qty = positive(&level["Count"])?;
        if unit <= last {
            return Err(BAD.into());
        }
        minimum.get_or_insert(unit);
        last = unit;
        tiers.push(json!({"unit_price":unit, "qty":qty}));
    }
    let min_ask = &payload["MinAskUnitPrice"];
    let max_ask = &payload["MaxAskUnitPrice"];
    if let Some(minimum) = minimum {
        if positive(min_ask)? != minimum || (!max_ask.is_null() && positive(max_ask)? < last) {
            return Err(BAD.into());
        }
    } else if !min_ask.is_null() || !max_ask.is_null() {
        return Err(BAD.into());
    }
    let mut rows = rows.to_vec();
    let row = &mut rows[index];
    row["unit_price"] = minimum.into();
    row["in_stock"] = minimum.is_some().into();
    row["tiers"] = Value::Array(tiers);
    row["detail_at"] = at.into();
    Ok(
        json!({"entries":[{"name":selected["name"], "checked_at":selected["checked_at"],
         "matched":true,"rows":rows}]}),
    )
}
