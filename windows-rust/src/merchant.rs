//! Locally maintained barter and gold offers. Recording a completed deal only
//! affects its limit. Quantities and gold always come from inventory snapshots.
mod limits;
mod table;
#[cfg(test)]
mod tests;

use crate::inventory;
use chrono::Utc;
use limits::{Calendar, Usage};
use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

type Result<T> = std::result::Result<T, String>;
const MAX_INPUT: u64 = 1_000_000_000;
const MAX_TOTAL: u64 = 9_007_199_254_740_991; // exact integer in the web UI
const TOO_LARGE: &str = "합계가 계산 범위를 초과했습니다. 수량과 단가를 확인하세요.";

fn db_error(_: rusqlite::Error) -> String {
    "교환·상점 DB에 접근하지 못했습니다. 잠시 후 다시 시도하세요.".into()
}

pub fn initialize(db: &Connection) -> Result<()> {
    let tx = db.unchecked_transaction().map_err(db_error)?;
    tx.execute_batch(include_str!("merchant/schema.sql"))
        .map_err(db_error)?;
    tx.commit().map_err(db_error)
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
struct Part {
    name: String,
    qty: u64,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
struct Offer {
    id: Option<i64>,
    kind: String,
    name: String,
    #[serde(default)]
    npc: String,
    #[serde(default)]
    region: String,
    #[serde(default)]
    variant: String,
    qty: u64,
    #[serde(default)]
    inputs: Vec<Part>,
    price: Option<u64>,
    period: String,
    limit: Option<u64>,
    #[serde(default = "character_scope")]
    scope: String,
    #[serde(skip)]
    archived: bool,
}

fn character_scope() -> String {
    "character".into()
}

type Key = [String; 5];
type Book = BTreeMap<Key, Offer>;

fn clean(s: &mut String, field: &str, optional: bool) -> Result<()> {
    *s = s.trim().to_owned();
    if (!optional && s.is_empty()) || s.chars().any(char::is_control) || s.chars().count() > 160 {
        return Err(format!("{field} 값을 한 줄, 160자 이내로 입력하세요."));
    }
    Ok(())
}

fn amount(n: Option<u64>, field: &str) -> Result<u64> {
    n.filter(|n| (1..=MAX_INPUT).contains(n))
        .ok_or_else(|| format!("{field}에 1부터 10억까지 정수를 입력하세요."))
}

impl Offer {
    fn key(&self) -> Key {
        [
            self.kind.clone(),
            self.name.clone(),
            self.npc.clone(),
            self.region.clone(),
            self.variant.clone(),
        ]
    }

    fn validate(&mut self) -> Result<()> {
        clean(&mut self.name, "획득 아이템", false)?;
        clean(&mut self.npc, "NPC", true)?;
        clean(&mut self.region, "지역", true)?;
        clean(&mut self.variant, "구분", true)?;
        if self.npc.is_empty() && self.region.is_empty() {
            return Err("NPC 또는 지역을 입력하세요.".into());
        }
        amount(Some(self.qty), "획득량")?;
        match self.kind.as_str() {
            "trade" => {
                if self.price.is_some() || !(1..=100).contains(&self.inputs.len()) {
                    return Err(
                        "물물교환에는 골드 단가 없이 요구 재료를 1~100개 입력하세요.".into(),
                    );
                }
                let mut seen = BTreeSet::new();
                for input in &mut self.inputs {
                    clean(&mut input.name, "요구 아이템", false)?;
                    amount(Some(input.qty), "요구량")?;
                    if !seen.insert(input.name.as_str()) {
                        return Err(format!("{} 요구량을 합쳐 한 행에 입력하세요.", input.name));
                    }
                }
            }
            "shop" => {
                amount(self.price, "골드")?;
                if !self.inputs.is_empty() {
                    return Err("골드 상점에는 요구 아이템을 넣을 수 없습니다.".into());
                }
            }
            _ => return Err("물물교환 또는 골드 상점을 선택하세요.".into()),
        }
        match self.period.as_str() {
            "daily" | "weekly" => {
                amount(self.limit, "최대 횟수")?;
            }
            "unlimited" if self.limit.is_none() => (),
            _ => return Err("일일·주간은 최대 횟수를 입력하고 무제한은 비워 두세요.".into()),
        }
        if !matches!(self.scope.as_str(), "server" | "character") {
            return Err("제한 범위는 캐릭터 또는 서버를 선택하세요.".into());
        }
        Ok(())
    }

    fn store(&self, db: &Connection) -> Result<()> {
        // Update only on an ID match. A separate uniqueness constraint on
        // seller and output prevents overwriting another offer's history.
        db.prepare_cached(
            "INSERT INTO merchant_offers(
                 id,kind,name,npc,region,variant,qty,inputs_json,price,period,max_count,scope)
             VALUES (?,?,?,?,?,?,?,?,?,?,?,?)
             ON CONFLICT(id) DO UPDATE SET
             name=excluded.name,npc=excluded.npc,region=excluded.region,variant=excluded.variant,
             qty=excluded.qty,inputs_json=excluded.inputs_json,price=excluded.price,
             period=excluded.period,max_count=excluded.max_count,scope=excluded.scope,active=1",
        )
        .map_err(db_error)?
        .execute(params![
            self.id,
            self.kind,
            self.name,
            self.npc,
            self.region,
            self.variant,
            self.qty,
            json!(self.inputs).to_string(),
            self.price,
            self.period,
            self.limit,
            self.scope
        ])
        .map_err(db_error)?;
        Ok(())
    }
}

fn load(db: &Connection) -> Result<Book> {
    let mut stmt = db.prepare(
        "SELECT id,kind,name,npc,region,variant,qty,inputs_json,price,period,max_count,scope,active
         FROM merchant_offers"
    ).map_err(db_error)?;
    let mut rows = stmt.query([]).map_err(db_error)?;
    let mut book = Book::new();
    while let Some(row) = rows.next().map_err(db_error)? {
        let inputs: String = row.get(7).map_err(db_error)?;
        let mut offer = Offer {
            id: Some(row.get(0).map_err(db_error)?),
            kind: row.get(1).map_err(db_error)?,
            name: row.get(2).map_err(db_error)?,
            npc: row.get(3).map_err(db_error)?,
            region: row.get(4).map_err(db_error)?,
            variant: row.get(5).map_err(db_error)?,
            qty: row.get(6).map_err(db_error)?,
            inputs: serde_json::from_str(&inputs)
                .map_err(|_| "저장한 교환 재료를 확인할 수 없습니다.")?,
            price: row.get(8).map_err(db_error)?,
            period: row.get(9).map_err(db_error)?,
            limit: row.get(10).map_err(db_error)?,
            scope: row.get(11).map_err(db_error)?,
            archived: !row.get::<_, bool>(12).map_err(db_error)?,
        };
        offer.validate()?;
        book.insert(offer.key(), offer);
    }
    Ok(book)
}

fn find(book: &Book, id: i64) -> Result<&Offer> {
    book.values()
        .find(|o| !o.archived && o.id == Some(id))
        .ok_or_else(|| "항목을 찾을 수 없습니다. 목록을 새로 고쳐 주세요.".into())
}

fn edit(db: &Connection, book: &Book, value: &Value) -> Result<()> {
    let mut offer =
        Offer::deserialize(value).map_err(|_| "아이템, 주기와 수량 형식을 확인하세요.")?;
    offer.validate()?;
    let duplicate = book.get(&offer.key());
    if let Some(id) = offer.id {
        let old = find(book, id)?;
        if old.kind != offer.kind {
            return Err("기존 항목의 거래 종류를 변경할 수 없습니다.".into());
        }
        if duplicate.is_some_and(|other| other.id != Some(id)) {
            return Err("같은 조건의 다른 항목 또는 기록이 있습니다. 구분을 지정하세요.".into());
        }
    } else if let Some(old) = duplicate {
        if !old.archived {
            return Err("같은 항목이 있습니다. 기존 항목을 편집하거나 구분을 입력하세요.".into());
        }
        offer.id = old.id;
    }
    offer.store(db)
}

#[derive(Deserialize)]
struct View {
    character_id: Option<i64>,
    #[serde(default)]
    needs: Vec<Part>,
}

struct Context {
    character_id: Option<i64>,
    needs: HashMap<String, u64>,
    stock: HashMap<String, u64>,
    partial: bool,
    gold: Option<u64>,
    gold_at: Value,
}

fn product(a: u64, b: u64) -> Result<u64> {
    a.checked_mul(b)
        .filter(|n| *n <= MAX_TOTAL)
        .ok_or_else(|| TOO_LARGE.into())
}

impl Context {
    fn new(db: &Connection, data: &Value) -> Result<Self> {
        if !data.is_object() {
            return Err("교환·상점 요청 형식이 올바르지 않습니다.".into());
        }
        let view = View::deserialize(data).map_err(|_| "캐릭터와 필요 수량을 확인하세요.")?;
        let mut needs = HashMap::new();
        for mut item in view.needs {
            clean(&mut item.name, "품목명", false)?;
            if !(1..=MAX_TOTAL).contains(&item.qty) || needs.insert(item.name, item.qty).is_some() {
                return Err("품목별로 필요한 양의 정수 수량을 한 번씩 입력하세요.".into());
            }
        }
        let mut stock = HashMap::<String, u64>::new();
        // inventory() opens its own consistent read transaction. Do not nest
        // this inside the later transaction that checks and updates limits.
        let snapshot = match view.character_id {
            Some(id) => inventory::inventory(db, id, None)?,
            None => Value::Null,
        };
        if let Some(rows) = snapshot["rows"].as_array() {
            for row in rows {
                let name = row["name"].as_str().ok_or("보유 아이템명이 없습니다.")?;
                let n = row["subtotal"].as_u64().ok_or("재고 수량을 확인하세요.")?;
                let entry = stock.entry(name.to_owned()).or_default();
                *entry = entry
                    .checked_add(n)
                    .filter(|n| *n <= MAX_TOTAL)
                    .ok_or(TOO_LARGE)?;
            }
        }
        Ok(Self {
            character_id: view.character_id,
            needs,
            stock,
            partial: ["bag", "personal", "shared"]
                .iter()
                .any(|key| snapshot["locations"][key]["status"] != "ok"),
            gold: snapshot["gold"].as_u64(),
            gold_at: snapshot["gold_at"].clone(),
        })
    }

    fn compare(&self, o: &Offer, usage: &Usage, cal: &Calendar) -> Result<Value> {
        let mut row = json!(o);
        let needed = self.needs.get(&o.name).copied().unwrap_or(1);
        let batches = needed.div_ceil(o.qty);
        let remaining = o.limit.map(|cap| cap.saturating_sub(usage.used));
        let within = remaining.is_none_or(|rem| rem >= batches);
        let cost = o.price.map(|n| product(n, batches)).transpose()?;
        let mut materials = Vec::new();
        let mut enough = true;
        for item in &o.inputs {
            let required = product(item.qty, batches)?;
            let owned = self.stock.get(&item.name).copied().unwrap_or(0);
            let missing = required.saturating_sub(owned);
            enough &= missing == 0;
            materials.push(json!({"name":item.name,"qty":item.qty,"needed":required,"owned":owned,"missing":missing}));
        }
        let affordable = match cost {
            Some(n) => self.gold.map(|gold| gold >= n),
            None if !enough && self.partial => None,
            None => Some(enough),
        };
        let possible = if within { affordable } else { Some(false) };
        row["used"] = self.character_id.map(|_| usage.used).into();
        row["remaining"] = remaining.filter(|_| self.character_id.is_some()).into();
        row["last_record"] = json!(usage.last_record);
        row["reset_at"] = json!(cal.reset_at(&o.period));
        row["needed"] = needed.into();
        row["batches"] = batches.into();
        row["cost"] = cost.into();
        row["within_limit"] = within.into();
        row["affordable"] = affordable.into();
        row["possible"] = possible.into();
        row["materials"] = Value::Array(materials);
        Ok(row)
    }
}

enum Action {
    Read,
    Save,
    Remove,
    Import,
    Record,
    Settings,
}

fn run(db: &Connection, data: &Value, action: Action, at: Option<i64>) -> Result<Value> {
    let context = Context::new(db, data)?;
    let preview = matches!(action, Action::Import) && data["apply"] != true;
    let mode = if preview || matches!(action, Action::Read) {
        TransactionBehavior::Deferred
    } else {
        TransactionBehavior::Immediate
    };
    let tx = Transaction::new_unchecked(db, mode).map_err(db_error)?;
    // Capture time after acquiring the writer lock. Concurrent clicks, even
    // from two characters, cannot both consume the same final allowance.
    let now = at.unwrap_or_else(|| Utc::now().timestamp());
    let mut book = load(&tx)?;
    let id = || data["id"].as_i64().ok_or("대상 항목을 선택하세요.");
    match action {
        Action::Read => (),
        Action::Settings => Calendar::save(&tx, data)?,
        Action::Record => {
            let offer = find(&book, id()?)?;
            let cal = Calendar::read(&tx, now)?;
            cal.record(&tx, data, offer, context.character_id)?;
        }
        Action::Save => {
            edit(&tx, &book, &data["offer"])?;
            book = load(&tx)?;
        }
        Action::Remove => {
            let offer = find(&book, id()?)?;
            tx.execute("UPDATE merchant_offers SET active=0 WHERE id=?", [offer.id])
                .map_err(db_error)?;
            book.remove(&offer.key());
        }
        Action::Import => {
            let changes = table::parse(&book, data)?;
            if preview {
                return Ok(json!({"offers":changes}));
            }
            for change in changes {
                change.store(&tx)?;
            }
            book = load(&tx)?;
        }
    }
    let cal = Calendar::read(&tx, now)?;
    let usages = cal.usages(&tx, context.character_id)?;
    let empty = Usage::default();
    let mut offers = Vec::new();
    for o in book.values().filter(|offer| !offer.archived) {
        let usage = usages
            .get(&o.id.ok_or("항목 번호를 확인하세요.")?)
            .unwrap_or(&empty);
        offers.push(context.compare(o, usage, &cal)?);
    }
    tx.commit().map_err(db_error)?;
    Ok(
        json!({"offers":offers,"gold":context.gold,"gold_at":context.gold_at,
        "stock_partial":context.partial,"reset_hour":cal.hour,"reset_day":cal.day}),
    )
}

pub fn read(db: &Connection, data: &Value) -> Result<Value> {
    run(db, data, Action::Read, None)
}
pub fn save(db: &Connection, data: &Value) -> Result<Value> {
    run(db, data, Action::Save, None)
}
pub fn remove(db: &Connection, data: &Value) -> Result<Value> {
    run(db, data, Action::Remove, None)
}
pub fn record(db: &Connection, data: &Value) -> Result<Value> {
    run(db, data, Action::Record, None)
}
pub fn settings(db: &Connection, data: &Value) -> Result<Value> {
    run(db, data, Action::Settings, None)
}
pub fn import(db: &Connection, data: &Value) -> Result<Value> {
    run(db, data, Action::Import, None)
}
