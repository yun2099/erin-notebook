//! Last known, named crafting and altering recipes. A CLI list may be filtered.
//! Each observed recipe replaces its own snapshot, never the rest of the list.

#[cfg(test)]
mod tests;

use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, TransactionBehavior};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MAX_QTY: i64 = 1_000_000_000_000;
const UPSERT: &str = "
    INSERT INTO master_items(topic, display_name, variant, updated_at, item_json)
    VALUES (?1, ?2, ?3, ?4, ?5)
    ON CONFLICT(topic, display_name, variant) DO UPDATE SET
        updated_at=excluded.updated_at, item_json=excluded.item_json";

fn db_error(_: rusqlite::Error) -> String {
    "제작·가공 DB 작업에 실패했습니다. 파일과 저장 공간을 확인하세요.".into()
}

pub fn initialize(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS master_items (
             topic TEXT NOT NULL CHECK(topic IN ('craft','alter')),
             display_name TEXT NOT NULL,
             variant TEXT NOT NULL,
             updated_at TEXT NOT NULL,
             item_json TEXT NOT NULL CHECK(json_valid(item_json)),
             PRIMARY KEY(topic, display_name, variant)
         ) WITHOUT ROWID;",
    )
    .map_err(db_error)
}

#[derive(Default)]
struct Section {
    items: Vec<Value>,
    updated_at: Option<String>,
}

impl Section {
    fn finish(self) -> Value {
        let mut result = json!({"count": self.items.len(), "updated_at": self.updated_at});
        result["items"] = Value::Array(self.items);
        result
    }
}

pub fn read(db: &Connection) -> Result<Value, String> {
    let mut craft = Section::default();
    let mut alter = Section::default();
    // One query keeps both sections on the same SQLite snapshot.
    let mut query = db
        .prepare(
            "SELECT topic, updated_at, item_json FROM master_items
             ORDER BY topic, display_name, variant",
        )
        .map_err(db_error)?;
    let mut rows = query.query([]).map_err(db_error)?;
    while let Some(row) = rows.next().map_err(db_error)? {
        let topic: String = row.get(0).map_err(db_error)?;
        let updated_at: String = row.get(1).map_err(db_error)?;
        let encoded: String = row.get(2).map_err(db_error)?;
        let section = match topic.as_str() {
            "craft" => &mut craft,
            "alter" => &mut alter,
            _ => return Err("알 수 없는 제작·가공 분류입니다.".into()),
        };
        section.updated_at = section.updated_at.take().max(Some(updated_at));
        section.items.push(
            serde_json::from_str(&encoded)
                .map_err(|_| "저장한 제작·가공 항목을 읽을 수 없습니다.")?,
        );
    }
    let mut result = json!({});
    result["craft"] = craft.finish();
    result["alter"] = alter.finish();
    Ok(result)
}

fn label(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| {
        !s.trim().is_empty() && s.chars().count() <= 160 && !s.chars().any(char::is_control)
    })
}

fn quantity(value: &Value, min: i64) -> Option<i64> {
    value.as_i64().filter(|n| (min..=MAX_QTY).contains(n))
}

// Only copy documented scalar fields. In particular don't persist free-form
// diagnostics, character identifiers, or arbitrary nested ingredient metadata.
fn recipe(row: &Value, name: &str, craft: bool) -> Option<Value> {
    let (available, produced, materials) = if craft {
        ("Craftable", "ProducedPerCraft", "Ingredients")
    } else {
        ("Alterable", "ProducedPerWork", "MissingIngredients")
    };
    let mut item = json!({"DisplayName": name});
    item[available] = row[available].as_bool()?.into();
    item[produced] = quantity(&row[produced], 1)?.into();
    if craft {
        let variant = &row["Variant"];
        if !variant.is_null() && variant != "" {
            if !variant.is_i64() && label(variant).is_none() {
                return None;
            }
            item["Variant"] = variant.clone();
        }
        for key in ["SuccessRate", "CriticalSuccessRate"] {
            let rate = &row[key];
            if !rate.is_null() {
                if !(0.0..=100.0).contains(&rate.as_f64()?) {
                    return None;
                }
                item[key] = rate.clone();
            }
        }
    }
    if let Some(reason) = row["Reason"].as_str() {
        if matches!(
            reason,
            "insufficient_living_skill_level"
                | "insufficient_facility_level"
                | "insufficient_decor_score"
                | "not_enough_ingredient"
                | "ingredient_locked"
                | "insufficient_transfer_cost"
                | "queue_full"
        ) {
            item["Reason"] = reason.into();
        }
    }
    // Altering lists shortages only. A missing list is not a full recipe,
    // and it must not inherit shortages from the previous observation.
    if craft || !row[materials].is_null() {
        let mut ingredients = Vec::new();
        for part in row[materials].as_array()? {
            ingredients.push(json!({
                "DisplayName": label(&part["DisplayName"])?,
                "Required": quantity(&part["Required"], 1)?,
                "Owned": quantity(&part["Owned"], 0)?
            }));
        }
        item[materials] = Value::Array(ingredients);
    }
    Some(item)
}

type Batch = BTreeMap<(String, String), String>;

fn batch(body: &Value, craft: bool) -> Result<Batch, &'static str> {
    if body["ok"] == false
        || body["success"] == false
        || body["isError"] == true
        || !body["error"].is_null()
    {
        return Err("조회 오류가 발생했습니다.");
    }
    if craft {
        match body["craftingUnlocked"].as_bool() {
            Some(true) => (),
            Some(false) => return Err("제작 기능이 아직 잠겨 있습니다."),
            None => return Err("제작 해금 상태를 확인할 수 없습니다."),
        }
    }
    let rows = body["items"]
        .as_array()
        .ok_or("목록 형식이 올바르지 않습니다.")?;
    if rows.is_empty() {
        return Err("조회한 목록이 비어 있습니다.");
    }
    let mut items = Batch::new();
    for row in rows {
        let name = label(&row["DisplayName"]).ok_or("항목 이름을 확인하세요.")?;
        let item = recipe(row, name, craft).ok_or("항목 형식이나 수량을 확인하세요.")?;
        // Keep numeric and text variants distinct, including an absent variant.
        let variant = item["Variant"].to_string();
        if items
            .insert((name.to_owned(), variant), item.to_string())
            .is_some()
        {
            return Err("이름과 종류가 같은 항목이 중복되었습니다.");
        }
    }
    Ok(items)
}

pub fn save(
    db: &mut Connection,
    craft: Option<Value>,
    alter: Option<Value>,
) -> Result<Value, String> {
    let mut warnings = Vec::new();
    let mut batches = Vec::new();
    for (topic, name, input) in [("craft", "제작", craft), ("alter", "가공", alter)] {
        let Some(body) = input else { continue };
        match batch(&body, topic == "craft") {
            Ok(items) => batches.push((topic, items)),
            Err(reason) => warnings.push(format!("{name} 목록을 유지합니다. {reason}")),
        }
    }
    let mut result = if batches.is_empty() {
        read(db)?
    } else {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true);
        {
            let mut insert = tx.prepare(UPSERT).map_err(db_error)?;
            for (topic, items) in batches {
                for ((name, variant), encoded) in items {
                    insert
                        .execute(params![topic, name, variant, now, encoded])
                        .map_err(db_error)?;
                }
            }
        }
        let snapshot = read(&tx)?;
        tx.commit().map_err(db_error)?;
        snapshot
    };
    result["warnings"] = json!(warnings);
    Ok(result)
}
