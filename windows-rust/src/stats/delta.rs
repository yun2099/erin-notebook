//! Compare the two captures themselves, without inheriting stock from
//! unrelated syncs (even those by another character using shared storage).
use super::{db_error, label, opt_str, Result};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};

pub(super) struct Pair {
    pub before: i64,
    pub after: i64,
    locations: Vec<String>,
}

#[derive(Serialize)]
pub(super) struct Change {
    item: String,
    before: i64,
    after: i64,
    pub change: i64,
}

fn capture(db: &Connection, character: i64, run: i64) -> Result<Vec<(i64, String)>> {
    let mut stmt = db
        .prepare(
            "SELECT l.id,l.kind FROM snapshots s JOIN locations l ON s.location_id=l.id
         JOIN characters c ON l.profile_id=c.profile_id
         WHERE s.run_id=? AND s.status='ok' AND c.id=? AND (l.character_id=c.id OR l.kind='shared')
         ORDER BY l.id",
        )
        .map_err(db_error)?;
    let rows = stmt
        .query_map([run, character], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(db_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_error)
}

impl Pair {
    pub fn new(db: &Connection, data: &Value, character: i64) -> Result<Self> {
        let key = |k: &str| {
            data[k]
                .as_i64()
                .ok_or("활동 전후 동기화 기록을 모두 선택하세요.")
        };
        let (before, after) = (key("before_run")?, key("after_run")?);
        // The inventory writer normalizes captured_at to UTC with fixed precision.
        let valid: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_runs b JOIN sync_runs a ON b.character_id=a.character_id
             WHERE b.id=? AND a.id=? AND b.character_id=? AND b.status='ok' AND a.status='ok'
             AND b.captured_at<a.captured_at)",
            [before, after, character],
            |r| r.get(0),
        ).map_err(db_error)?;
        if !valid {
            return Err("같은 캐릭터의 정상 동기화 두 건을 시간순으로 선택하세요. 조회 시각은 달라야 합니다.".into());
        }
        let locations = capture(db, character, before)?;
        if locations.is_empty() || locations != capture(db, character, after)? {
            return Err("활동 전후에 정상 조회한 가방·보관함 위치가 일치해야 합니다.".into());
        }
        Ok(Self {
            before,
            after,
            locations: locations.into_iter().map(|(_, k)| k).collect(),
        })
    }

    fn changes(&self, db: &Connection, item: Option<&str>) -> Result<(Vec<Change>, Vec<String>)> {
        let mut stmt = db.prepare(
            "SELECT i.name,COUNT(DISTINCT l.item_id),
                    SUM(CASE WHEN s.run_id=?1 THEN l.qty ELSE 0 END),
                    SUM(CASE WHEN s.run_id=?2 THEN l.qty ELSE 0 END)
             FROM snapshots s JOIN stock_lines l ON l.snapshot_id=s.id JOIN items i ON l.item_id=i.id
             WHERE s.run_id IN (?1,?2) AND s.status='ok' AND (?3 IS NULL OR i.name=?3)
             GROUP BY i.name ORDER BY i.name",
        ).map_err(db_error)?;
        let mut rows = stmt
            .query(params![self.before, self.after, item])
            .map_err(db_error)?;
        let (mut changes, mut ambiguous) = (Vec::new(), Vec::new());
        while let Some(row) = rows.next().map_err(db_error)? {
            let name = row.get::<_, String>(0).map_err(db_error)?;
            if row.get::<_, i64>(1).map_err(db_error)? > 1 {
                ambiguous.push(name);
                continue;
            }
            let before = row.get::<_, i64>(2).map_err(db_error)?;
            let after = row.get::<_, i64>(3).map_err(db_error)?;
            if item.is_some() || before != after {
                changes.push(Change {
                    item: name,
                    before,
                    after,
                    change: after - before,
                });
            }
        }
        Ok((changes, ambiguous))
    }

    pub fn one(&self, db: &Connection, item: &str) -> Result<Change> {
        let (mut changes, ambiguous) = self.changes(db, Some(item))?;
        if !ambiguous.is_empty() {
            return Err(
                "동일한 이름의 품목이 여러 개입니다. 아이템을 구분하여 직접 입력하세요.".into(),
            );
        }
        // A complete capture with no row for an item means zero copies.
        Ok(changes.pop().unwrap_or_else(|| Change {
            item: item.into(),
            before: 0,
            after: 0,
            change: 0,
        }))
    }
}

pub(super) fn compare(db: &Connection, data: &Value, character: i64) -> Result<Value> {
    let pair = Pair::new(db, data, character)?;
    let item = label(opt_str(&data["item"], "아이템")?, "아이템", 160, false)?;
    if item.is_empty() {
        let (changed, ambiguous) = pair.changes(db, None)?;
        Ok(json!({"locations":pair.locations,"changed":changed,"ambiguous":ambiguous}))
    } else {
        let mut result = json!(pair.one(db, &item)?);
        result["locations"] = json!(pair.locations);
        Ok(result)
    }
}
