//! Preview and commit run the same parser. A trade uses one row per required
//! ingredient, grouped by seller, output and the optional distinguishing label.
use super::{amount, Book, Offer, Part, Result};
use crate::exchange::{check_quotes, quantity};
use csv::{ReaderBuilder, Trim};
use serde_json::Value;

fn column(s: &str) -> Result<usize> {
    match s.replace(' ', "").as_str() {
        "획득아이템" | "아이템명" | "획득품" => Ok(0),
        "획득량" | "획득수량" | "구매수량" => Ok(1),
        "요구아이템" | "재료명" => Ok(2),
        "요구량" | "요구수량" | "재료량" => Ok(3),
        "NPC" | "npc" | "판매처" => Ok(4),
        "지역" => Ok(5),
        "제한주기" | "주기" => Ok(6),
        "최대횟수" | "제한횟수" => Ok(7),
        "구분" => Ok(8),
        "제한범위" | "범위" => Ok(9),
        "골드" | "가격(골드)" | "단가(골드)" | "단가" => Ok(10),
        _ => Err("알 수 없는 열 이름이 있습니다. 예제 표의 머리글을 확인하세요.".into()),
    }
}

fn collect(kind: &str, book: &Book, changes: &mut Book, cells: [&str; 11]) -> Result<()> {
    let [name, qty, material, count, npc, region, period, limit, variant, scope, gold] = cells;
    let mut row = Offer {
        id: None,
        kind: kind.into(),
        name: name.into(),
        npc: npc.into(),
        region: region.into(),
        variant: variant.into(),
        archived: false,
        qty: if qty.is_empty() && kind == "shop" {
            1
        } else {
            amount(quantity(qty), "획득량")?
        },
        inputs: vec![],
        price: if kind == "shop" {
            Some(amount(quantity(gold), "골드")?)
        } else {
            None
        },
        period: match period {
            "일일" => "daily",
            "주간" => "weekly",
            "무제한" => "unlimited",
            _ => return Err("제한 주기는 일일, 주간 또는 무제한으로 입력하세요.".into()),
        }
        .into(),
        limit: if limit.is_empty() {
            None
        } else {
            Some(amount(quantity(limit), "최대 횟수")?)
        },
        scope: match scope {
            "서버" => "server",
            "캐릭터" | "" => "character",
            _ => return Err("제한 범위는 캐릭터 또는 서버로 입력하세요.".into()),
        }
        .into(),
    };
    if kind == "trade" {
        row.inputs.push(Part {
            name: material.into(),
            qty: amount(quantity(count), "요구량")?,
        });
    }
    row.validate()?;
    let key = row.key();
    if let Some(old) = book.get(&key) {
        row.id = old.id;
        if scope.is_empty() {
            row.scope.clone_from(&old.scope);
        }
    }
    if let Some(previous) = changes.get_mut(&key) {
        if kind == "shop" {
            return Err("판매 항목이 중복되었습니다. 구분에 다른 조건을 표시하세요.".into());
        }
        if row.qty != previous.qty
            || row.period != previous.period
            || row.limit != previous.limit
            || row.scope != previous.scope
        {
            return Err("하나의 교환 항목은 획득량, 제한 주기·횟수·범위가 같아야 합니다.".into());
        }
        previous.inputs.extend(row.inputs);
        previous.validate()?;
    } else {
        changes.insert(key, row);
    }
    Ok(())
}

pub(super) fn parse(book: &Book, data: &Value) -> Result<Vec<Offer>> {
    let kind = data["kind"]
        .as_str()
        .filter(|v| matches!(*v, "trade" | "shop"))
        .ok_or("거래 종류를 확인하세요.")?;
    let text = data["text"]
        .as_str()
        .ok_or("등록할 표를 입력하세요.")?
        .trim_start_matches('\u{feff}')
        .trim_matches(['\r', '\n']);
    let delimiter = if text.lines().next().unwrap_or("").contains('\t') {
        b'\t'
    } else {
        b','
    };
    check_quotes(text, delimiter)?;
    let mut reader = ReaderBuilder::new()
        .delimiter(delimiter)
        .trim(Trim::All)
        .flexible(true)
        .from_reader(text.as_bytes());
    let header = reader.headers().map_err(|_| "머리글을 확인하세요.")?;
    let width = header.len();
    let mut columns = [None; 11];
    for (index, cell) in header.iter().enumerate() {
        if columns[column(cell)?].replace(index).is_some() {
            return Err("중복된 열 이름을 확인하세요.".into());
        }
    }
    if columns[0].is_none()
        || columns[6].is_none()
        || (columns[4].is_none() && columns[5].is_none())
    {
        return Err("아이템명, 제한 주기와 NPC 또는 지역 열이 필요합니다.".into());
    }
    if kind == "shop" {
        if columns[10].is_none() || columns[2].is_some() || columns[3].is_some() {
            return Err("골드 상점 표에는 요구 아이템 대신 골드 열을 넣어 주세요.".into());
        }
    } else if columns[10].is_some() || columns[1..4].iter().any(Option::is_none) {
        return Err(
            "물물교환 표에는 골드 없이 획득량, 요구 아이템과 요구량 열을 넣어 주세요.".into(),
        );
    }
    let mut changes = Book::new();
    for (index, row) in reader.records().enumerate() {
        let line = index + 2;
        let row = row.map_err(|_| format!("{line}행의 큰따옴표와 구분자를 확인하세요."))?;
        if row.iter().all(str::is_empty) {
            continue;
        }
        if row.len() != width {
            return Err(format!("{line}행의 열 개수가 머리글과 다릅니다."));
        }
        let cells = columns.map(|idx| idx.map_or("", |i| &row[i]));
        collect(kind, book, &mut changes, cells).map_err(|e| format!("{line}행 · {e}"))?;
    }
    if changes.is_empty() {
        return Err("등록할 항목이 없습니다.".into());
    }
    Ok(changes
        .into_iter()
        .filter_map(|(k, o)| (book.get(&k) != Some(&o)).then_some(o))
        .collect())
}
