//! Official rates are versioned globally. Measurements are keyed by the same
//! local activity, condition and item, but always belong to one character.
mod delta;
mod summary;
mod table;
#[cfg(test)]
mod tests;

use chrono::{NaiveDate, SecondsFormat, Utc};
use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::Serialize;
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, String>;

fn db_error(e: rusqlite::Error) -> String {
    match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
            "다른 통계 작업이 진행 중입니다. 다시 시도하세요.".into()
        }
        _ => "확률·통계 DB 작업을 완료하지 못했습니다.".into(),
    }
}

pub fn initialize(db: &Connection) -> Result<()> {
    let tx = db.unchecked_transaction().map_err(db_error)?;
    tx.execute_batch(include_str!("stats/schema.sql"))
        .map_err(db_error)?;
    tx.commit().map_err(db_error)
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true)
}

fn label(s: &str, field: &str, max: usize, required: bool) -> Result<String> {
    let s = s.trim();
    if required && s.is_empty() {
        return Err(format!("{field} 값을 입력하세요."));
    }
    if s.chars().count() > max || s.chars().any(char::is_control) {
        return Err(format!("{field} 값은 {max}자 이내 한 줄로 입력하세요."));
    }
    Ok(s.to_owned())
}

fn opt_str<'a>(v: &'a Value, field: &str) -> Result<&'a str> {
    match v {
        Value::Null => Ok(""),
        Value::String(s) => Ok(s),
        _ => Err(format!("{field} 값은 글자로 입력하세요.")),
    }
}

#[derive(Serialize, Eq, PartialEq, Ord, PartialOrd)]
struct Target {
    activity: String,
    condition: String,
    item: String,
}

impl Target {
    fn new(activity: &str, condition: &str, item: &str) -> Result<Self> {
        Ok(Self {
            activity: label(activity, "활동", 160, true)?,
            condition: label(condition, "조건", 200, false)?,
            item: label(item, "아이템", 160, true)?,
        })
    }
    fn parse(data: &Value) -> Result<Self> {
        Self::new(
            opt_str(&data["activity"], "활동")?,
            opt_str(&data["condition"], "조건")?,
            opt_str(&data["item"], "아이템")?,
        )
    }
    fn ids(&self, db: &Connection) -> Result<(i64, i64)> {
        let fields = params![self.activity, self.condition];
        db.execute(
            "INSERT INTO activities(name,condition) VALUES (?,?) ON CONFLICT DO NOTHING",
            fields,
        )
        .map_err(db_error)?;
        let activity = db
            .query_row(
                "SELECT id FROM activities WHERE name=? AND condition=?",
                fields,
                |r| r.get(0),
            )
            .map_err(db_error)?;
        // Never attach hand-entered observations to an external ID or variant.
        db.execute(
            "INSERT INTO items(name,external_key,variant) VALUES (?,NULL,'') ON CONFLICT DO NOTHING",
            [&self.item],
        )
        .map_err(db_error)?;
        let item = db
            .query_row(
                "SELECT id FROM items WHERE external_key IS NULL AND name=? AND variant=''",
                [&self.item],
                |r| r.get(0),
            )
            .map_err(db_error)?;
        Ok((activity, item))
    }
}

#[derive(Serialize)]
struct Rate {
    #[serde(flatten)]
    target: Target,
    percent: f64,
    source: String,
    effective_date: Option<String>,
}

