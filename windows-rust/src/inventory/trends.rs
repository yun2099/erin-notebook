//! Time series use the same profile and two historical cutoffs as inventory::read.
//! A location is unknown until its first successful snapshot, then an omitted
//! item on a successful snapshot means zero. A failed location contributes no data.
use super::{db_error, locations, utc, KINDS};
use chrono::{TimeDelta, Utc};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

type Result<T> = std::result::Result<T, String>;

fn catalog(db: &Connection, ids: [i64; 3]) -> Result<BTreeMap<String, Vec<i64>>> {
    // All dates, but only the selected character's locations. A local item that
    // exists solely because of a probability entry is not an observed holding.
    let mut stmt = db
        .prepare(
            "SELECT i.name,i.id FROM items i WHERE i.id IN (
           SELECT sl.item_id FROM snapshots s JOIN stock_lines sl ON sl.snapshot_id=s.id
           WHERE s.location_id IN (?1,?2,?3) AND s.status='ok'
         )",
        )
        .map_err(db_error)?;
    let mut rows = stmt.query(ids).map_err(db_error)?;
    let mut names = BTreeMap::<String, Vec<i64>>::new();
    while let Some(row) = rows.next().map_err(db_error)? {
        names
            .entry(row.get(0).map_err(db_error)?)
            .or_default()
            .push(row.get(1).map_err(db_error)?);
    }
    Ok(names)
}

fn series(points: Vec<Value>, key: &str) -> Value {
    let amounts = points.iter().filter_map(|p| p[key].as_i64());
    let latest = amounts.clone().next_back();
    let change = if points.len() > 1 {
        latest
            .zip(amounts.clone().next())
            .map(|(last, first)| last - first)
    } else {
        None
    };
    let mut out = json!({"count":points.len(),"latest":latest,"min":amounts.clone().min(),
        "max":amounts.max(),"net_change":change});
    out["points"] = Value::Array(points);
    out
}

fn gold(db: &Connection, character: i64, since: &str) -> Result<Value> {
    let mut stmt = db
        .prepare(
            "SELECT r.id,r.captured_at,g.amount FROM sync_runs r
         JOIN gold_snapshots g ON g.run_id=r.id
         WHERE r.character_id=?1 AND r.status!='failed' AND r.captured_at>=?2
         ORDER BY r.captured_at,r.id",
        )
        .map_err(db_error)?;
    let rows = stmt
        .query_map(params![character, since], |row| {
            Ok(
                json!({"run_id":row.get::<_,i64>(0)?,"captured_at":row.get::<_,String>(1)?,
            "amount":row.get::<_,i64>(2)?}),
            )
        })
        .map_err(db_error)?;
    Ok(series(
        rows.collect::<rusqlite::Result<_>>().map_err(db_error)?,
        "amount",
    ))
}

// The query walks capture times, but a later import may have been backdated.
// For each location retain the latest candidates in increasing run-ID order.
// A later capture with a lower ID supersedes every higher ID for all future
// lookups. Thus binary search enforces run_id <= point.run_id as in read.rs.
#[derive(Default)]
struct Carry(Vec<(i64, i64)>);

impl Carry {
    fn observe(&mut self, run: i64, qty: Option<i64>) -> Option<i64> {
        if let Some(qty) = qty {
            while self.0.last().is_some_and(|&(id, _)| id > run) {
                self.0.pop();
            }
            self.0.push((run, qty));
            Some(qty)
        } else {
            let end = self.0.partition_point(|&(id, _)| id <= run);
            self.0[..end].last().map(|&(_, n)| n)
        }
    }
}

