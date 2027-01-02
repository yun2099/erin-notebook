//! Read-only projection of the official crafting and altering snapshots.
#[cfg(test)]
mod tests;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Number, Value};
use sha2::{Digest, Sha256};

#[derive(Deserialize, Serialize)]
pub(crate) struct Part {
    #[serde(rename(deserialize = "DisplayName"))]
    pub name: String,
    #[serde(rename(deserialize = "Required"))]
    pub qty: u64,
}

#[derive(Deserialize, Serialize)]
struct Shortage {
    #[serde(flatten)]
    part: Part,
    #[serde(rename(deserialize = "Owned"))]
    owned: u64,
}

#[derive(Serialize)]
pub(crate) struct Recipe {
    pub id: String,
    kind: String,
    pub name: String,
    pub variant: String,
    pub variant_type: &'static str,
    updated_at: String,
    available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    pub yield_qty: u64,
    pub inputs: Vec<Part>,
    missing_inputs: Vec<Shortage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success_rate: Option<Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critical_success_rate: Option<Number>,
}

fn db_error(_: rusqlite::Error) -> String {
    "공식 목록 DB를 읽을 수 없습니다.".into()
}

pub(crate) fn load(db: &Connection, craft_only: bool) -> Result<Vec<Recipe>, String> {
    let mut stmt = db
        .prepare(
            "SELECT topic, display_name, variant, updated_at, item_json
             FROM master_items WHERE topic='craft' OR (NOT ?1 AND topic='alter')
             ORDER BY topic, display_name, json_extract(variant,'$')",
        )
        .map_err(db_error)?;
    let mut rows = stmt.query([craft_only]).map_err(db_error)?;
    let mut recipes = Vec::new();
    const INVALID: &str = "저장된 공식 목록 형식을 확인하세요.";
    while let Some(row) = rows.next().map_err(db_error)? {
        let text = |index| row.get::<_, String>(index).map_err(db_error);
        let kind = text(0)?;
        let name = text(1)?;
        let raw_variant: Value = serde_json::from_str(&text(2)?).map_err(|_| INVALID)?;
        // Keep existing IDs stable. Numeric 1 and string "1" are distinct variants.
        let identity = json!([kind, name, raw_variant]);
        let id = format!("{:x}", Sha256::digest(identity.to_string()));
        let (variant_type, variant) = match raw_variant {
            Value::Null => ("none", String::new()),
            Value::String(s) => ("text", s),
            Value::Number(n) if n.is_i64() => ("number", n.to_string()),
            _ => return Err(INVALID.into()),
        };
        let mut item: Value = serde_json::from_str(&text(4)?).map_err(|_| INVALID)?;
        // Only Ingredients contains a complete bill of materials. A shortage
        // seen at collection time is shown separately and never used as input.
        let (available, produced, inputs, missing_inputs) = if kind == "craft" {
            let inputs = serde_json::from_value(item["Ingredients"].take()).map_err(|_| INVALID)?;
            ("Craftable", "ProducedPerCraft", inputs, vec![])
        } else {
            let missing = if item["MissingIngredients"].is_null() {
                vec![]
            } else {
                serde_json::from_value(item["MissingIngredients"].take()).map_err(|_| INVALID)?
            };
            ("Alterable", "ProducedPerWork", vec![], missing)
        };
        recipes.push(Recipe {
            id,
            kind,
            name,
            variant,
            variant_type,
            updated_at: text(3)?,
            available: item[available].as_bool().ok_or(INVALID)?,
            reason: item["Reason"].as_str().map(str::to_owned),
            yield_qty: item[produced].as_u64().filter(|&n| n > 0).ok_or(INVALID)?,
            inputs,
            missing_inputs,
            success_rate: item["SuccessRate"].as_number().cloned(),
            critical_success_rate: item["CriticalSuccessRate"].as_number().cloned(),
        });
    }
    Ok(recipes)
}

pub fn read(db: &Connection) -> Result<Value, String> {
    Ok(json!({"recipes": load(db, false)?}))
}
