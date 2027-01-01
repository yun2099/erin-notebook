//! Latest market-board observation per canonical item. Each full list refresh
//! replaces earlier tiers so an older stock count cannot price a newer listing.
use super::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Deserialize;
use serde_json::{json, Value};

fn db_error(_: rusqlite::Error) -> String {
    "거래소 시세 DB를 확인할 수 없습니다. 파일과 저장 공간을 확인하세요.".into()
}

pub(crate) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS market_cache (
            display_name TEXT PRIMARY KEY,
            checked_at TEXT NOT NULL,
            rows_json TEXT NOT NULL CHECK(json_valid(rows_json) AND json_type(rows_json)='array')
        ) WITHOUT ROWID;",
    )
    .map_err(db_error)
}

fn decode(row: &Row<'_>) -> rusqlite::Result<Value> {
    let text: String = row.get(2)?;
    let rows: Vec<Value> = serde_json::from_str(&text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(
        json!({"name":row.get::<_,String>(0)?, "checked_at":row.get::<_,String>(1)?,
        "matched":!rows.is_empty(), "rows":rows}),
    )
}

pub(crate) fn read(db: &Connection) -> Result<Value> {
    let mut stmt = db
        .prepare(
            "SELECT display_name,checked_at,rows_json FROM market_cache
         ORDER BY checked_at DESC,display_name",
        )
        .map_err(db_error)?;
    let entries = stmt
        .query_map([], decode)
        .map_err(db_error)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db_error)?;
    Ok(json!({"entries":entries}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selector {
    id: String,
}

// Only a server-generated ID from the recorded listing may request a detail.
pub(crate) fn entry(db: &Connection, input: &Value) -> Result<Value> {
    let selector: Selector = serde_json::from_value(input.clone())
        .map_err(|_| "거래소 목록에서 상세 조회할 항목을 선택하세요.")?;
    if selector.id.len() != 64 || !selector.id.bytes().all(|v| v.is_ascii_hexdigit()) {
        return Err("거래소 항목 ID가 올바르지 않습니다.".into());
    }
    let mut item = db
        .query_row(
            "SELECT display_name,checked_at,rows_json FROM market_cache
         WHERE EXISTS (SELECT 1 FROM json_each(rows_json)
                       WHERE json_extract(value,'$.id')=?1)",
            [&selector.id],
            decode,
        )
        .optional()
        .map_err(db_error)?
        .ok_or("거래소 목록을 다시 조회한 뒤 선택하세요.")?;
    item["selected_id"] = selector.id.into();
    Ok(item)
}

// Input is a validated report returned by Engine, never an HTTP request body.
// The HTTP CLI sync guard covers the read, CLI lookup and commit together.
pub(crate) fn save(db: &Connection, report: &Value) -> Result<Value> {
    const INVALID: &str = "거래소 시세를 저장할 수 없습니다.";
    let entries = report["entries"].as_array().ok_or(INVALID)?;
    let tx = db.unchecked_transaction().map_err(db_error)?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO market_cache(display_name,checked_at,rows_json) VALUES(?1,?2,?3)
             ON CONFLICT(display_name) DO UPDATE
             SET checked_at=excluded.checked_at,rows_json=excluded.rows_json",
            )
            .map_err(db_error)?;
        for item in entries {
            let name = item["name"].as_str().ok_or(INVALID)?;
            let checked_at = item["checked_at"].as_str().ok_or(INVALID)?;
            let rows = item["rows"].as_array().ok_or(INVALID)?;
            let text = serde_json::to_string(rows).map_err(|_| INVALID)?;
            stmt.execute(params![name, checked_at, text])
                .map_err(db_error)?;
        }
    }
    tx.commit().map_err(db_error)?;
    Ok(report.clone())
}
