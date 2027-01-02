//! One official craft per output. Join demand before consuming stock and
//! rounding each item's production up to a whole number of batches.
use crate::{
    inventory,
    recipes::{self, Part, Recipe},
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Number, Value};
use std::collections::{btree_map::Entry, BTreeMap, BTreeSet, HashMap};

#[cfg(test)]
mod tests;

type Result<T> = std::result::Result<T, String>;
type Count = u64;
const MAX: Count = 9_007_199_254_740_991; // exact integers in both Rust and the browser
const HUGE: &str = "계산 범위를 초과했습니다. 목표 수량이나 레시피를 확인하세요.";
fn add(a: Count, b: Count) -> Result<Count> {
    a.checked_add(b)
        .filter(|x| *x <= MAX)
        .ok_or_else(|| HUGE.into())
}
fn mul(a: Count, b: Count) -> Result<Count> {
    a.checked_mul(b)
        .filter(|x| *x <= MAX)
        .ok_or_else(|| HUGE.into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    #[serde(default)]
    recipe_id: String,
    name: Option<String>,
    qty: Count,
    character_id: Option<i64>,
    #[serde(default)]
    choices: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct Step<'a> {
    id: &'a str,
    name: &'a str,
    variant: &'a str,
    variant_type: &'static str,
    stage: usize,
    needed: Count,
    used: Count,
    missing: Count,
    batches: Count,
    produced: Count,
    extra: Count,
    inputs: Vec<Part>,
    #[serde(skip_serializing_if = "Option::is_none")]
    success_rate: Option<&'a Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    critical_success_rate: Option<&'a Number>,
}

type Graph<'a> = BTreeMap<&'a str, &'a Recipe>;

// Iterative DFS avoids overflowing the stack for long recipe chains. Reverse
// postorder ensures that every consumer has contributed its demand first.
fn order<'a>(graph: &Graph<'a>, root: &'a str) -> Result<Vec<&'a str>> {
    let mut stack = vec![(root, false)];
    let mut path = Vec::new();
    let mut active = BTreeSet::new();
    let mut done = BTreeSet::new();
    let mut result = Vec::new();
    while let Some((name, exit)) = stack.pop() {
        if exit {
            active.remove(name);
            path.pop();
            done.insert(name);
            result.push(name);
            continue;
        }
        if done.contains(name) {
            continue;
        }
        if !active.insert(name) {
            let first = path.iter().position(|x| *x == name).unwrap_or(0);
            path.push(name);
            return Err(format!(
                "순환 레시피를 발견했습니다. {}",
                path[first..].join(" → ")
            ));
        }
        path.push(name);
        stack.push((name, true));
        if let Some(recipe) = graph.get(name) {
            for item in &recipe.inputs {
                stack.push((&item.name, false));
            }
        }
    }
    result.reverse();
    Ok(result)
}

fn stock_by_name<'a>(
    stock: &'a Value,
    warnings: &mut Vec<String>,
) -> Result<BTreeMap<&'a str, Count>> {
    let mut owned = BTreeMap::<&str, Count>::new();
    if let Some(rows) = stock["rows"].as_array() {
        let mut same_name = false;
        for row in rows {
            let name = row["name"].as_str().ok_or("재고 품목명을 확인하세요.")?;
            let qty = row["subtotal"].as_u64().ok_or("재고 수량을 확인하세요.")?;
            let entry = owned.entry(name).or_default();
            same_name |= *entry > 0;
            *entry = add(*entry, qty)?;
        }
        if same_name {
            warnings.push("이름이 같은 재고는 구분 값과 관계없이 합산했습니다.".to_string());
        }
        if ["bag", "personal", "shared"]
            .iter()
            .any(|k| stock["locations"][k]["status"] != "ok")
        {
            warnings.push(
                "미조회 또는 실패한 위치가 있어 마지막으로 확인한 수량만 사용했습니다.".into(),
            );
        }
    } else {
        warnings.push("선택한 캐릭터가 없어 보유량을 0으로 계산했습니다.".into());
    }
    Ok(owned)
}

