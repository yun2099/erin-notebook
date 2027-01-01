use super::{db_error, locations, KINDS};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

pub fn characters(db: &Connection) -> Result<Value, String> {
    let mut stmt = db
        .prepare(
            "SELECT c.id,p.account_alias,p.server_key,c.display_name
         FROM characters c JOIN profiles p ON c.profile_id=p.id
         ORDER BY p.account_alias,p.server_key,c.display_name",
        )
        .map_err(db_error)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "account": r.get::<_, String>(1)?,
                "server": r.get::<_, String>(2)?,
                "character": r.get::<_, String>(3)?,
            }))
        })
        .map_err(db_error)?;
    Ok(Value::Array(
        rows.collect::<rusqlite::Result<_>>().map_err(db_error)?,
    ))
}

pub fn history(db: &Connection, character_id: i64) -> Result<Value, String> {
    let mut stmt = db
        .prepare(
            "SELECT r.id,r.captured_at,r.source,r.status,l.kind,s.status,s.error
         FROM sync_runs r JOIN snapshots s ON s.run_id=r.id JOIN locations l ON l.id=s.location_id
         WHERE r.character_id=? ORDER BY r.captured_at DESC,r.id DESC",
        )
        .map_err(db_error)?;
    let mut rows = stmt.query([character_id]).map_err(db_error)?;
    let mut history = Vec::new();
    let mut last = None;
    while let Some(row) = rows.next().map_err(db_error)? {
        let id: i64 = row.get(0).map_err(db_error)?;
        let text = |col| row.get::<_, String>(col).map_err(db_error);
        if last != Some(id) {
            history.push(json!({
                "run_id": id, "captured_at": text(1)?, "source": text(2)?,
                "status": text(3)?, "locations": {},
            }));
            last = Some(id);
        }
        let run = history
            .last_mut()
            .ok_or("동기화 이력을 읽을 수 없습니다.")?;
        run["locations"][text(4)?] = json!({
            "status": text(5)?,
            "error": row.get::<_, Option<String>>(6).map_err(db_error)?,
        });
    }
    Ok(Value::Array(history))
}

struct Snapshot {
    id: i64,
    run: i64,
    at: String,
    source: String,
    status: String,
    error: Option<String>,
}

fn latest(
    db: &Connection,
    location: i64,
    run: Option<i64>,
    cutoff: Option<&str>,
    successful_only: bool,
) -> rusqlite::Result<Option<Snapshot>> {
    // Keep both cutoffs: importing a backdated file later must not rewrite
    // what the user actually knew at the time of an earlier run.
    db.query_row(
        "SELECT id,run_id,captured_at,source,status,error FROM snapshots
         WHERE location_id = ?1
           AND (?2 IS NULL OR (run_id <= ?2 AND captured_at <= ?3))
           AND (NOT ?4 OR status='ok')
         ORDER BY captured_at DESC,run_id DESC LIMIT 1",
        params![location, run, cutoff, successful_only],
        |r| {
            Ok(Snapshot {
                id: r.get(0)?,
                run: r.get(1)?,
                at: r.get(2)?,
                source: r.get(3)?,
                status: r.get(4)?,
                error: r.get(5)?,
            })
        },
    )
    .optional()
}

fn stock_lines(db: &Connection, ids: [Option<i64>; 3]) -> rusqlite::Result<Vec<Value>> {
    // NULL IDs represent unobserved locations. A successful empty location has
    // a real snapshot ID and contributes zero to every observed item.
    let mut stmt = db.prepare(
        "SELECT i.id,i.name,i.variant,i.external_key,
                SUM(CASE WHEN s.snapshot_id=?1 THEN s.qty ELSE 0 END),
                SUM(CASE WHEN s.snapshot_id=?2 THEN s.qty ELSE 0 END),
                SUM(CASE WHEN s.snapshot_id=?3 THEN s.qty ELSE 0 END),SUM(s.qty)
         FROM stock_lines s JOIN items i ON s.item_id=i.id
         WHERE s.snapshot_id IN (?1,?2,?3) GROUP BY i.id
         ORDER BY i.name,i.variant,i.id",
    )?;
    let rows = stmt.query_map(ids, |r| {
        let subtotal: i64 = r.get(7)?;
        Ok(json!({
            "item_id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?,
            "variant": r.get::<_, String>(2)?, "external_id": r.get::<_, Option<String>>(3)?,
            "bag": ids[0].is_some().then_some(r.get::<_, i64>(4)?),
            "personal": ids[1].is_some().then_some(r.get::<_, i64>(5)?),
            "shared": ids[2].is_some().then_some(r.get::<_, i64>(6)?),
            "subtotal": subtotal, "total": ids.iter().all(Option::is_some).then_some(subtotal),
        }))
    })?;
    rows.collect()
}

pub fn inventory(db: &Connection, character_id: i64, run_id: Option<i64>) -> Result<Value, String> {
    let tx = db.unchecked_transaction().map_err(db_error)?;
    let places = locations(&tx, character_id)?;
    let cutoff: Option<String> = if let Some(id) = run_id {
        let time = tx
            .query_row(
                "SELECT captured_at FROM sync_runs WHERE id=? AND character_id=?",
                [id, character_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_error)?;
        Some(time.ok_or("선택한 캐릭터의 동기화 이력이 아닙니다.")?)
    } else {
        None
    };

    let mut info = json!({});
    let mut ids = [None; 3];
    for (index, kind) in KINDS.iter().enumerate() {
        let loc = places[*kind];
        let current = latest(&tx, loc, run_id, cutoff.as_deref(), false).map_err(db_error)?;
        let status = current.as_ref().map_or("missing", |s| &s.status);
        let prior;
        let good = if status == "failed" {
            prior = latest(&tx, loc, run_id, cutoff.as_deref(), true).map_err(db_error)?;
            prior.as_ref()
        } else {
            current.as_ref()
        };
        info[*kind] = json!({
            "status": status, "error": current.as_ref().and_then(|s| s.error.as_deref()),
            "captured_at": good.map(|s| &s.at), "source": good.map(|s| &s.source),
            "run_id": good.map(|s| s.run),
        });
        ids[index] = good.map(|s| s.id);
    }
    let rows = stock_lines(&tx, ids).map_err(db_error)?;
    // Shared storage belongs to a profile, but gold always belongs to the
    // selected character. Apply the same two historical cutoffs as for stock.
    let balance: Option<(i64, String)> = tx
        .query_row(
            "SELECT g.amount,r.captured_at
         FROM sync_runs r JOIN gold_snapshots g ON g.run_id=r.id
         WHERE r.character_id=?1 AND r.status!='failed'
           AND (?2 IS NULL OR (r.id<=?2 AND r.captured_at<=?3))
         ORDER BY r.captured_at DESC,r.id DESC LIMIT 1",
            params![character_id, run_id, cutoff],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(db_error)?;
    let (gold, gold_at) = balance.unzip();
    tx.commit().map_err(db_error)?;
    Ok(json!({"locations": info, "rows": rows, "gold": gold, "gold_at": gold_at}))
}
