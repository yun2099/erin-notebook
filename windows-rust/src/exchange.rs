//! Inventory spreadsheet interchange. The sync validator and DB stay outside this module.

use csv::{ReaderBuilder, Terminator, WriterBuilder};
use serde_json::{json, Value};
use std::collections::HashMap;

const LOCATIONS: [(&str, &str); 3] = [
    ("bag", "가방"),
    ("personal", "개인보관함"),
    ("shared", "공용보관함"),
];
const IDENTITY: [&str; 3] = ["account", "server", "character"];
const FIELDS: [&str; 9] = [
    "item_id",
    "external_id",
    "variant",
    "name",
    "bag",
    "personal",
    "shared",
    "subtotal",
    "total",
];

// The extra apostrophe keeps Excel from interpreting text as a formula. Double
// a literal leading apostrophe as well so the transformation is reversible.
fn needs_escape(s: &str) -> bool {
    s.starts_with(['=', '+', '-', '@', '\''])
}

fn excel_cell(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) if needs_escape(s) => format!("'{s}"),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}

fn unescape(s: &str) -> &str {
    s.strip_prefix('\'')
        .filter(|rest| needs_escape(rest))
        .unwrap_or(s)
}

pub fn export_csv(owner: &Value, stock: &Value) -> Result<Vec<u8>, String> {
    let rows = stock["rows"]
        .as_array()
        .ok_or("내보낼 재고 목록이 없습니다.")?;
    let mut writer = WriterBuilder::new()
        .terminator(Terminator::CRLF)
        .from_writer(vec![0xef, 0xbb, 0xbf]);
    let mut header = [
        "계정",
        "서버",
        "캐릭터",
        "품목ID",
        "외부ID",
        "구분",
        "아이템명",
        "가방",
        "개인보관함",
        "공용보관함",
        "확인분 소계",
        "총합",
    ]
    .map(String::from)
    .to_vec();
    let identity = IDENTITY.map(|field| excel_cell(&owner[field]));
    let mut details = Vec::new();
    for (kind, label) in LOCATIONS {
        for (key, suffix) in [
            ("captured_at", "조회시각"),
            ("source", "출처"),
            ("status", "상태"),
        ] {
            header.push(format!("{label} {suffix}"));
            details.push(excel_cell(&stock["locations"][kind][key]));
        }
    }
    writer
        .write_record(header)
        .map_err(|_| "CSV 머리글을 만들 수 없습니다.")?;
    for row in rows {
        let fields = FIELDS.map(|field| excel_cell(&row[field]));
        writer
            .write_record(identity.iter().chain(&fields).chain(&details))
            .map_err(|_| "재고를 CSV로 변환할 수 없습니다.")?;
    }
    writer
        .into_inner()
        .map_err(|_| "CSV 파일을 완성할 수 없습니다.".to_owned())
}

pub(crate) fn quantity(text: &str) -> Option<u64> {
    // Allow plain integers or properly grouped thousands, including Excel TSV.
    if text.is_empty() || text.len() > 17 {
        return None;
    }
    let mut groups = text.split(',');
    let first = groups.next()?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !digits(first)
        || (text.contains(',') && !(1..=3).contains(&first.len()))
        || !groups.all(|part| part.len() == 3 && digits(part))
    {
        return None;
    }
    text.replace(',', "")
        .parse::<u64>()
        .ok()
        .filter(|&n| n <= 1_000_000_000_000)
}

// The csv crate accepts unfinished quoted fields. A truncated file must never
// become a complete location snapshot just because its last field looks valid.
pub(crate) fn check_quotes(text: &str, delimiter: u8) -> Result<(), String> {
    let mut bytes = text.bytes().peekable();
    let mut start = true;
    while let Some(ch) = bytes.next() {
        if start && ch == b'"' {
            loop {
                if !bytes.any(|c| c == b'"') {
                    return Err("닫히지 않은 큰따옴표가 있습니다.".into());
                }
                match bytes.peek().copied() {
                    Some(b'"') => {
                        bytes.next();
                    }
                    Some(c) if c != delimiter && !matches!(c, b'\r' | b'\n') => {
                        return Err("큰따옴표 뒤의 구분자를 확인하세요.".into())
                    }
                    _ => break,
                }
            }
        }
        start = ch == delimiter || matches!(ch, b'\r' | b'\n');
    }
    Ok(())
}

