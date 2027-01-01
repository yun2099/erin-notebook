//! Timestamps use Unix seconds. Boundaries are calculated for every request in
//! Korean standard time, never from the Windows locale or the last app launch.
use super::{amount, db_error, Offer, Result, MAX_TOTAL};
use chrono::{DateTime, SecondsFormat};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;

const DAY: i64 = 86400;
const WEEK: i64 = DAY * 7;

pub(super) struct Calendar {
    pub hour: i64,
    pub day: i64,
    now: i64,
    daily: i64,
    weekly: i64,
}

#[derive(Default)]
pub(super) struct Usage {
    pub used: u64,
    pub last_record: Option<Last>,
}

#[derive(Serialize)]
pub(super) struct Last {
    id: i64,
    count: u64,
    at: String,
}

fn iso(seconds: i64) -> Option<String> {
    DateTime::from_timestamp(seconds, 0).map(|dt| dt.to_rfc3339_opts(SecondsFormat::Secs, true))
}

impl Calendar {
    pub fn save(db: &Connection, data: &Value) -> Result<()> {
        let hour = data["reset_hour"]
            .as_i64()
            .filter(|h| (0..=23).contains(h))
            .ok_or("초기화 시각은 0~23시를 입력하세요.")?;
        let day = data["reset_day"]
            .as_i64()
            .filter(|d| (1..=7).contains(d))
            .ok_or("매주 초기화할 요일을 선택하세요.")?;
        db.execute(
            "UPDATE merchant_reset SET reset_day=?,reset_hour=? WHERE singleton=1",
            [day, hour],
        )
        .map_err(db_error)?;
        Ok(())
    }

    pub fn read(db: &Connection, now: i64) -> Result<Self> {
        let (day, hour): (i64, i64) = db
            .query_row(
                "SELECT reset_day,reset_hour FROM merchant_reset WHERE singleton=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db_error)?;
        // Jan 1 1970 UTC was a Thursday (ISO weekday 4). Monday=1.
        let daily_anchor = (hour - 9) * 3600;
        let anchor = daily_anchor + (day - 4) * DAY;
        let daily = now - (now - daily_anchor).rem_euclid(DAY);
        let weekly = now - (now - anchor).rem_euclid(WEEK);
        Ok(Self {
            hour,
            day,
            now,
            daily,
            weekly,
        })
    }

    pub fn reset_at(&self, period: &str) -> Option<String> {
        match period {
            "daily" => iso(self.daily + DAY),
            "weekly" => iso(self.weekly + WEEK),
            _ => None,
        }
    }

    // Server sharing always includes the account alias: a different account
    // on the same named server must not consume this character's allowance.
    pub fn usages(&self, db: &Connection, character: Option<i64>) -> Result<HashMap<i64, Usage>> {
        let mut out = HashMap::new();
        let Some(id) = character else { return Ok(out) };
        let mut stmt = db.prepare(
            "WITH totals AS (
               SELECT u.offer_id,SUM(u.units) AS used,
                      MAX(CASE WHEN u.character_id=?1 THEN u.id END) AS last_id
               FROM merchant_usage u JOIN merchant_offers o ON o.id=u.offer_id
               WHERE o.active=1 AND u.recorded_at<=?2
                 AND u.character_id IN (SELECT id FROM characters WHERE profile_id=
                       (SELECT profile_id FROM characters WHERE id=?1))
                 AND (u.character_id=?1 OR o.scope='server')
                 AND u.recorded_at >= CASE o.period WHEN 'daily' THEN ?3 WHEN 'weekly' THEN ?4 ELSE 0 END
                 AND NOT EXISTS(SELECT 1 FROM merchant_cancellations WHERE usage_id=u.id)
               GROUP BY u.offer_id
             )
             SELECT t.offer_id,t.used,t.last_id,u.units,u.recorded_at FROM totals t
             LEFT JOIN merchant_usage u ON u.id=t.last_id"
        ).map_err(db_error)?;
        let mut rows = stmt
            .query(params![id, self.now, self.daily, self.weekly])
            .map_err(db_error)?;
        while let Some(row) = rows.next().map_err(db_error)? {
            let last_record = match row.get::<_, Option<i64>>(2).map_err(db_error)? {
                None => None,
                Some(id) => Some(Last {
                    id,
                    count: row.get(3).map_err(db_error)?,
                    at: iso(row.get(4).map_err(db_error)?)
                        .ok_or("기록 시각을 확인할 수 없습니다.")?,
                }),
            };
            out.insert(
                row.get(0).map_err(db_error)?,
                Usage {
                    used: row.get(1).map_err(db_error)?,
                    last_record,
                },
            );
        }
        Ok(out)
    }

    pub fn record(
        &self,
        db: &Connection,
        data: &Value,
        offer: &Offer,
        character: Option<i64>,
    ) -> Result<()> {
        let cid = character.ok_or("기록할 캐릭터를 선택하세요.")?;
        let id = offer.id.ok_or("대상 항목을 찾을 수 없습니다.")?;
        let usage = self.usages(db, Some(cid))?.remove(&id).unwrap_or_default();
        if let Some(undo) = data.get("undo_id") {
            let last = usage.last_record.ok_or("취소할 최근 기록이 없습니다.")?;
            if data.get("count").is_some() || undo.as_i64() != Some(last.id) {
                return Err("현재 캐릭터의 이번 주기 마지막 기록만 취소할 수 있습니다.".into());
            }
            db.execute(
                "INSERT INTO merchant_cancellations(usage_id,cancelled_at) VALUES(?,?)",
                [last.id, self.now],
            )
            .map_err(db_error)?;
        } else {
            let units = amount(data["count"].as_u64(), "기록 횟수")?;
            let total = usage.used.checked_add(units).ok_or(super::TOO_LARGE)?;
            if total > offer.limit.unwrap_or(MAX_TOTAL) {
                return Err("남은 횟수를 초과했습니다. 다시 확인하세요.".into());
            }
            db.execute(
                "INSERT INTO merchant_usage(character_id,offer_id,recorded_at,units,offer_json)
                 VALUES(?,?,?,?,?)",
                params![cid, id, self.now, units, json!(offer).to_string()],
            )
            .map_err(db_error)?;
        }
        Ok(())
    }
}
