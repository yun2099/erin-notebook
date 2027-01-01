use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

const MAX: i64 = 1_000_000_000_000;
pub(super) type Book = BTreeMap<Key, Entry>;

pub(super) fn label(s: &str, field: &str) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > 160 || s.chars().any(char::is_control) {
        return Err(format!("{field} 값을 한 줄, 1~160자로 입력하세요."));
    }
    Ok(s.to_owned())
}

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Variant {
    None,
    Number(i64),
    Text(String),
}

impl Variant {
    fn display(&self) -> String {
        match self {
            Self::None => String::new(),
            Self::Number(n) => n.to_string(),
            Self::Text(s) => s.clone(),
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Number(_) => "number",
            Self::Text(_) => "text",
        }
    }

    pub(super) fn parse(s: &str, kind: Option<&str>) -> Result<Self, String> {
        match (s.trim(), kind) {
            ("", None | Some("none")) => Ok(Self::None),
            (s, None | Some("text")) => Ok(Self::Text(label(s, "변형")?)),
            (s, Some("number")) => s
                .parse::<i64>()
                .map(Self::Number)
                .map_err(|_| "숫자 변형에는 정수를 입력하세요.".into()),
            _ => Err("변형과 변형의 자료형을 확인하세요.".into()),
        }
    }
}

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct Key {
    pub kind: String,
    pub name: String,
    pub variant: Variant,
}

impl Key {
    pub fn id(&self) -> String {
        let identity = json!([self.kind, self.name, self.variant]);
        format!("{:x}", Sha256::digest(identity.to_string()))
    }