/// Parse whole-location data. Omitted or wholly blank columns remain untouched.
/// Explicit zeros describe known empty quantities. Validate the returned value
/// with the common sync validator before saving it.
pub fn parse_csv(
    text: &str,
    account: &str,
    server: &str,
    character: &str,
) -> Result<Value, String> {
    let text = text
        .trim_start_matches('\u{feff}')
        .trim_matches(['\r', '\n']);
    if text.is_empty() {
        return Err("재고 표를 입력해 주세요.".into());
    }
    let delimiter = if text.lines().next().unwrap_or("").contains('\t') {
        b'\t'
    } else {
        b','
    };
    check_quotes(text, delimiter)?;
    let mut reader = ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true) // skip whitespace-only rows before enforcing the column count
        .from_reader(text.as_bytes());
    let mut index = HashMap::new();
    let header = reader
        .headers()
        .map_err(|_| "재고 표의 첫 행을 확인하세요.")?;
    for (i, cell) in header.iter().enumerate() {
        let field = cell.trim().replace(' ', "");
        if field.is_empty() || index.insert(field, i).is_some() {
            return Err("빈 열 제목이나 중복된 열 제목이 있습니다.".into());
        }
    }
    if !index.contains_key("아이템명")
        || !LOCATIONS
            .iter()
            .any(|&(_, label)| index.contains_key(label))
    {
        return Err(
            "아이템명과 가방·개인보관함·공용보관함 중 한 개 이상의 열이 필요합니다.".into(),
        );
    }

    let identity = [
        ("계정", account.trim()),
        ("서버", server.trim()),
        ("캐릭터", character.trim()),
    ];
    let mut items: [Vec<Value>; 3] = Default::default();
    let mut first_blank = [None; 3];
    for (offset, record) in reader.records().enumerate() {
        let line = offset + 2;
        let cells = record.map_err(|_| format!("{line}행의 구분자와 큰따옴표를 확인하세요."))?;
        if cells.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        if cells.len() != index.len() {
            return Err(format!("{line}행의 열 개수가 머리글과 다릅니다."));
        }
        let get = |key: &str| {
            index
                .get(key)
                .map(|&i| unescape(cells[i].trim()))
                .unwrap_or("")
        };
        for (key, expected) in identity {
            let found = get(key);
            if !found.is_empty() && found != expected {
                return Err(format!("{line}행의 {key} 정보가 선택한 대상과 다릅니다."));
            }
        }
        let name = get("아이템명");
        if name.is_empty() {
            return Err(format!("{line}행의 아이템명이 비었습니다."));
        }
        let external_id = get("외부ID");
        let variant = get("구분");
        for (i, (_, label)) in LOCATIONS.into_iter().enumerate() {
            let value = get(label);
            if value.is_empty() {
                first_blank[i].get_or_insert(line);
                continue;
            }
            let qty = quantity(value).ok_or_else(|| {
                format!("{line}행 {label} 수량은 0 이상 1조 이하의 정수로 입력하세요.")
            })?;
            if items[i].len() >= 50_000 {
                return Err(format!(
                    "{label}은 한 번에 50,000행까지 가져올 수 있습니다."
                ));
            }
            items[i].push(json!({
                "name": name, "qty": qty, "variant": variant,
                "external_id": (!external_id.is_empty()).then_some(external_id),
            }));
        }
    }

    let mut payload = json!({
        "account": account.trim(), "server": server.trim(), "character": character.trim(),
        "source": "csv", "locations": {}
    });
    let mut observed = false;
    for (i, lines) in items.into_iter().enumerate() {
        if lines.is_empty() {
            continue;
        }
        let (kind, label) = LOCATIONS[i];
        if let Some(line) = first_blank[i] {
            return Err(format!(
                "{line}행 {label} 수량이 비었습니다. 보유하지 않은 품목은 0을 넣으세요."
            ));
        }
        let entry = &mut payload["locations"][kind];
        entry["complete"] = Value::Bool(true);
        entry["items"] = Value::Array(lines);
        observed = true;
    }
    if !observed {
        return Err(
            "가져올 수량이 없습니다. 전체 위치를 비우려면 JSON에 items: []를 명시하세요.".into(),
        );
    }
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Value, String> {
        parse_csv(text, "계정", "서버", "캐릭터")
    }

    #[test]
    fn excel_round_trip_preserves_unknowns_and_escaped_text() {
        let owner = json!({"id":1,"account":"=A","server":"-S","character":"+C"});
        let stock = json!({
            "locations": {
                "bag":{"captured_at":"2027-01-01T00:00:00Z","source":"mcp","status":"ok"},
                "personal":{"status":"missing"},
                "shared":{"captured_at":"2027-01-01T00:00:00Z","source":"manual","status":"failed"}
            },
            "rows":[{
                "item_id":7,"external_id":"@123","variant":"'고급","name":"=철, \"광석\"",
                "bag":4,"personal":null,"shared":0,"subtotal":4,"total":null
            }]
        });
        let csv = String::from_utf8(export_csv(&owner, &stock).unwrap()).unwrap();
        assert!(csv.starts_with("\u{feff}계정,서버,캐릭터,품목ID,외부ID,구분,아이템명,가방,개인보관함,공용보관함,확인분 소계,총합,가방 조회시각"));
        assert!(
            csv.contains("공용보관함 상태\r\n'=A,'-S,'+C,7,'@123,''고급,\"'=철, \"\"광석\"\"\"")
        );
        assert!(csv.ends_with(
            ",4,,0,4,,2027-01-01T00:00:00Z,mcp,ok,,,missing,2027-01-01T00:00:00Z,manual,failed\r\n"
        ));
        let result = parse_csv(&csv, "=A", "-S", "+C").unwrap();
        assert_eq!(result["source"], "csv");
        assert!(result["locations"].get("personal").is_none());
        assert_eq!(
            result["locations"]["bag"],
            json!({"complete":true, "items":[
                {"external_id":"@123","variant":"'고급","name":"=철, \"광석\"","qty":4}
            ]})
        );
        assert_eq!(result["locations"]["shared"]["items"][0]["qty"], 0);
        assert!(parse_csv(&csv, "=A", "다른 서버", "+C").is_err());
    }

    #[test]
    fn spreadsheet_import_accepts_grouping_reordered_headers_and_repeated_items() {
        let text = "개인 보관함\t아이템명\t가방\n\t철광석\t1,234\n\t철광석\t0";
        let payload = parse(text).unwrap();
        assert_eq!(payload["locations"].as_object().unwrap().len(), 1);
        assert_eq!(
            payload["locations"]["bag"]["items"],
            json!([
                {"name":"철광석","qty":1234,"external_id":null,"variant":""},
                {"name":"철광석","qty":0,"external_id":null,"variant":""}
            ])
        );
        let csv = "아이템명,공용보관함\r\n양털,\"1,000,000,000,000\"\r\n";
        assert_eq!(
            parse(csv).unwrap()["locations"]["shared"]["items"][0]["qty"],
            1_000_000_000_000_u64
        );
    }

    #[test]
    fn rejects_incomplete_ambiguous_and_malformed_sheets() {
        for text in [
            "",
            "아이템명,가방\n",
            "아이템명,가방\n꽃,",
            "아이템명,가방\n,1",
            "아이템명,가방\n꽃,1\n나무,",
            "아이템명,가방\n꽃,\n나무,2",
            "아이템명,개인 보관함,개인보관함\n꽃,1,1",
            "아이템명,창고\n꽃,1",
            "아이템명,가방\n꽃,1,2",
            "아이템명,가방\n꽃,\"1",
            "아이템명,가방\n꽃,\"1\"x",
            "아이템명,가방,캐릭터\n꽃,2,다른 캐릭터",
            "아이템명,가방,계정\n꽃,2,다른 계정",
        ] {
            assert!(parse(text).is_err(), "{text:?}");
        }
        for invalid in [
            "-1",
            "2.5",
            "1e3",
            "+4",
            "1,00",
            ",000",
            "12,3456",
            "1000000000001",
            "123456789012345678",
        ] {
            assert!(
                parse(&format!("아이템명\t가방\n꽃\t{invalid}")).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn header_only_export_cannot_empty_stock() {
        let bytes = export_csv(&json!({}), &json!({"rows":[]})).unwrap();
        assert!(parse(std::str::from_utf8(&bytes).unwrap()).is_err());
    }
}
