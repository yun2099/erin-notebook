//! Align spreadsheet columns by header and combine one row per ingredient.
use super::model::{label, Book, Key, Variant};
use crate::exchange::{check_quotes, quantity};
use csv::{ReaderBuilder, Trim};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const HEADERS: [&str; 9] = [
    "종류",
    "산출물",
    "산출량",
    "재료명",
    "재료량",
    "시설",
    "기본시간(초)",
    "레벨별단축(초)",
    "변형",
];

fn resolve(book: &Book, kind: &str, name: &str, cell: &str) -> Result<Key, String> {
    let kind = match kind {
        "제작" => "craft",
        "가공" => "alter",
        _ => return Err("종류에 제작 또는 가공을 입력하세요.".into()),
    };
    let mut key = Key {
        kind: kind.to_owned(),
        name: label(name, "산출물")?,
        variant: Variant::None,
    };
    if let Some(number) = cell.strip_prefix("숫자:") {
        key.variant = Variant::parse(number, Some("number"))?;
    } else if let Some(text) = cell.strip_prefix("문자:") {
        key.variant = Variant::parse(text, Some("text"))?;
    } else {
        key.variant = Variant::parse(cell, None)?;
        if let Ok(value) = cell.parse::<i64>() {
            let numeric = Key {
                variant: Variant::Number(value),
                ..key.clone()
            };
            if value.to_string() == cell && book.contains_key(&numeric) {
                if book.contains_key(&key) {
                    return Err(
                        "같은 변형이 숫자와 문자로 존재합니다. 숫자:1 또는 문자:1처럼 구분하세요."
                            .into(),
                    );
                }
                return Ok(numeric);
            }
        }
    }
    Ok(key)
}

fn number(cell: &str, field: &str) -> Result<u64, String> {
    quantity(cell.trim()).ok_or_else(|| format!("{field} 값을 음수나 소수 없이 입력하세요."))
}

fn levels(cell: &str) -> Result<Value, String> {
    let mut rows = Vec::new();
    for part in cell.split('|') {
        let (level, seconds) = part
            .split_once(':')
            .ok_or("레벨별 단축 시간은 2:10|3:20 형식으로 입력하세요.")?;
        rows.push(
            json!({"level": number(level,"레벨")?, "reduction_sec": number(seconds,"단축 시간")?}),
        );
    }
    rows.sort_by_key(|row| row["level"].as_u64());
    Ok(Value::Array(rows))
}

type Changes = BTreeMap<Key, (usize, Value)>;

fn collect_row(
    book: &Book,
    groups: &mut Changes,
    line: usize,
    cells: [&str; 9],
) -> Result<(), String> {
    let [kind, name, output, material, qty, facility, time, reductions, variant] = cells;
    let key = resolve(book, kind, name, variant)?;
    let (first, data) = groups.entry(key).or_insert_with(|| (line, json!({})));
    if *first != line && material.is_empty() {
        return Err("같은 레시피가 반복되었습니다. 재료당 한 행만 입력하세요.".into());
    }
    // Blank cells keep the current value. The first nonempty cell defines
    // metadata for a recipe, even when it appears after the first row.
    for (field, title, cell) in [
        ("yield_qty", "산출량", output),
        ("facility", "시설", facility),
        ("seconds", "기본시간", time),
        ("levels", "레벨별단축", reductions),
    ] {
        if cell.is_empty() {
            continue;
        }
        let value = match field {
            "facility" => Value::from(label(cell, title)?),
            "levels" => levels(cell)?,
            _ => Value::from(number(cell, title)?),
        };
        if data.get(field).is_some_and(|current| current != &value) {
            return Err(format!("같은 레시피의 {title} 값이 일치하지 않습니다."));
        }
        data[field] = value;
    }
    if material.is_empty() != qty.is_empty() {
        return Err("재료명과 재료량을 함께 입력하세요.".into());
    }
    if !material.is_empty() {
        let inputs = data["inputs"].as_array_mut();
        let item = json!({"name":label(material,"재료명")?, "qty":number(qty,"재료량")?});
        if let Some(rows) = inputs {
            rows.push(item);
        } else {
            data["inputs"] = Value::Array(vec![item]);
        }
    }
    if data.as_object().is_none_or(|obj| obj.is_empty()) {
        return Err("입력할 산출량, 재료 또는 시설·시간 정보가 없습니다.".into());
    }
    Ok(())
}

pub(super) fn parse(text: &str, book: &Book) -> Result<Changes, String> {
    let text = text
        .trim_start_matches('\u{feff}')
        .trim_matches(['\r', '\n']);
    let header = text.lines().next().ok_or("레시피 표를 붙여 넣어 주세요.")?;
    let delimiter = if header.contains('\t') { b'\t' } else { b',' };
    check_quotes(text, delimiter)?;
    let mut csv = ReaderBuilder::new()
        .delimiter(delimiter)
        .trim(Trim::All)
        .flexible(true)
        .from_reader(text.as_bytes());
    let headers = csv.headers().map_err(|_| "열 제목을 확인하세요.")?;
    let mut columns = [None; 9];
    for (index, cell) in headers.iter().enumerate() {
        let title = cell.replace(' ', "");
        let field = HEADERS
            .iter()
            .position(|&name| name == title)
            .ok_or("알 수 없는 레시피 열 제목이 있습니다.")?;
        if columns[field].replace(index).is_some() {
            return Err(format!("{} 열이 중복되었습니다.", HEADERS[field]));
        }
    }
    if columns[0].is_none() || columns[1].is_none() {
        return Err("종류와 산출물 열이 필요합니다.".into());
    }
    if columns[3].is_some() != columns[4].is_some() {
        return Err("재료명과 재료량 열을 함께 넣어 주세요.".into());
    }
    let width = headers.len();
    let mut groups = Changes::new();
    for (offset, record) in csv.records().enumerate() {
        let line = offset + 2;
        let row = record.map_err(|_| format!("{line}행의 큰따옴표와 구분자를 확인하세요."))?;
        if row.iter().all(str::is_empty) {
            continue;
        }
        if row.len() != width {
            return Err(format!("{line}행의 열 개수가 머리글과 다릅니다."));
        }
        let fields = columns.map(|index| index.map(|i| &row[i]).unwrap_or(""));
        collect_row(book, &mut groups, line, fields).map_err(|e| format!("{line}행 · {e}"))?;
    }
    if groups.is_empty() {
        return Err("등록할 레시피가 없습니다.".into());
    }
    Ok(groups)
}
