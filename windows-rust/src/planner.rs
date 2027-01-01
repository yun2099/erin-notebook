//! One recipe per output, with all demand for an output joined before it
//! consumes stock. Time estimates use finish-to-start dependencies between lots.
use crate::{inventory, recipes};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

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

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
enum Mode {
    #[default]
    Serial,
    Facility,
    Slots,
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
    mode: Mode,
    slots: Option<usize>,
    #[serde(default)]
    shared_slots: bool,
    #[serde(default)]
    facility_slots: BTreeMap<String, usize>,
    #[serde(default)]
    levels: BTreeMap<String, u32>,
    #[serde(default)]
    choices: BTreeMap<String, String>,
}
#[derive(Deserialize)]
struct Recipe {
    id: String,
    name: String,
    kind: String,
    variant: String,
    yield_qty: Count,
    seconds: Option<Count>,
    facility: String,
    inputs: Vec<Part>,
    levels: Vec<Reduction>,
}
#[derive(Deserialize, Serialize)]
struct Part {
    name: String,
    qty: Count,
}
#[derive(Deserialize)]
struct Reduction {
    level: u32,
    reduction_sec: Count,
}

#[derive(Serialize)]
struct Step<'a> {
    id: &'a str,
    name: &'a str,
    kind: &'a str,
    variant: &'a str,
    facility: &'a str,
    level: u32,
    needed: Count,
    used: Count,
    missing: Count,
    batches: Count,
    produced: Count,
    extra: Count,
    unit_sec: Option<Count>,
    work_sec: Option<Count>,
    reduction_sec: Count,
    inputs: Vec<Part>,
    stage: usize,
    start_sec: Option<Count>,
    end_sec: Option<Count>,
}
type Graph<'a> = BTreeMap<&'a str, &'a Recipe>;

// Iterative DFS avoids overflowing the stack for long pasted chains. Reverse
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

// Place identical jobs on the first available slots. Find the last completion
// time by counting capacity, so a billion batches never allocate a billion jobs.
fn place(
    free: &mut [Count],
    ready: Count,
    seconds: Count,
    batches: Count,
) -> Result<(Count, Count)> {
    if seconds == 0 {
        return Ok((ready, ready));
    }
    let start = free.iter().copied().min().unwrap_or(0).max(ready);
    let capacity = |t: Count| {
        free.iter()
            .map(|s| t.saturating_sub(ready.max(*s)) / seconds)
            .sum::<Count>()
    };
    let mut lo = add(start, seconds)?;
    let mut hi = start
        .saturating_add(seconds.saturating_mul(batches))
        .min(MAX);
    if capacity(hi) < batches {
        return Err(HUGE.into());
    }
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if capacity(mid) >= batches {
            hi = mid
        } else {
            lo = mid + 1
        }
    }
    let mut tied = batches - capacity(lo - 1);
    for slot in free {
        let begin = (*slot).max(ready);
        let jobs = (lo - 1).saturating_sub(begin) / seconds;
        let until = begin + jobs * seconds;
        if tied > 0 && until + seconds == lo {
            *slot = lo;
            tied -= 1;
        } else if jobs > 0 {
            *slot = until;
        }
    }
    Ok((start, lo))
}