pub(crate) fn calculate(db: &Connection, req: &Request) -> Result<Value> {
    if !(1..=1_000_000_000_000).contains(&req.qty) {
        return Err("목표 수량은 1 이상 1조 이하의 정수로 입력하세요.".into());
    }
    let crafts = recipes::load(db, true)?;
    let by_id: HashMap<_, _> = crafts.iter().map(|v| (v.id.as_str(), v)).collect();
    let mut graph = Graph::new();
    let mut automatic = BTreeSet::new();
    for recipe in &crafts {
        let name = recipe.name.as_str();
        if let Entry::Vacant(entry) = graph.entry(name) {
            entry.insert(recipe);
        } else {
            automatic.insert(name);
        }
    }
    for (name, id) in &req.choices {
        let choice = by_id
            .get(id.as_str())
            .filter(|r| r.name == *name)
            .ok_or("선택한 하위 레시피가 변경되었습니다. 다시 선택하세요.")?;
        graph.insert(&choice.name, choice);
        automatic.remove(name.as_str());
    }
    let target = match (&req.name, req.recipe_id.is_empty()) {
        (None, false) => {
            let recipe = by_id
                .get(req.recipe_id.as_str())
                .copied()
                .ok_or("목표 품목의 공식 제작 레시피가 없습니다. 목록을 새로 불러오세요.")?;
            graph.insert(&recipe.name, recipe);
            automatic.remove(recipe.name.as_str());
            recipe
        }
        (Some(name), true) => graph
            .get(name.as_str())
            .copied()
            .ok_or("이 품목의 공식 제작 레시피가 없습니다.")?,
        _ => return Err("목표 제작 레시피 또는 품목명 하나를 선택하세요.".into()),
    };

    let stock = match req.character_id {
        Some(cid) => inventory::inventory(db, cid, None)?,
        None => Value::Null,
    };
    let mut warnings = vec![];
    let owned = stock_by_name(&stock, &mut warnings)?;
    let target_used = owned
        .get(target.name.as_str())
        .copied()
        .unwrap_or(0)
        .min(req.qty);
    let mut demand = BTreeMap::from([(target.name.as_str(), req.qty)]);
    let mut steps = vec![];
    let mut raw = vec![];
    let mut used_stock = vec![];
    let names = if target_used == req.qty {
        vec![target.name.as_str()]
    } else {
        order(&graph, &target.name)?
    };
    for name in names {
        let needed = demand.get(name).copied().unwrap_or(0);
        if needed == 0 {
            continue;
        }
        let have = owned.get(name).copied().unwrap_or(0);
        let used = have.min(needed);
        let missing = needed - used;
        let summary = json!({"name":name,"needed":needed,"used":used,"missing":missing});
        if used > 0 {
            used_stock.push(summary.clone());
        }
        if missing == 0 {
            continue;
        }
        let Some(recipe) = graph.get(name) else {
            raw.push(summary);
            continue;
        };
        if automatic.contains(name) {
            warnings.push(format!(
                "{name}에 여러 제작법이 있어 첫 번째 변형을 자동 선택했습니다."
            ));
        }
        if recipe.inputs.is_empty() {
            warnings.push(format!("{name}의 공식 투입 재료 목록이 비어 있습니다."));
        }
        let batches = missing.div_ceil(recipe.yield_qty);
        let produced = mul(batches, recipe.yield_qty)?;
        let mut inputs = vec![];
        for item in &recipe.inputs {
            let qty = mul(item.qty, batches)?;
            let amount = demand.entry(&item.name).or_default();
            *amount = add(*amount, qty)?;
            inputs.push(Part {
                name: item.name.clone(),
                qty,
            });
        }
        steps.push(Step {
            id: &recipe.id,
            name,
            variant: &recipe.variant,
            variant_type: recipe.variant_type,
            stage: 0,
            needed,
            used,
            missing,
            batches,
            produced,
            extra: produced - missing,
            inputs,
            success_rate: recipe.success_rate.as_ref(),
            critical_success_rate: recipe.critical_success_rate.as_ref(),
        });
    }
    steps.reverse();
    let mut stages = HashMap::new();
    for step in &mut steps {
        step.stage = 1 + step
            .inputs
            .iter()
            .filter_map(|item| stages.get(item.name.as_str()))
            .copied()
            .max()
            .unwrap_or(0);
        stages.insert(step.name, step.stage);
    }
    steps.sort_by_key(|step| step.stage);
    raw.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Ok(json!({
        "target": target.name, "qty": req.qty, "used": target_used,
        "steps": steps, "raw": raw, "used_stock": used_stock, "warnings": warnings
    }))
}
