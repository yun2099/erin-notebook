//! Local inventory snapshots. A complete location replaces its own contents;
//! a failed location records an error without overwriting the last good count.

mod input;
mod read;
pub mod trends;

#[cfg(test)]
mod tests;

use chrono::{DateTime, SecondsFormat, Utc};
use input::{Item, Payload, KINDS, MAX_QTY};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::collections::HashMap;

pub use read::{characters, history, inventory};

const SCHEMA: &str = include_str!("../migrations/001_inventory.sql");
const CLI_SCHEMA: &str = include_str!("../migrations/002_cli_source.sql");
const GOLD_SCHEMA: &str = include_str!("../migrations/003_gold.sql");

fn db_error(error: rusqlite::Error) -> String {
    use rusqlite::ErrorCode;
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => {
            "다른 작업이 재고 DB를 사용 중입니다. 잠시 후 다시 시도하세요.".into()
        }
        _ => "재고 DB 작업에 실패했습니다. 파일과 저장 공간을 확인하세요.".into(),
    }
}

pub fn initialize(db: &Connection) -> Result<(), String> {
    // This startup connection is private until migration and the integrity
    // check finish. SQLite requires foreign_keys OFF when rebuilding a parent.
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=OFF;")
        .map_err(db_error)?;
    let result = (|| -> rusqlite::Result<()> {
        let tx = db.unchecked_transaction()?;
        tx.execute_batch(SCHEMA)?;
        let supports_cli:bool = tx.query_row(
            "SELECT instr(sql, '''cli''') > 0 FROM sqlite_schema WHERE type='table' AND name='sync_runs'",
            [], |r| r.get(0))?;
        if !supports_cli {
            tx.execute_batch(CLI_SCHEMA)?;
            if tx.prepare("PRAGMA foreign_key_check")?.exists([])? {
                return Err(rusqlite::Error::InvalidQuery);
            }
        }
        tx.execute_batch(GOLD_SCHEMA)?;
        tx.commit()
    })();
    db.pragma_update(None, "foreign_keys", true)
        .map_err(db_error)?;
    result.map_err(db_error)
}

pub fn validate(payload: &Value) -> Result<(), String> {
    Payload::parse(payload).map(|_| ())
}

fn ensure_character(db: &Connection, data: &Payload) -> rusqlite::Result<i64> {
    let profile = params![data.account, data.server];
    db.execute(
        "INSERT INTO profiles(account_alias,server_key) VALUES (?,?) ON CONFLICT DO NOTHING",
        profile,
    )?;
    let pid: i64 = db.query_row(
        "SELECT id FROM profiles WHERE account_alias=? AND server_key=?",
        profile,
        |r| r.get(0),
    )?;
    db.execute(
        "INSERT INTO characters(profile_id,character_key,display_name)
         VALUES (?1,?2,?2) ON CONFLICT DO NOTHING",
        params![pid, data.character],
    )?;
    let cid: i64 = db.query_row(
        "SELECT id FROM characters WHERE profile_id=? AND character_key=?",
        params![pid, data.character],
        |r| r.get(0),
    )?;
    for kind in KINDS {
        db.execute(
            "INSERT INTO locations(profile_id,character_id,kind) VALUES(?,?,?) ON CONFLICT DO NOTHING",
            params![pid, (kind != "shared").then_some(cid), kind],
        )?;
    }
    Ok(cid)
}

