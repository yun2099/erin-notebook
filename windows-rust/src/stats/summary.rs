use super::{db_error, Result, Scope, Target};
use rusqlite::{params, Connection, Params, Row};
use serde_json::{json, Value};

// Character selection can be empty. SQL then matches no measurements but
// the union still exposes all official targets, including 0% rates.
const TOTALS: &str = "
WITH latest AS (
    SELECT * FROM official_rates
    WHERE id IN (SELECT MAX(id) FROM official_rates GROUP BY activity_id,item_id)
), totals AS (
    SELECT o.activity_id,m.item_id,COUNT(*) AS samples,
           SUM(o.attempts) AS attempts,SUM(m.quantity) AS quantity,
           CASE WHEN COUNT(m.successes)=COUNT(*) THEN SUM(m.successes) END AS successes
    FROM observations o JOIN observation_items m ON m.observation_id=o.id
    LEFT JOIN observation_cancellations c ON c.observation_id=o.id
    WHERE c.observation_id IS NULL AND (?1 OR o.character_id=?2)
    GROUP BY o.activity_id,m.item_id
), targets AS (
    SELECT activity_id,item_id FROM latest
    UNION SELECT activity_id,item_id FROM totals
)
SELECT a.name,a.condition,i.name,r.percent,r.source,r.effective_date,r.recorded_at,
       COALESCE(t.samples,0),COALESCE(t.attempts,0),COALESCE(t.quantity,0),t.successes
FROM targets k JOIN activities a ON a.id=k.activity_id JOIN items i ON i.id=k.item_id
LEFT JOIN latest r ON r.activity_id=k.activity_id AND r.item_id=k.item_id
LEFT JOIN totals t ON t.activity_id=k.activity_id AND t.item_id=k.item_id
ORDER BY i.name,a.name,a.condition";

const RECENT: &str = "
SELECT o.id,o.character_id,c.display_name,p.server_key,p.account_alias,
       a.name,a.condition,i.name,o.attempts,m.quantity,m.successes,o.note,
       o.recorded_at,o.before_run,o.after_run,m.raw_change
FROM observations o JOIN observation_items m ON m.observation_id=o.id
JOIN characters c ON c.id=o.character_id JOIN profiles p ON p.id=c.profile_id
JOIN activities a ON a.id=o.activity_id JOIN items i ON i.id=m.item_id
LEFT JOIN observation_cancellations x ON x.observation_id=o.id
WHERE x.observation_id IS NULL AND (?1 OR o.character_id=?2)
ORDER BY o.id DESC LIMIT 100";

fn query(
    db: &Connection,
    sql: &str,
    params: impl Params,
    mapper: impl FnMut(&Row<'_>) -> rusqlite::Result<Value>,
) -> Result<Vec<Value>> {
    let mut stmt = db.prepare(sql).map_err(db_error)?;
    let rows = stmt.query_map(params, mapper).map_err(db_error)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_error)
}

pub(super) fn rate_history(db: &Connection, t: &Target) -> Result<Value> {
    let history = query(
        db,
        "SELECT r.id,r.percent,r.source,r.effective_date,r.recorded_at FROM official_rates r
         JOIN activities a ON a.id=r.activity_id JOIN items i ON i.id=r.item_id
         WHERE a.name=? AND a.condition=? AND i.name=? AND i.external_key IS NULL AND i.variant=''
         ORDER BY r.id DESC",
        params![t.activity, t.condition, t.item],
        |r| {
            Ok(
                json!({"id":r.get::<_,i64>(0)?,"activity":t.activity,"condition":t.condition,"item":t.item,
                  "percent":r.get::<_,f64>(1)?,"source":r.get::<_,String>(2)?,
                  "effective_date":r.get::<_,Option<String>>(3)?,"recorded_at":r.get::<_,String>(4)?}),
            )
        },
    )?;
    Ok(json!({"history":history}))
}

// Binomial successes are distinct from units collected. The latter can be
// greater than attempts, so only the former has a Wilson interval.
fn wilson(successes: i64, attempts: i64) -> (f64, f64, f64) {
    let z = 1.959963984540054_f64;
    let n = attempts as f64;
    let p = successes as f64 / n;
    let center = p + z * z / (2.0 * n);
    let margin = z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt();
    let scale = 100.0 / (1.0 + z * z / n);
    let low = if successes == 0 {
        0.0
    } else {
        ((center - margin) * scale).clamp(0.0, 100.0)
    };
    let high = if successes == attempts {
        100.0
    } else {
        ((center + margin) * scale).clamp(0.0, 100.0)
    };
    (100.0 * p, low, high)
}

fn row(r: &Row<'_>) -> rusqlite::Result<Value> {
    let percent = r.get::<_, Option<f64>>(3)?;
    let attempts = r.get::<_, i64>(8)?;
    let quantity = r.get::<_, i64>(9)?;
    let successes = r.get::<_, Option<i64>>(10)?;
    let ci = successes
        .filter(|_| attempts > 0)
        .map(|count| wilson(count, attempts));
    let within_ci = ci
        .zip(percent)
        .map(|((_, lo, hi), p)| (lo..=hi).contains(&p));
    Ok(json!({
        "activity":r.get::<_,String>(0)?,"condition":r.get::<_,String>(1)?,"item":r.get::<_,String>(2)?,
        "percent":percent,"source":r.get::<_,Option<String>>(4)?,"effective_date":r.get::<_,Option<String>>(5)?,
        "recorded_at":r.get::<_,Option<String>>(6)?,"sample_count":r.get::<_,i64>(7)?,
        "attempts":attempts,"quantity":quantity,"successes":successes,
        "yield_per_attempt":(attempts>0).then(||quantity as f64/attempts as f64),
        "success_percent":ci.map(|v|v.0),"ci_low_percent":ci.map(|v|v.1),"ci_high_percent":ci.map(|v|v.2),
        "within_ci":within_ci
    }))
}

pub(super) fn state(db: &Connection, scope: &Scope) -> Result<Value> {
    let select = params![scope.all, scope.character_id];
    let summary = query(db, TOTALS, select, row)?;
    let observations = query(db, RECENT, select, |r| {
        let text = |i: usize| r.get::<_, String>(i);
        let count = |i: usize| r.get::<_, i64>(i);
        let optional = |i: usize| r.get::<_, Option<i64>>(i);
        Ok(json!({
            "id":count(0)?,"character_id":count(1)?,"character":text(2)?,"server":text(3)?,"account":text(4)?,
            "activity":text(5)?,"condition":text(6)?,"item":text(7)?,"attempts":count(8)?,
            "quantity":count(9)?,"successes":optional(10)?,"note":text(11)?,"recorded_at":text(12)?,
            "before_run":optional(13)?,"after_run":optional(14)?,"raw_change":optional(15)?
        }))
    })?;
    let activities = query(
        db,
        "SELECT DISTINCT name FROM activities ORDER BY name",
        [],
        |r| Ok(r.get::<_, String>(0)?.into()),
    )?;
    Ok(json!({"summary":summary,"observations":observations,"activities":activities}))
}
