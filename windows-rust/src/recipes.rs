//! Recipe editor. Read the latest master data on every request. A local row
//! contains just the user's changes, or a whole recipe for a new identity.
mod model;
mod table;
#[cfg(test)]
mod tests;

use model::{Book, Entry, Key, Patch};
use rusqlite::{params, Connection, TransactionBehavior};
use serde_json::{json, Value};

pub fn initialize(db: &Connection) -> Result<(), String> {
    crate::master::initialize(db)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS recipe_edits (
            topic TEXT NOT NULL CHECK(topic IN ('craft','alter')),
            display_name TEXT NOT NULL,
            variant TEXT NOT NULL,
            patch_json TEXT NOT NULL CHECK(json_valid(patch_json)),
            PRIMARY KEY(topic, display_name, variant)
        ) WITHOUT ROWID;",
    )
    .map_err(db_error)
}

fn db_error(_: rusqlite::Error) -> String {
    "레시피 DB를 사용할 수 없습니다. 파일과 저장 공간을 확인하세요.".into()
}

fn load(db: &Connection) -> Result<Book, String> {
    // Both sources must be read from the same SQLite snapshot.
    let mut stmt = db
        .prepare(
            "SELECT topic, display_name, variant, item_json, 1 FROM master_items
         UNION ALL
         SELECT topic, display_name, variant, patch_json, 0 FROM recipe_edits",
        )
        .map_err(db_error)?;
    let mut rows = stmt.query([]).map_err(db_error)?;
    let mut book = Book::new();
    while let Some(row) = rows.next().map_err(db_error)? {
        let variant: String = row.get(2).map_err(db_error)?;
        let key = Key {
            kind: row.get(0).map_err(db_error)?,
            name: row.get(1).map_err(db_error)?,
            variant: serde_json::from_str(&variant)
                .map_err(|_| "저장된 변형을 읽을 수 없습니다.")?,
        };
        let content: String = row.get(3).map_err(db_error)?;
        let official: bool = row.get(4).map_err(db_error)?;
        let entry = book.entry(key.clone()).or_default();
        if official {
            entry.base = Some(model::original(&key.kind, &content)?);
        } else {
            entry.patch = serde_json::from_str(&content)
                .map_err(|_| "저장된 레시피 보완 내용을 읽을 수 없습니다.")?;
        }
    }
    Ok(book)
}

fn store(db: &Connection, key: &Key, patch: &Patch) -> Result<(), String> {
    let variant = json!(key.variant).to_string();
    if patch == &Patch::default() {
        db.prepare_cached(
            "DELETE FROM recipe_edits WHERE topic=?1 AND display_name=?2 AND variant=?3",
        )
        .map_err(db_error)?
        .execute(params![key.kind, key.name, variant])
        .map_err(db_error)?;
    } else {
        db.prepare_cached(
            "INSERT INTO recipe_edits(topic,display_name,variant,patch_json)
             VALUES (?1,?2,?3,?4)
             ON CONFLICT(topic,display_name,variant) DO UPDATE SET patch_json=excluded.patch_json",
        )
        .map_err(db_error)?
        .execute(params![
            key.kind,
            key.name,
            variant,
            json!(patch).to_string()
        ])
        .map_err(db_error)?;
    }
    Ok(())
}

fn find(book: &Book, id: &str) -> Result<Key, String> {
    book.keys()
        .find(|key| key.id() == id)
        .cloned()
        .ok_or_else(|| "레시피를 찾을 수 없습니다. 목록을 새로 고쳐 주세요.".into())
}

fn render(book: &Book) -> Value {
    let rows = book.iter().map(|(key, entry)| entry.render(key)).collect();
    let mut data = json!({});
    data["recipes"] = Value::Array(rows);
    data
}

pub fn read(db: &Connection) -> Result<Value, String> {
    Ok(render(&load(db)?))
}

pub fn save(db: &mut Connection, data: &Value) -> Result<Value, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_error)?;
    let mut book = load(&tx)?;
    let previous = match data.get("id") {
        None => None,
        Some(id) => Some(find(&book, id.as_str().ok_or("레시피 ID를 확인하세요.")?)?),
    };
    let key = Key::from_json(data, previous.as_ref())?;
    let mut entry = match previous {
        Some(old) => {
            let entry = book.remove(&old).ok_or("레시피를 찾을 수 없습니다.")?;
            if old != key {
                if entry.base.is_some() {
                    return Err("공식 레시피의 종류·산출물·변형은 변경할 수 없습니다.".into());
                }
                store(&tx, &old, &Patch::default())?;
            }
            entry
        }
        None => Entry::default(),
    };
    if book.contains_key(&key) {
        return Err("종류·산출물·변형이 같은 레시피가 있습니다. 기존 항목을 수정하세요.".into());
    }
    entry.edit(data)?;
    store(&tx, &key, &entry.patch)?;
    book.insert(key, entry);
    tx.commit().map_err(db_error)?;
    Ok(render(&book))
}

pub fn remove(db: &mut Connection, id: &str) -> Result<Value, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_error)?;
    let mut book = load(&tx)?;
    let key = find(&book, id)?;
    let mut entry = book.remove(&key).ok_or("레시피를 찾을 수 없습니다.")?;
    if entry.base.is_some() {
        if entry.patch == Patch::default() {
            return Err("공식 원본은 삭제할 수 없습니다. 보완한 내용만 취소할 수 있습니다.".into());
        }
        entry.patch = Patch::default();
        book.insert(key.clone(), entry);
    }
    store(&tx, &key, &Patch::default())?;
    tx.commit().map_err(db_error)?;
    Ok(render(&book))
}

pub fn import(db: &mut Connection, text: &str, apply: bool) -> Result<Value, String> {
    let mode = if apply {
        TransactionBehavior::Immediate
    } else {
        TransactionBehavior::Deferred
    };
    let tx = db.transaction_with_behavior(mode).map_err(db_error)?;
    let mut book = load(&tx)?;
    let changes = table::parse(text, &book)?;
    let mut preview = Vec::new();
    for (key, (line, fields)) in changes {
        let entry = book.entry(key.clone()).or_default();
        let before = entry.patch.clone();
        entry
            .edit(&fields)
            .map_err(|error| format!("{line}행 · {error}"))?;
        if entry.patch != before {
            if apply {
                store(&tx, &key, &entry.patch)?;
            } else {
                preview.push(entry.render(&key));
            }
        }
    }
    tx.commit().map_err(db_error)?;
    if apply {
        Ok(render(&book))
    } else {
        let mut data = json!({});
        data["recipes"] = Value::Array(preview);
        Ok(data)
    }
}