fn stock(db: &Connection, ids: [i64; 3], variants: &[i64], since: &str) -> Result<Value> {
    // Pivot by run, not by snapshot. Missing locations are NULL, successful
    // empty locations are zero. All earlier history must seed the carry.
    let mut stmt = db
        .prepare(
            "WITH observed AS (
           SELECT s.run_id,s.captured_at,s.location_id,COALESCE(SUM(sl.qty),0) AS amount
           FROM snapshots s LEFT JOIN stock_lines sl ON sl.snapshot_id=s.id
             AND sl.item_id IN (SELECT value FROM json_each(?4))
           WHERE s.location_id IN (?1,?2,?3) AND s.status='ok'
           GROUP BY s.id
         )
         SELECT run_id,captured_at,
            MAX(CASE WHEN location_id=?1 THEN amount END),
            MAX(CASE WHEN location_id=?2 THEN amount END),
            MAX(CASE WHEN location_id=?3 THEN amount END)
         FROM observed GROUP BY captured_at,run_id ORDER BY captured_at,run_id",
        )
        .map_err(db_error)?;
    let mut rows = stmt
        .query(params![ids[0], ids[1], ids[2], json!(variants).to_string()])
        .map_err(db_error)?;
    let mut history: [Carry; 3] = Default::default();
    let mut points = Vec::new();
    while let Some(row) = rows.next().map_err(db_error)? {
        let run: i64 = row.get(0).map_err(db_error)?;
        let at: String = row.get(1).map_err(db_error)?;
        let mut values = [None; 3];
        for (index, carry) in history.iter_mut().enumerate() {
            values[index] = carry.observe(run, row.get(index + 2).map_err(db_error)?);
        }
        if at.as_str() < since {
            continue;
        }
        let subtotal = values
            .iter()
            .copied()
            .flatten()
            .try_fold(0_i64, i64::checked_add)
            .ok_or("품목 합계가 계산 범위를 초과했습니다.")?;
        let total = values.iter().all(Option::is_some).then_some(subtotal);
        points.push(json!({"run_id":run,"captured_at":at,
            "bag":values[0],"personal":values[1],"shared":values[2],"subtotal":subtotal,"total":total}));
    }
    Ok(series(points, "subtotal"))
}

pub fn read(
    db: &Connection,
    character_id: i64,
    days: Option<i64>,
    item: Option<&str>,
    item_id: Option<i64>,
) -> Result<Value> {
    let since = match days {
        None => String::new(),
        Some(days @ 1..=3650) => utc(Utc::now() - TimeDelta::days(days)),
        _ => return Err("기간은 1일에서 3650일 사이로 선택하세요.".into()),
    };
    if item.is_some() && item_id.is_some() {
        return Err("품목명 또는 품목 ID 중 하나만 지정하세요.".into());
    }
    let tx = db.unchecked_transaction().map_err(db_error)?;
    let places = locations(&tx, character_id)?;
    let ids = KINDS.map(|k| places[k]);
    let names = catalog(&tx, ids)?;
    let selected = if let Some(id) = item_id {
        Some(
            names
                .iter()
                .find(|(_, ids)| ids.contains(&id))
                .ok_or("선택한 캐릭터의 재고 이력에 없는 품목 ID입니다.")?,
        )
    } else if let Some(name) = item {
        Some(
            names
                .get_key_value(name.trim())
                .ok_or("선택한 캐릭터의 재고 이력에 없는 품목명입니다.")?,
        )
    } else {
        None
    };
    let item = if let Some((name, variants)) = selected {
        let selected_ids = if item_id.is_some() {
            item_id.as_slice()
        } else {
            variants.as_slice()
        };
        let mut result = stock(&tx, ids, selected_ids, &since)?;
        result["name"] = json!(name);
        result["item_id"] = json!(item_id);
        result["multiple_variants"] = json!(item_id.is_none() && variants.len() > 1);
        result
    } else {
        Value::Null
    };
    let gold = gold(&tx, character_id, &since)?;
    tx.commit().map_err(db_error)?;
    let mut result = json!({"items":names.keys().collect::<Vec<_>>()});
    result["item"] = item;
    result["gold"] = gold;
    Ok(result)
}