impl Rate {
    fn new(target: Target, percent: f64, source: &str, date: &str) -> Result<Self> {
        if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
            return Err("공식 확률은 0~100 사이의 수로 입력하세요.".into());
        }
        let percent = if percent == 0.0 { 0.0 } else { percent };
        let date = date.trim();
        let effective_date = if date.is_empty() {
            None
        } else {
            if date.len() != 10
                || date.starts_with("0000")
                || !matches!(NaiveDate::parse_from_str(date, "%Y-%m-%d"), Ok(d) if d.to_string() == date)
            {
                return Err("적용일을 YYYY-MM-DD 형식의 올바른 날짜로 입력하세요.".into());
            }
            Some(date.to_owned())
        };
        Ok(Self {
            target,
            percent,
            source: label(source, "출처", 1000, false)?,
            effective_date,
        })
    }
    fn parse(data: &Value) -> Result<Self> {
        Self::new(
            Target::parse(data)?,
            data["percent"]
                .as_f64()
                .ok_or("공식 확률을 숫자로 입력하세요.")?,
            opt_str(&data["source"], "출처")?,
            opt_str(&data["effective_date"], "적용일")?,
        )
    }
    fn save(&self, db: &Connection) -> Result<()> {
        let (activity, item) = self.target.ids(db)?;
        db.execute(
            "INSERT INTO official_rates(activity_id,item_id,percent,source,effective_date,recorded_at)
             VALUES (?,?,?,?,?,?)",
            params![activity, item, self.percent, self.source, self.effective_date, now()],
        )
        .map_err(db_error)?;
        Ok(())
    }
}

struct Scope {
    character_id: Option<i64>,
    all: bool,
}

impl Scope {
    fn parse(db: &Connection, data: &Value) -> Result<Self> {
        if !data.is_object() {
            return Err("통계 요청 형식을 확인하세요.".into());
        }
        let all = match &data["scope"] {
            Value::Null => false,
            Value::String(s) if s == "character" => false,
            Value::String(s) if s == "all" => true,
            _ => return Err("집계 범위는 선택 캐릭터 또는 전체 캐릭터입니다.".into()),
        };
        let character_id = if data["character_id"].is_null() {
            None
        } else {
            let id = data["character_id"]
                .as_i64()
                .ok_or("캐릭터를 선택하세요.")?;
            if !db
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM characters WHERE id=?)",
                    [id],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(db_error)?
            {
                return Err("등록된 캐릭터를 선택하세요.".into());
            }
            Some(id)
        };
        Ok(Self { character_id, all })
    }
    fn character(&self) -> Result<i64> {
        self.character_id
            .ok_or_else(|| "기록할 캐릭터를 먼저 선택하세요.".into())
    }
}

fn register(db: &Connection, data: &Value, scope: &Scope) -> Result<()> {
    let character = scope.character()?;
    let target = Target::parse(data)?;
    let attempts = data["attempts"]
        .as_i64()
        .filter(|n| (1..=1_000_000_000).contains(n))
        .ok_or("시도 수는 1부터 10억까지 정수로 입력하세요.")?;
    let quantity = data["quantity"]
        .as_i64()
        .filter(|n| (0..=1_000_000_000_000).contains(n))
        .ok_or("획득 수는 0부터 1조까지 정수로 입력하세요.")?;
    let successes = if data["successes"].is_null() {
        None
    } else {
        let count = data["successes"]
            .as_i64()
            .filter(|n| (0..=attempts.min(quantity)).contains(n))
            .ok_or("성공 횟수는 시도 수와 획득 수를 넘지 않는 0 이상의 정수로 입력하세요.")?;
        if count == 0 && quantity > 0 {
            return Err("획득 수가 있으면 성공 횟수를 1 이상 입력하거나 비워 주세요.".into());
        }
        Some(count)
    };
    let note = label(opt_str(&data["note"], "메모")?, "메모", 300, false)?;
    let (activity, item) = target.ids(db)?;
    let (before, after, raw) = if data["before_run"].is_null() && data["after_run"].is_null() {
        (None, None, None)
    } else {
        if data["confirmed"] != true {
            return Err("이동·소비·다른 보상을 제외하고 실제 획득 수를 확인해 주세요.".into());
        }
        let pair = delta::Pair::new(db, data, character)?;
        let change = pair.one(db, &target.item)?.change;
        let mut stmt = db
            .prepare(
                "SELECT o.attempts,i.item_id FROM observations o
             JOIN observation_items i ON i.observation_id=o.id
             LEFT JOIN observation_cancellations x ON x.observation_id=o.id
             WHERE x.observation_id IS NULL AND o.character_id=? AND o.activity_id=?
               AND o.before_run=? AND o.after_run=?",
            )
            .map_err(db_error)?;
        let mut rows = stmt
            .query(params![character, activity, pair.before, pair.after])
            .map_err(db_error)?;
        while let Some(r) = rows.next().map_err(db_error)? {
            if r.get::<_, i64>(1).map_err(db_error)? == item {
                return Err(
                    "이 구간에 이미 기록한 아이템입니다. 수정하려면 이전 기록을 취소하세요.".into(),
                );
            }
            if r.get::<_, i64>(0).map_err(db_error)? != attempts {
                return Err("같은 활동의 같은 구간에는 시도 수를 동일하게 입력하세요.".into());
            }
        }
        (Some(pair.before), Some(pair.after), Some(change))
    };
    // Give each submitted item a separate note and cancellation identity.
    db.execute(
        "INSERT INTO observations(character_id,activity_id,attempts,before_run,after_run,note,recorded_at)
         VALUES (?,?,?,?,?,?,?)",
        params![character, activity, attempts, before, after, note, now()],
    )
    .map_err(db_error)?;
    db.execute(
        "INSERT INTO observation_items(observation_id,item_id,quantity,successes,raw_change)
                VALUES (?,?,?,?,?)",
        params![db.last_insert_rowid(), item, quantity, successes, raw],
    )
    .map_err(db_error)?;
    Ok(())
}