fn locations(db: &Connection, cid: i64) -> Result<HashMap<String, i64>, String> {
    let mut stmt = db
        .prepare(
            "SELECT l.kind,l.id FROM locations l JOIN characters c ON l.profile_id=c.profile_id
         WHERE c.id=? AND (l.character_id=c.id OR l.kind='shared')",
        )
        .map_err(db_error)?;
    let rows = stmt
        .query_map([cid], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(db_error)?;
    let map: HashMap<String, i64> = rows.collect::<rusqlite::Result<_>>().map_err(db_error)?;
    if !KINDS.iter().all(|k| map.contains_key(*k)) {
        return Err("등록된 캐릭터의 보관 위치를 찾을 수 없습니다.".into());
    }
    Ok(map)
}

fn save_lines(db: &Connection, snapshot_id: i64, entries: &[Item]) -> Result<(), String> {
    // Official IDs and local names are intentionally separate namespaces.
    let mut by_key = db
        .prepare_cached("SELECT id,name FROM items WHERE external_key=? AND variant=?")
        .map_err(db_error)?;
    let mut by_name = db
        .prepare_cached(
            "SELECT id,name FROM items WHERE external_key IS NULL AND name=? AND variant=?",
        )
        .map_err(db_error)?;
    let mut insert = db
        .prepare_cached("INSERT INTO items(name,external_key,variant) VALUES(?,?,?)")
        .map_err(db_error)?;
    let mut totals: HashMap<i64, i64> = HashMap::new();
    for entry in entries.iter().filter(|x| x.qty > 0) {
        let (lookup, key) = if let Some(key) = &entry.external_id {
            (&mut by_key, key)
        } else {
            (&mut by_name, &entry.name)
        };
        let existing: Option<(i64, String)> = lookup
            .query_row(params![key, entry.variant], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(db_error)?;
        let id = if let Some((id, name)) = existing {
            if name != entry.name {
                return Err(format!(
                    "외부 ID {key}에 서로 다른 품목명이 지정되었습니다. 구분 값을 확인하세요."
                ));
            }
            id
        } else {
            insert
                .insert(params![entry.name, entry.external_id, entry.variant])
                .map_err(db_error)?
        };
        let total = totals.entry(id).or_default();
        *total += entry.qty;
        if *total > MAX_QTY {
            return Err(format!(
                "{} 수량 합계가 허용 범위를 초과했습니다.",
                entry.name
            ));
        }
    }
    let mut line = db
        .prepare_cached("INSERT INTO stock_lines(snapshot_id,item_id,qty) VALUES (?,?,?)")
        .map_err(db_error)?;
    for (id, count) in totals {
        line.execute(params![snapshot_id, id, count])
            .map_err(db_error)?;
    }
    Ok(())
}

fn utc(when: DateTime<Utc>) -> String {
    when.to_rfc3339_opts(SecondsFormat::Micros, false)
}

pub fn sync(db: &mut Connection, payload: &Value) -> Result<Value, String> {
    sync_with_gold(db, payload, None)
}

/// Gold comes from the CLI adapter, not the public JSON/CSV transfer format.
/// Missing observations leave the most recent balance and its timestamp intact.
pub fn sync_with_gold(
    db: &mut Connection,
    payload: &Value,
    gold: Option<i64>,
) -> Result<Value, String> {
    let data = Payload::parse(payload)?;
    if gold.is_some_and(|amount| amount < 0) {
        return Err("골드는 0 이상의 정수여야 합니다.".into());
    }
    let count = data.locations.values().filter(|l| l.complete).count();
    let gold = gold.filter(|_| count > 0);
    let digest = data.digest()?;
    let started = utc(Utc::now());
    let captured = match &data.captured_at {
        Some(when) => utc(DateTime::parse_from_rfc3339(when)
            .map_err(|_| "조회 시각을 확인하세요.")?
            .with_timezone(&Utc)),
        None => started.clone(),
    };

    // Lock before inspecting request_id so two simultaneous retries cannot race.
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_error)?;
    if let Some(key) = &data.request_id {
        let existing: Option<(i64, i64, String, Option<String>)> = tx
            .query_row(
                "SELECT id,character_id,status,payload_hash FROM sync_runs WHERE request_id=?",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(db_error)?;
        if let Some((run, cid, status, previous)) = existing {
            // Keep the original request hash compatible with pre-gold databases.
            let previous_gold: Option<i64> = tx
                .query_row(
                    "SELECT amount FROM gold_snapshots WHERE run_id=?",
                    [run],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db_error)?;
            if previous != digest || previous_gold != gold {
                return Err(
                    "이미 사용한 request_id입니다. 변경된 자료에는 새 ID를 지정하세요.".into(),
                );
            }
            tx.commit().map_err(db_error)?;
            return Ok(json!({"character_id": cid, "run_id": run, "status": status}));
        }
    }

    let cid = ensure_character(&tx, &data).map_err(db_error)?;
    let places = locations(&tx, cid)?;
    let status = if count == 0 {
        "failed"
    } else if count == data.locations.len() {
        "ok"
    } else {
        "partial"
    };
    tx.execute(
        "INSERT INTO sync_runs(character_id,request_id,payload_hash,source,captured_at,started_at,status)
         VALUES(?,?,?,?,?,?,?)",
        params![cid, data.request_id, digest, data.source, captured, started, status],
    ).map_err(db_error)?;
    let run_id = tx.last_insert_rowid();
    if let Some(amount) = gold {
        tx.execute(
            "INSERT INTO gold_snapshots(run_id,amount) VALUES (?,?)",
            params![run_id, amount],
        )
        .map_err(db_error)?;
    }
    for (kind, entry) in &data.locations {
        let (state, message) = if entry.complete {
            ("ok", None)
        } else {
            (
                "failed",
                Some(
                    entry
                        .error
                        .as_deref()
                        .filter(|e| !e.is_empty())
                        .unwrap_or("일부 재고를 조회하지 못했습니다."),
                ),
            )
        };
        tx.execute(
            "INSERT INTO snapshots(run_id,location_id,source,captured_at,status,error) VALUES(?,?,?,?,?,?)",
            params![run_id, places[kind], data.source, captured, state, message],
        ).map_err(db_error)?;
        if entry.complete {
            let items = entry
                .items
                .as_deref()
                .ok_or("완료한 위치의 목록이 누락됐습니다.")?;
            save_lines(&tx, tx.last_insert_rowid(), items)?;
        }
    }
    tx.execute(
        "UPDATE sync_runs SET finished_at=? WHERE id=?",
        params![utc(Utc::now()), run_id],
    )
    .map_err(db_error)?;
    tx.commit().map_err(db_error)?;
    Ok(json!({"character_id": cid, "run_id": run_id, "status": status}))
}