    pub fn from_json(data: &Value, old: Option<&Key>) -> Result<Self, String> {
        let text = |key: &str| {
            data.get(key)
                .map(|v| v.as_str().ok_or("문자열 형식을 확인하세요."))
                .transpose()
        };
        let kind = text("kind")?
            .or_else(|| old.map(|k| k.kind.as_str()))
            .unwrap_or("");
        if !matches!(kind, "craft" | "alter") {
            return Err("종류는 제작 또는 가공을 선택하세요.".into());
        }
        let name = text("name")?
            .or_else(|| old.map(|k| k.name.as_str()))
            .unwrap_or("");
        let input = text("variant")?;
        let tag = text("variant_type")?;
        let variant = match old {
            Some(key)
                if input.is_none_or(|s| s == key.variant.display())
                    && tag.is_none_or(|t| t == key.variant.kind()) =>
            {
                key.variant.clone()
            }
            _ => Variant::parse(input.unwrap_or(""), tag)?,
        };
        Ok(Self {
            kind: kind.to_owned(),
            name: label(name, "산출물")?,
            variant,
        })
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    name: String,
    qty: i64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Level {
    level: i64,
    reduction_sec: i64,
}

pub(super) struct Base {
    yield_qty: i64,
    inputs: Vec<Input>,
}

// Only the complete per-craft requirements have a place in a planning recipe.
// Owned counts and all altering shortage data belong to the master view.
pub(super) fn original(kind: &str, encoded: &str) -> Result<Base, String> {
    let error = "공식 레시피를 읽을 수 없습니다.";
    let row: Value = serde_json::from_str(encoded).map_err(|_| error)?;
    let mut inputs = Vec::new();
    let output = if kind == "craft" {
        for item in row["Ingredients"].as_array().ok_or(error)? {
            inputs.push(Input {
                name: item["DisplayName"].as_str().ok_or(error)?.to_owned(),
                qty: item["Required"].as_i64().ok_or(error)?,
            });
        }
        "ProducedPerCraft"
    } else {
        "ProducedPerWork"
    };
    Ok(Base {
        yield_qty: row[output].as_i64().ok_or(error)?,
        inputs,
    })
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Patch {
    #[serde(skip_serializing_if = "Option::is_none")]
    yield_qty: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inputs: Option<Vec<Input>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seconds: Option<i64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    facility: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    levels: Vec<Level>,
}

#[derive(Default)]
pub(super) struct Entry {
    pub base: Option<Base>,
    pub patch: Patch,
}

fn parse_array<T: serde::de::DeserializeOwned>(
    rows: &Value,
    field: &str,
) -> Result<Vec<T>, String> {
    if rows
        .as_array()
        .is_none_or(|a| !a.iter().all(Value::is_object))
    {
        return Err(format!("{field} 목록 형식을 확인하세요."));
    }
    serde_json::from_value(rows.clone())
        .map_err(|_| format!("{field} 이름과 정수 값을 확인하세요."))
}

fn inputs(rows: &Value) -> Result<Vec<Input>, String> {
    let mut items: Vec<Input> = parse_array(rows, "재료")?;
    let mut names = HashSet::new();
    for item in &mut items {
        item.name = label(&item.name, "재료명")?;
        if !names.insert(item.name.clone()) {
            return Err("같은 재료를 여러 번 입력했습니다.".into());
        }
        if !(1..=MAX).contains(&item.qty) {
            return Err("재료량은 1~1조 사이의 정수로 입력하세요.".into());
        }
    }
    Ok(items)
}

fn same_inputs(left: &[Input], right: &[Input]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let map: BTreeMap<_, _> = left.iter().map(|m| (&m.name, m.qty)).collect();
    right.iter().all(|m| map.get(&m.name) == Some(&m.qty))
}

impl Entry {
    fn yield_qty(&self) -> Option<i64> {
        self.patch
            .yield_qty
            .or_else(|| self.base.as_ref().map(|r| r.yield_qty))
    }

    fn inputs(&self) -> &[Input] {
        self.patch
            .inputs
            .as_deref()
            .or_else(|| self.base.as_ref().map(|r| r.inputs.as_slice()))
            .unwrap_or_default()
    }

    pub fn render(&self, key: &Key) -> Value {
        json!({
            "id": key.id(), "kind": key.kind, "name":key.name,
            "variant":key.variant.display(), "variant_type":key.variant.kind(),
            "yield_qty": self.yield_qty(), "inputs": self.inputs(),
            "facility": self.patch.facility, "seconds": self.patch.seconds, "levels": self.patch.levels,
            "official": self.base.is_some(), "edited": self.base.is_some() && self.patch != Patch::default(),
        })
    }

    pub fn edit(&mut self, data: &Value) -> Result<(), String> {
        // A full edit form resubmits unchanged official fields. Only persist
        // changes, so subsequent CLI refreshes update the untouched fields.
        if let Some(value) = data.get("yield_qty") {
            let qty = value
                .as_i64()
                .filter(|q| (1..=MAX).contains(q))
                .ok_or("산출량은 1~1조 사이의 정수로 입력하세요.")?;
            if self.yield_qty() != Some(qty) {
                self.patch.yield_qty = self
                    .base
                    .as_ref()
                    .is_none_or(|r| r.yield_qty != qty)
                    .then_some(qty);
            }
        }
        if self.yield_qty().is_none() {
            return Err("신규 레시피에는 산출량이 필요합니다.".into());
        }
        if let Some(value) = data.get("inputs") {
            let list = inputs(value)?;
            if !same_inputs(&list, self.inputs()) {
                let defaults = self.base.as_ref().map_or(&[][..], |r| r.inputs.as_slice());
                self.patch.inputs = (!same_inputs(&list, defaults)).then_some(list);
            }
        }
        if let Some(value) = data.get("seconds") {
            self.patch.seconds = if value.is_null() {
                None
            } else {
                Some(
                    value
                        .as_i64()
                        .filter(|q| (0..=MAX).contains(q))
                        .ok_or("기본시간은 0~1조 사이의 정수 초로 입력하세요.")?,
                )
            };
        }
        if let Some(value) = data.get("facility") {
            let name = value.as_str().ok_or("시설 이름을 확인하세요.")?.trim();
            self.patch.facility = if name.is_empty() {
                String::new()
            } else {
                label(name, "시설")?
            };
        }
        if let Some(value) = data.get("levels") {
            self.patch.levels = parse_array(value, "레벨별 단축 시간")?;
            self.patch.levels.sort_by_key(|l| l.level);
        }
        let mut previous = None;
        for level in &self.patch.levels {
            let seconds = self
                .patch
                .seconds
                .ok_or("레벨별 단축 시간을 쓰려면 기본시간을 입력하세요.")?;
            if !(1..=100).contains(&level.level) || previous == Some(level.level) {
                return Err("시설 레벨은 1~100 범위에서 중복 없이 입력하세요.".into());
            }
            if !(0..=seconds).contains(&level.reduction_sec) {
                return Err("단축 시간은 0초 이상, 기본시간 이하의 정수여야 합니다.".into());
            }
            previous = Some(level.level);
        }
        Ok(())
    }
}