struct Timing {
    elapsed: Count,
    windows: Vec<(Count, Count)>,
}
fn schedule(steps: &[Step<'_>], req: &Request, mode: Mode) -> Result<Timing> {
    let mut queue = BTreeSet::new();
    let mut index = HashMap::new();
    let mut parents = vec![vec![]; steps.len()];
    let mut pending = vec![0usize; steps.len()];
    let mut ready = vec![0; steps.len()];
    for (i, step) in steps.iter().enumerate() {
        for part in &step.inputs {
            if let Some(&child) = index.get(part.name.as_str()) {
                let child: usize = child;
                parents[child].push(i);
                pending[i] += 1;
            }
        }
        if pending[i] == 0 {
            queue.insert((0, i));
        }
        index.insert(step.name, i);
    }
    let mut pools = BTreeMap::new();
    let mut windows = vec![(0, 0); steps.len()];
    let mut elapsed = 0;
    while let Some((at, i)) = queue.pop_first() {
        let step = &steps[i];
        let (pool, slots) = match mode {
            Mode::Serial => ("", 1),
            Mode::Facility => (step.facility, 1),
            Mode::Slots if req.shared_slots => ("", req.slots.unwrap_or(2)),
            Mode::Slots => (
                step.facility,
                req.facility_slots
                    .get(step.facility)
                    .copied()
                    .or(req.slots)
                    .unwrap_or(2),
            ),
        };
        let pool = pools.entry(pool).or_insert_with(|| vec![0; slots]);
        let range = place(
            pool,
            at,
            step.unit_sec.ok_or("시간 정보가 없습니다.")?,
            step.batches,
        )?;
        windows[i] = range;
        elapsed = elapsed.max(range.1);
        for &parent in &parents[i] {
            ready[parent] = ready[parent].max(range.1);
            pending[parent] -= 1;
            if pending[parent] == 0 {
                queue.insert((ready[parent], parent));
            }
        }
    }
    Ok(Timing { elapsed, windows })
}

pub(crate) fn calculate(db: &Connection, req: &Request) -> Result<Value> {
    let mut catalog = recipes::read(db)?;
    let all: Vec<Recipe> = serde_json::from_value(catalog["recipes"].take())
        .map_err(|_| "저장된 레시피 형식을 확인하세요.")?;
    let stock = match req.character_id {
        Some(cid) => inventory::inventory(db, cid, None)?,
        None => Value::Null,
    };
    solve(req, &all, &stock)
}

fn solve(req: &Request, all: &[Recipe], stock: &Value) -> Result<Value> {
    if !(1..=1_000_000_000_000).contains(&req.qty) {
        return Err("목표 수량은 1 이상 1조 이하의 정수로 입력하세요.".into());
    }
    if req.levels.values().any(|n| !(1..=100).contains(n))
        || req
            .slots
            .iter()
            .chain(req.facility_slots.values())
            .any(|n| !(1..=64).contains(n))
    {
        return Err("시설 레벨은 1~100, 슬롯은 1~64 범위에서 선택하세요.".into());
    }
    let by_id: HashMap<_, _> = all.iter().map(|v| (v.id.as_str(), v)).collect();
    let mut graph = Graph::new();
    let mut ambiguous = BTreeSet::new();
    for recipe in all {
        if let Some(prev) = graph.get(recipe.name.as_str()) {
            ambiguous.insert(recipe.name.as_str());
            if !prev.inputs.is_empty() || recipe.inputs.is_empty() {
                continue;
            }
        }
        graph.insert(&recipe.name, recipe);
    }
    for (name, id) in &req.choices {
        let choice = by_id
            .get(id.as_str())
            .filter(|r| r.name == *name)
            .ok_or("선택한 하위 레시피가 변경되었습니다. 다시 선택하세요.")?;
        graph.insert(&choice.name, choice);
    }
    // Comparing a shortage accounts for the target stock in the main plan.
    // Its components still consume on-hand inventory in this alternative.
    let target = match (&req.name, req.recipe_id.is_empty()) {
        (None, false) => by_id
            .get(req.recipe_id.as_str())
            .copied()
            .ok_or("목표 레시피가 없습니다. 목록을 새로 불러오세요.")?,
        (Some(name), true) => graph
            .get(name.as_str())
            .copied()
            .ok_or("이 재료로 등록된 가공·제작 레시피가 없습니다.")?,
        _ => return Err("목표 레시피 또는 부족 재료 하나를 선택하세요.".into()),
    };
    graph.insert(&target.name, target);
    let mut warnings = vec![];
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

    if req.name.is_some() {
        owned.remove(target.name.as_str());
    }
    let mut demand = BTreeMap::from([(target.name.as_str(), req.qty)]);
    let mut steps = vec![];
    let mut raw = vec![];
    let mut blocked = vec![];
    let mut used_stock = vec![];
    let mut unknown = vec![];
    let mut work = 0;
    let mut unassigned = false;
    let names = if owned.get(target.name.as_str()).copied().unwrap_or(0) >= req.qty {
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
        if ambiguous.contains(name) && name != target.name && !req.choices.contains_key(name) {
            warnings.push(format!(
                "{name}의 여러 레시피 중 하나를 자동 선택했습니다. 하위 레시피를 확인하세요."
            ));
        }
        if recipe.inputs.is_empty() {
            blocked.push(summary);
        }
        if recipe.yield_qty == 0 {
            return Err(format!("{name}의 산출량이 0입니다."));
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
        let facility = if recipe.facility.is_empty() {
            unassigned = true;
            "미지정"
        } else {
            &recipe.facility
        };
        let level = req.levels.get(facility).copied().unwrap_or(1);
        let reduction_sec = recipe
            .levels
            .iter()
            .filter(|r| r.level <= level)
            .max_by_key(|r| r.level)
            .map_or(0, |r| r.reduction_sec);
        let unit_sec = recipe
            .seconds
            .map(|n| {
                n.checked_sub(reduction_sec)
                    .ok_or("단축 시간이 기본 시간보다 큽니다.")
            })
            .transpose()?;
        let work_sec = unit_sec.map(|n| mul(n, batches)).transpose()?;
        if let Some(sec) = work_sec {
            work = add(work, sec)?;
        } else {
            unknown.push(name);
        }
        steps.push(Step {
            id: &recipe.id,
            name,
            kind: &recipe.kind,
            variant: &recipe.variant,
            facility,
            level,
            needed,
            used,
            missing,
            batches,
            produced,
            extra: produced - missing,
            unit_sec,
            work_sec,
            reduction_sec,
            inputs,
            stage: 0,
            start_sec: None,
            end_sec: None,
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
    if unassigned {
        warnings.push("시설을 지정하지 않은 작업은 같은 ‘미지정’ 시설에서 처리합니다.".into());
    }
    if !blocked.is_empty() {
        warnings.push("전체 투입 재료가 없는 레시피 아래는 계산하지 않았습니다. 부족분을 확정하려면 레시피를 보완하세요.".into());
    }
    if !unknown.is_empty() {
        warnings.push(format!(
            "1회 시간이 미입력된 항목이 있습니다. {}",
            unknown.join(", ")
        ));
    }
    let complete = unknown.is_empty() && blocked.is_empty();
    let mut times = json!({"serial":null,"facility":null,"slots":null});
    let mut elapsed = None;
    if complete {
        for (mode, key) in [
            (Mode::Serial, "serial"),
            (Mode::Facility, "facility"),
            (Mode::Slots, "slots"),
        ] {
            let result = schedule(&steps, req, mode)?;
            times[key] = result.elapsed.into();
            if mode == req.mode {
                elapsed = Some(result.elapsed);
                for (step, (start, end)) in steps.iter_mut().zip(result.windows) {
                    step.start_sec = Some(start);
                    step.end_sec = Some(end);
                }
            }
        }
    }
    Ok(
        json!({"target":target.name,"qty":req.qty,"mode":req.mode,"used":owned.get(target.name.as_str()).copied().unwrap_or_default().min(req.qty),
        "steps":steps,"raw":raw,"blocked":blocked,"used_stock":used_stock,"warnings":warnings,
        "elapsed_sec":elapsed,"work_sec":complete.then_some(work),"known_work_sec":work,"times":times}),
    )
}