fn retract(db: &Connection, data: &Value, scope: &Scope) -> Result<()> {
    let id = data
        .get("observation_id")
        .or(data.get("id"))
        .and_then(Value::as_i64)
        .ok_or("취소할 기록을 선택하세요.")?;
    let changed = db
        .execute(
            "INSERT INTO observation_cancellations(observation_id,cancelled_at)
         SELECT id,? FROM observations WHERE id=? AND (? OR character_id=?)
         ON CONFLICT(observation_id) DO NOTHING",
            params![now(), id, scope.all, scope.character_id],
        )
        .map_err(db_error)?;
    if changed == 0 {
        return Err("해당 범위에 기록이 없거나 이미 취소되었습니다.".into());
    }
    Ok(())
}

fn with_db(
    db: &Connection,
    data: &Value,
    write: bool,
    action: impl FnOnce(&Connection, &Scope) -> Result<Value>,
) -> Result<Value> {
    let mode = if write {
        TransactionBehavior::Immediate
    } else {
        TransactionBehavior::Deferred
    };
    let tx = Transaction::new_unchecked(db, mode).map_err(db_error)?;
    let scope = Scope::parse(&tx, data)?;
    let result = action(&tx, &scope)?;
    tx.commit().map_err(db_error)?;
    Ok(result)
}

pub fn read(db: &Connection, data: &Value) -> Result<Value> {
    with_db(db, data, false, summary::state)
}
pub fn rate(db: &Connection, data: &Value) -> Result<Value> {
    let rate = Rate::parse(data)?;
    with_db(db, data, true, |db, scope| {
        rate.save(db)?;
        summary::state(db, scope)
    })
}
pub fn rate_history(db: &Connection, data: &Value) -> Result<Value> {
    let target = Target::parse(data)?;
    with_db(db, data, false, |db, _| summary::rate_history(db, &target))
}
pub fn import(db: &Connection, data: &Value) -> Result<Value> {
    let apply = data["apply"]
        .as_bool()
        .ok_or("미리보기 또는 적용을 선택하세요.")?;
    let rates = table::parse(data["text"].as_str().ok_or("표를 붙여 넣으세요.")?)?;
    with_db(db, data, apply, |db, scope| {
        let changes = table::changed(db, rates)?;
        if !apply {
            return Ok(json!({"rates":changes}));
        }
        for change in changes {
            change.rate.save(db)?;
        }
        summary::state(db, scope)
    })
}
pub fn delta(db: &Connection, data: &Value) -> Result<Value> {
    with_db(db, data, false, |db, scope| {
        delta::compare(db, data, scope.character()?)
    })
}
pub fn observe(db: &Connection, data: &Value) -> Result<Value> {
    with_db(db, data, true, |db, scope| {
        register(db, data, scope)?;
        summary::state(db, scope)
    })
}
pub fn cancel(db: &Connection, data: &Value) -> Result<Value> {
    with_db(db, data, true, |db, scope| {
        retract(db, data, scope)?;
        summary::state(db, scope)
    })
}
