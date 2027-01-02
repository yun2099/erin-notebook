//! Read-only previews and writes use the same parser and revision comparison.
use super::{db_error, Rate, Result, Target};
use crate::exchange::check_quotes;
use csv::{ReaderBuilder, Trim};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::BTreeSet;

fn field(name: &str) -> Result<usize> {
    match name.replace(' ', "").as_str() {
        "활동" => Ok(0),
        "조건" => Ok(1),
        "아이템" => Ok(2),
        "공식확률(%)" => Ok(3),
        "출처" => Ok(4),
        "적용일" => Ok(5),
        _ => Err("열 제목은 활동, 조건, 아이템, 공식 확률(%), 출처, 적용일을 사용하세요.".into()),
    }
}

fn row(cells: [&str; 6]) -> Result<Rate> {
    let [activity, condition, item, percent, source, date] = cells;
    let target = Target::new(activity, condition, item)?;
    let percent = percent
        .strip_suffix('%')
        .unwrap_or(percent)
        .trim()
        .parse()
        .map_err(|_| "공식 확률을 숫자로 입력하세요.")?;
    Rate::new(target, percent, source, date)
}

pub(super) fn parse(text: &str) -> Result<Vec<Rate>> {
    let text = text
        .trim_start_matches('\u{feff}')
        .trim_matches(['\r', '\n']);
    let delimiter = if text.lines().next().unwrap_or_default().contains('\t') {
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
    let header = reader
        .headers()
        .map_err(|_| "확률 표의 첫 행을 확인하세요.")?;
    let width = header.len();
    let mut columns = [None; 6];
    for (idx, name) in header.iter().enumerate() {
        if columns[field(name)?].replace(idx).is_some() {
            return Err("같은 열 제목이 여러 번 사용되었습니다.".into());
        }
    }
    if [0, 2, 3].iter().any(|&idx| columns[idx].is_none()) {
        return Err("활동, 아이템, 공식 확률(%) 열이 필요합니다.".into());
    }
    let mut rates = Vec::new();
    for (i, cells) in reader.records().enumerate() {
        let n = i + 2;
        let cells = cells.map_err(|_| format!("{n}행의 따옴표와 구분자를 확인하세요."))?;
        if cells.iter().all(str::is_empty) {
            continue;
        }
        if cells.len() != width {
            return Err(format!("{n}행의 열 수가 머리글과 다릅니다."));
        }
        let entry = row(columns.map(|col| col.map_or("", |i| &cells[i])))
            .map_err(|e| format!("{n}행 · {e}"))?;
        rates.push(entry);
    }
    if rates.is_empty() {
        return Err("등록할 확률 값이 없습니다.".into());
    }
    let mut seen = BTreeSet::new();
    for rate in &rates {
        if !seen.insert(&rate.target) {
            return Err(format!(
                "{} · {}에 같은 활동, 조건, 아이템이 중복되었습니다.",
                rate.target.activity, rate.target.item
            ));
        }
    }
    Ok(rates)
}

#[derive(Serialize)]
pub(super) struct Change {
    #[serde(flatten)]
    pub rate: Rate,
    change: &'static str,
}

pub(super) fn changed(db: &Connection, rates: Vec<Rate>) -> Result<Vec<Change>> {
    let mut latest = db
        .prepare(
            "SELECT r.percent,r.source,r.effective_date FROM official_rates r
         JOIN activities a ON a.id=r.activity_id JOIN items i ON i.id=r.item_id
         WHERE a.name=? AND a.condition=? AND i.name=? AND i.external_key IS NULL AND i.variant=''
         ORDER BY r.id DESC LIMIT 1",
        )
        .map_err(db_error)?;
    let mut changes = Vec::new();
    for rate in rates {
        let t = &rate.target;
        let prior = latest
            .query_row(params![t.activity, t.condition, t.item], |r| {
                Ok((
                    r.get::<_, f64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })
            .optional()
            .map_err(db_error)?;
        let change = match prior {
            Some((p, s, d))
                if p == rate.percent && s == rate.source && d == rate.effective_date =>
            {
                continue
            }
            Some(_) => "update",
            None => "add",
        };
        changes.push(Change { rate, change });
    }
    Ok(changes)
}
