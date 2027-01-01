//! Validation and canonicalization shared by preview and storage.

use chrono::{DateTime, Datelike, SecondsFormat};
use serde::{Deserialize, Serialize};
use serde_json::{ser::Formatter, Serializer, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io};

pub(super) const MAX_QTY: i64 = 1_000_000_000_000;
pub(super) const KINDS: [&str; 3] = ["bag", "personal", "shared"];

// Declaration order is alphabetical for compatibility with the original
// Python client's sort_keys=True. Include nulls and defaults when hashing.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Payload {
    pub account: String,
    pub captured_at: Option<String>,
    pub character: String,
    pub locations: BTreeMap<String, Location>,
    pub request_id: Option<String>,
    pub server: String,
    #[serde(default = "default_source")]
    pub source: String,
}

fn default_source() -> String {
    "mcp".into()
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Location {
    pub complete: bool,
    pub error: Option<String>,
    pub items: Option<Vec<Item>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Item {
    pub external_id: Option<String>,
    pub name: String,
    pub qty: i64,
    #[serde(default)]
    pub variant: String,
}

fn clean(field: &mut String, label: &str, empty_ok: bool) -> Result<(), String> {
    if field.trim() != field {
        *field = field.trim().to_owned();
    }
    if (!empty_ok && field.is_empty())
        || field.chars().count() > 160
        || field.chars().any(|c| c.is_ascii_control())
    {
        return Err(format!("{label} 값을 한 줄, 160자 이내로 입력하세요."));
    }
    Ok(())
}

impl Payload {
    pub fn parse(value: &Value) -> Result<Self, String> {
        // Serde structs may also accept positional arrays, which are not part of
        // the public transfer format.
        let places = value
            .get("locations")
            .and_then(Value::as_object)
            .filter(|p| !p.is_empty())
            .ok_or("가방·개인보관함·공용보관함 중 하나 이상을 지정하세요.")?;
        for (kind, place) in places {
            if !KINDS.contains(&kind.as_str()) || !place.is_object() {
                return Err("지원하지 않는 보관 위치 또는 재고 형식입니다.".into());
            }
            if let Some(rows) = place.get("items").and_then(Value::as_array) {
                if rows.len() > 50_000 || !rows.iter().all(Value::is_object) {
                    return Err("위치별 items에는 품목 객체를 최대 50,000개까지 입력하세요.".into());
                }
            }
        }
        let mut p = Self::deserialize(value)
            .map_err(|_| "동기화 JSON의 필수 항목, 수량 자료형 및 알 수 없는 필드를 확인하세요.")?;
        clean(&mut p.account, "계정 별칭", false)?;
        clean(&mut p.server, "서버", false)?;
        clean(&mut p.character, "캐릭터", false)?;
        if let Some(key) = &mut p.request_id {
            clean(key, "request_id", false)?;
        }
        if !matches!(p.source.as_str(), "cli" | "mcp" | "manual" | "csv") {
            return Err("출처는 cli, mcp, manual, csv 중 하나여야 합니다.".into());
        }
        if let Some(when) = &mut p.captured_at {
            let date = DateTime::parse_from_rfc3339(when)
                .map_err(|_| "captured_at에 시간대가 있는 ISO 8601 시각을 입력하세요.")?;
            if !(1..=9999).contains(&date.year())
                || !(1..=9999).contains(&date.naive_utc().year())
                || date.timestamp_subsec_micros() >= 1_000_000
            {
                return Err("captured_at이 지원하는 시각 범위를 벗어났습니다.".into());
            }
            let precision = if date.timestamp_subsec_micros() == 0 {
                SecondsFormat::Secs
            } else {
                SecondsFormat::Micros
            };
            *when = date.to_rfc3339_opts(precision, true);
        }
        for place in p.locations.values_mut() {
            if let Some(error) = &mut place.error {
                *error = error.trim().to_owned();
                if error.chars().count() > 500 {
                    return Err("오류 메시지는 500자 이내로 입력하세요.".into());
                }
            }
            if place.complete
                && (place.items.is_none() || !place.error.as_deref().unwrap_or("").is_empty())
            {
                return Err("완료한 위치에는 오류 없이 전체 items 목록이 필요합니다. 빈 위치는 []로 표시하세요.".into());
            }
            for entry in place.items.iter_mut().flatten() {
                clean(&mut entry.name, "품목명", false)?;
                clean(&mut entry.variant, "구분", true)?;
                if let Some(key) = &mut entry.external_id {
                    clean(key, "외부 ID", false)?;
                }
                if !(0..=MAX_QTY).contains(&entry.qty) {
                    return Err("수량은 0 이상 1조 이하인 정수여야 합니다.".into());
                }
            }
        }
        Ok(p)
    }

    pub fn digest(&self) -> Result<Option<String>, String> {
        if self.request_id.is_none() {
            return Ok(None);
        }
        let mut serialized = Serializer::with_formatter(Sha256::new(), PythonSpacing);
        self.serialize(&mut serialized)
            .map_err(|_| "동기화 요청을 확인하지 못했습니다.")?;
        Ok(Some(format!("{:x}", serialized.into_inner().finalize())))
    }
}

// Python's default separators are ", " and ": ", including nested objects.
struct PythonSpacing;

impl Formatter for PythonSpacing {
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first {
            Ok(())
        } else {
            w.write_all(b", ")
        }
    }
    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.begin_array_value(w, first)
    }
    fn begin_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b": ")
    }
}
