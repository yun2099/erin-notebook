//! Derive a short-lived list of zero-argument reads from local capabilities.
//! The Windows CLI has its own reviewed allowlist. Its BodyExample strings
//! are documentation and are never used as arguments.
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Selection {
    pub revision: String,
    pub ids: Vec<String>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Group {
    Unspecified,
    Query,
    Action,
}

struct Entry<'a> {
    name: &'a str,
    spec: &'a Value,
    section: Group,
}

pub(super) struct Read {
    pub id: String,
    pub name: String,
    topic: &'static str,
    official: bool,
}

pub(super) struct Catalog {
    revision: String,
    pub reads: Vec<Read>,
    pub skipped: Vec<Value>,
    // Parameterized market lookups can never be selected in a zero-argument bundle.
    market: BTreeMap<String, String>,
}

fn key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn section(s: &str) -> Option<Group> {
    match key(s).as_str() {
        "commands" | "availablecommands" | "supportedcommands" | "commandlist" | "tools"
        | "operations" => Some(Group::Unspecified),
        "query" | "queries" | "read" | "reads" | "readonly" | "querycommands"
        | "readonlycommands" | "readcommands" => Some(Group::Query),
        "action" | "actions" | "write" | "writes" | "mutations" | "actioncommands"
        | "writecommands" => Some(Group::Action),
        _ => None,
    }
}

fn name_of(v: &Value) -> Option<&str> {
    v.as_str().or_else(|| {
        [
            "Command",
            "name",
            "command",
            "commandName",
            "command_name",
            "id",
        ]
        .iter()
        .find_map(|s| v[s].as_str())
    })
}

// Traverse known manifest containers only. Do not harvest examples or nested
// output fields, even if a result schema also has a field named "commands".
fn entries<'a>(v: &'a Value, context: Option<Group>, out: &mut Vec<Entry<'a>>, depth: usize) {
    if depth > 6 {
        return;
    }
    let parent = context.unwrap_or(Group::Unspecified);
    if let Some(list) = v.as_array() {
        for item in list {
            let mut container = false;
            if let Some(fields) = item.as_object() {
                for (k, child) in fields {
                    if !child.is_array() && !child.is_object() {
                        continue;
                    }
                    if let Some(group) = section(k) {
                        container = true;
                        let inherited = parent.combine(classify(item));
                        entries(child, Some(inherited.combine(group)), out, depth + 1);
                    }
                }
            }
            if !container {
                if let Some(name) = name_of(item) {
                    out.push(Entry {
                        name,
                        spec: item,
                        section: parent,
                    });
                }
            }
        }
    } else if let Some(map) = v.as_object() {
        for (label, value) in map {
            if !value.is_array() && !value.is_object() {
                continue;
            }
            if let Some(s) = section(label) {
                entries(value, Some(parent.combine(s)), out, depth + 1);
            } else if context.is_none()
                && matches!(
                    key(label).as_str(),
                    "data" | "result" | "capabilities" | "manifest" | "response" | "payload"
                )
            {
                entries(value, None, out, depth + 1);
            } else if context.is_some() && value.is_object() {
                out.push(Entry {
                    name: label,
                    spec: value,
                    section: parent,
                });
            }
        }
    }
}

impl Group {
    fn combine(self, other: Self) -> Self {
        match (self, other) {
            (Group::Action, _) | (_, Group::Action) => Group::Action,
            (Group::Query, _) | (_, Group::Query) => Group::Query,
            _ => Group::Unspecified,
        }
    }
}

// Negative and contradictory evidence always overrides a query section.
fn classify(spec: &Value) -> Group {
    let mut access = Group::Unspecified;
    if [
        "annotations",
        "metadata",
        "flags",
        "Annotations",
        "Metadata",
        "Flags",
    ]
    .iter()
    .any(|k| spec.get(k).is_some_and(|v| !v.is_object() && !v.is_null()))
    {
        return Group::Action;
    }
    for v in [
        spec,
        &spec["annotations"],
        &spec["metadata"],
        &spec["flags"],
        &spec["permissions"],
        &spec["Annotations"],
        &spec["Metadata"],
        &spec["Flags"],
        &spec["Permissions"],
    ] {
        let Some(fields) = v.as_object() else {
            continue;
        };
        for (k, value) in fields {
            let k = key(k);
            match k.as_str() {
                "readonly" | "isreadonly" | "readonlyhint" | "isquery" | "queryonly" | "isread" => {
                    if value != true {
                        return Group::Action;
                    }
                    access = Group::Query;
                }
                "write"
                | "writable"
                | "writes"
                | "writeonly"
                | "writecommand"
                | "iswritecommand"
                | "iswrite"
                | "iswritable"
                | "canwrite"
                | "requireswrite"
                | "writeaccess"
                | "isaction"
                | "isactioncommand"
                | "actioncommand"
                | "action"
                | "mutating"
                | "ismutating"
                | "ismutation"
                | "isdestructive"
                | "modifies"
                | "executesaction"
                | "mutates"
                | "mutation"
                | "mutatesstate"
                | "mutatesgamestate"
                | "changesstate"
                | "changesgamestate"
                | "modifiesstate"
                | "statechange"
                | "statechanging"
                | "destructive"
                | "destructivehint"
                | "sideeffects"
                | "sideeffect"
                | "hassideeffect"
                | "hassideeffects"
                | "requiresconfirmation"
                | "requiresconfirm"
                | "requiresapproval" => {
                    if value != false {
                        return Group::Action;
                    }
                }
                "permissions" if value.is_object() => {}
                "permissions" | "permission" | "access" | "accessmode" => {
                    let values = value
                        .as_array()
                        .map(Vec::as_slice)
                        .unwrap_or_else(|| std::slice::from_ref(value));
                    if values.is_empty()
                        || !values.iter().all(|v| {
                            matches!(
                                key(v.as_str().unwrap_or_default()).as_str(),
                                "query" | "read" | "readonly" | "readquery" | "조회" | "조회전용"
                            )
                        })
                    {
                        return Group::Action;
                    }
                    access = Group::Query;
                }
                "kind" | "type" | "mode" | "commandtype" | "commandkind" | "commandmode"
                | "operationtype" | "effect" | "category" | "operation" => {
                    let Some(text) = value.as_str() else {
                        return Group::Action;
                    };
                    let normalized = key(text);
                    match normalized.as_str() {
                        "query" | "read" | "readonly" | "readquery" | "조회" | "조회전용" => {
                            access = Group::Query
                        }
                        _ if [
                            "action",
                            "execute",
                            "write",
                            "mutat",
                            "destruct",
                            "modify",
                            "change",
                            "실행",
                            "변경",
                            "동작",
                            "sideeffect",
                            "update",
                            "delete",
                            "insert",
                        ]
                        .iter()
                        .any(|s| normalized.contains(s)) =>
                        {
                            return Group::Action
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
    access
}

fn optional(v: &Value) -> bool {
    (v["required"] == false || v["optional"] == true || v["isRequired"] == false)
        && v.get("required").is_none_or(|value| value == false)
        && v.get("isRequired").is_none_or(|value| value == false)
        && v.get("optional").is_none_or(|value| value == true)
}

fn inputs_optional(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.iter().all(optional),
        Value::Object(m)
            if m.contains_key("properties")
                || m.contains_key("type")
                || m.contains_key("required") =>
        {
            m.get("type").is_none_or(|t| t == "object")
                && m.get("required")
                    .is_none_or(|r| r.as_array().is_some_and(Vec::is_empty))
                && ![
                    "oneOf",
                    "anyOf",
                    "allOf",
                    "$ref",
                    "if",
                    "not",
                    "const",
                    "enum",
                    "dependentRequired",
                    "patternProperties",
                ]
                .iter()
                .any(|k| m.contains_key(*k))
                && m.get("minProperties").is_none_or(|n| n == 0)
                && m.get("properties").is_none_or(|p| {
                    p.as_object()
                        .is_some_and(|props| props.values().all(|prop| prop["required"] != true))
                })
        }
        Value::Object(m) => m.values().all(optional),
        Value::Null => true,
        _ => false,
    }
}

fn accepts_no_args(spec: &Value) -> bool {
    spec.as_object().is_none_or(|fields| {
        fields.iter().all(|(k, v)| match key(k).as_str() {
            "required" | "requiredparams" | "requiredargs" | "requiredarguments"
            | "requiredparameters" => v == false || v.as_array().is_some_and(Vec::is_empty),
            "inputschema" | "params" | "parameters" | "args" | "arguments" | "input" | "inputs"
            | "options" | "paramschema" | "paramsschema" | "parameterschema" | "argsschema"
            | "argumentschema" => inputs_optional(v),
            "requiresargs" | "requiresarguments" | "requiresparameters" => v == false,
            _ => true,
        })
    })
}

// A second, independent allowlist limits the bundle to requested data. Only
// passive nouns and query forms are accepted; no shell parsing or switches.
fn topic(name: &str) -> Option<&'static str> {
    if name.is_empty()
        || name.len() > 128
        || !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return None;
    }
    let id = key(name);
    let mut subject = id.as_str();
    let mut verb = false;
    for word in [
        "get", "list", "query", "read", "show", "fetch", "inspect", "lookup",
    ] {
        if let Some(rest) = subject.strip_prefix(word) {
            subject = rest;
            verb = true;
            break;
        }
    }
    for word in [
        "list", "query", "read", "get", "info", "details", "overview", "summary", "data",
        "contents",
    ] {
        if let Some(rest) = subject.strip_suffix(word) {
            if !rest.is_empty() {
                subject = rest;
                verb = true;
                break;
            }
        }
    }
    if verb {
        subject = subject.strip_prefix("all").unwrap_or(subject);
    }
    let inventory = matches!(
        subject,
        "inventory"
            | "inventories"
            | "inventoryitems"
            | "inventoryitem"
            | "inventorygetitems"
            | "inventorymaterials"
            | "bag"
            | "bagitems"
            | "bagitem"
            | "baggetitems"
            | "bagmaterials"
            | "backpack"
            | "backpackitems"
            | "characterinventory"
            | "characterbag"
            | "items"
            | "materials"
            | "ownedmaterials"
            | "owneditems"
            | "iteminventory"
            | "materialinventory"
            | "inventorybag"
            | "inventoryandstorage"
    );
    if inventory {
        return Some("가방·재고");
    }
    for (kind, title) in [
        ("personal", "개인보관함"),
        ("private", "개인보관함"),
        ("character", "개인보관함"),
        ("shared", "공용보관함"),
        ("account", "공용보관함"),
        ("common", "공용보관함"),
        ("public", "공용보관함"),
        ("", "보관함"),
    ] {
        for noun in [
            "storage",
            "warehouse",
            "bank",
            "stash",
            "vault",
            "locker",
            "storehouse",
            "chest",
        ] {
            let matches = |s: &str| {
                matches!(
                    s,
                    "" | "items" | "item" | "getitems" | "materials" | "inventory"
                )
            };
            if subject
                .strip_prefix(kind)
                .and_then(|s| s.strip_prefix(noun))
                .is_some_and(matches)
                || subject
                    .strip_prefix(noun)
                    .and_then(|s| s.strip_prefix(kind))
                    .is_some_and(matches)
            {
                return Some(title);
            }
        }
    }
    Some(match subject {
        "character"
        | "characters"
        | "characterstatus"
        | "characterprofile"
        | "characterstats"
        | "characterbasic"
        | "mycharacter"
        | "currentcharacter"
        | "charactergold"
        | "player"
        | "playerstatus"
        | "profile"
        | "gold"
        | "wallet"
        | "money"
        | "balance"
        | "balances"
        | "currency"
        | "currencies"
        | "charactercurrency"
        | "charactercurrencies"
        | "currencybalance"
        | "funds"
        | "resources" => "캐릭터·재화",
        "recipe"
        | "recipes"
        | "craftrecipe"
        | "craftrecipes"
        | "craftingrecipes"
        | "processingrecipes"
        | "processrecipes"
        | "productionrecipes"
        | "craftingrecipe"
        | "processingrecipe"
        | "processrecipe"
        | "liferecipes"
        | "lifeskillrecipes"
        | "productionrecipe"
        | "manufacturingrecipe"
        | "manufacturingrecipes" => "가공·레시피",
        "processingstatus" | "processingqueue" | "processingjobs" | "processingprogress"
        | "processstatus" | "processqueue" | "processjobs" | "processprogress" | "craftstatus"
        | "craftqueue" | "craftingprogress" | "craftingstatus" | "craftingqueue"
        | "craftingjobs" | "productionstatus" | "productionqueue" | "facilities" => {
            "가공 진행 현황"
        }
        "processing" | "crafting" | "production" if verb => "가공 진행 현황",
        "barter" | "barters" | "barteroffers" | "barteritems" | "bartershops" | "bartershop"
        | "bartertrades" | "exchange" | "exchanges" | "exchangeoffers" | "exchangeitems"
        | "tradeoffers" | "barterlimits" | "barteritem" | "itemexchange" | "itemexchanges"
            if verb || subject.ends_with('s') =>
        {
            "물물교환"
        }
        "shop" | "shops" | "shopitems" | "shopoffers" | "shopgoods" | "goldshop" | "goldshops"
        | "goldshopitems" | "goldshopoffers" | "npcshop" | "npcshops" | "vendors" | "stores"
        | "storeitems" | "shopcatalog" | "shopprices" | "shopitem" | "goldshopitem"
        | "shopproducts" | "goldshopgoods" | "npcshopitems" => "상점",
        _ => return None,
    })
}

// The observed Windows manifest has no readOnly bit. An exact reviewed
// command, matching output fields AND a matching query declaration are
// required. Unknown get_* names and executable examples grant no access.
fn windows_topic(name: &str, spec: &Value) -> Option<&'static str> {
    let (topic, prefix, fields): (_, _, &[&str]) = match name {
        "get_items" => (
            "가방·개인·공용보관함",
            "List owned items",
            &[
                "DisplayName",
                "Count",
                "Location",
                "inventory",
                "account_storage",
                "character_storage",
            ],
        ),
        "get_inventory" => (
            "가방 무게",
            "Query current/max inventory weight",
            &["CurrentInventoryWeight", "MaxInventoryWeight"],
        ),
        "get_currencies" => (
            "재화",
            "Query my main currency balances",
            &["DisplayName", "Amount"],
        ),
        "get_my_info" => (
            "캐릭터",
            "Query my character",
            &["RealmName", "LivingSkills"],
        ),
        "get_gatherable_items" => (
            "채집 가능 목록",
            "List every gatherable item",
            &["DisplayName", "ToolOk"],
        ),
        "get_alterable_items" => (
            "가공 목록·부족 재료",
            "List altering recipes",
            &["DisplayName", "ProducedPerWork", "MissingIngredients"],
        ),
        "get_altering_works" => (
            "가공 진행 현황",
            "Query in-progress and completed altering works",
            &["works", "RemainingSeconds"],
        ),
        "get_craftable_items" => (
            "제작 레시피",
            "List crafting recipes",
            &["DisplayName", "ProducedPerCraft", "Ingredients"],
        ),
        _ => return None,
    };
    let example = spec["OutputExample"].as_str()?;
    (spec["Command"] == name
        && spec["Description"].as_str()?.starts_with(prefix)
        && fields.iter().all(|field| example.contains(field)))
    .then_some(topic)
}

impl Catalog {
    pub fn parse(raw: &Value) -> Self {
        let mut all = vec![];
        entries(raw, None, &mut all, 0);
        let mut seen = HashSet::new();
        let mut duplicates = HashSet::new();
        for item in &all {
            let normalized = key(item.name);
            if !seen.insert(normalized.clone()) {
                duplicates.insert(normalized);
            }
        }
        let mut reads = vec![];
        let mut skipped = vec![];
        let mut market = BTreeMap::new();
        for entry in all {
            let name = entry.name;
            let official = entry.spec.get("Command").is_some();
            let access = entry.section.combine(classify(entry.spec));
            let topic = if official {
                windows_topic(name, entry.spec)
            } else {
                topic(name)
            };
            let skip = if duplicates.contains(&key(name))
                || ["Command", "name", "command", "commandName", "command_name"]
                    .iter()
                    .any(|k| entry.spec.get(k).is_some_and(|v| v != name))
            {
                Some("명령 이름이 중복되거나 서로 다릅니다.")
            } else if access == Group::Action || (!official && access != Group::Query) {
                Some("조회 전용임을 확인하지 못했거나 변경 권한이 있습니다.")
            } else if official && super::market::is_reviewed(name, entry.spec) {
                let revision = Sha256::digest(entry.spec.to_string());
                market.insert(name.to_owned(), format!("{revision:x}"));
                Some("거래소 화면에서 품목을 지정해 조회할 수 있습니다.")
            } else if !accepts_no_args(entry.spec) {
                Some("필수 인수가 있거나 인수 명세를 확인할 수 없습니다.")
            } else if let Some(topic) = topic {
                let id = format!(
                    "{:x}",
                    Sha256::digest(serde_json::to_vec(&(name, entry.spec)).unwrap())
                );
                reads.push(Read {
                    id,
                    name: name.to_owned(),
                    topic,
                    official,
                });
                None
            } else {
                Some("허용 목록에 없거나 조회 전용 명세를 확인할 수 없습니다.")
            };
            if let Some(reason) = skip {
                skipped.push(json!({"name":name,"reason":reason}));
            }
        }
        reads.sort_by(|a, b| a.name.cmp(&b.name));
        let mut hash = Sha256::new();
        for item in &reads {
            hash.update(item.id.as_bytes());
        }
        Self {
            revision: format!("{:x}", hash.finalize()),
            reads,
            skipped,
            market,
        }
    }

    pub fn market_revision(&self, name: &str) -> Option<&str> {
        self.market.get(name).map(String::as_str)
    }

    pub fn supports(&self, name: &str) -> bool {
        self.reads.iter().any(|r| r.official && r.name == name)
    }

    pub fn windows_selection(&self, names: &[&str]) -> Selection {
        Selection {
            revision: self.revision.clone(),
            ids: self
                .reads
                .iter()
                .filter(|r| r.official && names.contains(&r.name.as_str()))
                .map(|r| r.id.clone())
                .collect(),
        }
    }

    pub fn overview(&self) -> Value {
        let mut groups = BTreeMap::<&str, Vec<Value>>::new();
        for read in &self.reads {
            groups
                .entry(read.topic)
                .or_default()
                .push(json!({"id":read.id,"name":read.name}));
        }
        let groups: Vec<_> = groups
            .into_iter()
            .map(|(label, commands)| json!({"label":label,"commands":commands}))
            .collect();
        json!({"revision":self.revision,"groups":groups,"skipped_count":self.skipped.len()})
    }

    pub fn allows_inventory(&self, name: &str) -> bool {
        self.reads.iter().any(|r| {
            r.name == name
                && matches!(
                    r.topic,
                    "가방·재고" | "보관함" | "개인보관함" | "공용보관함"
                )
        })
    }

    pub fn select(&self, selection: &Selection) -> Result<Vec<String>, String> {
        let ids: HashSet<_> = selection.ids.iter().collect();
        let names: Vec<_> = self
            .reads
            .iter()
            .filter(|v| ids.contains(&v.id))
            .map(|v| v.name.clone())
            .collect();
        if selection.revision != self.revision
            || ids.len() != selection.ids.len()
            || ids.len() != names.len()
        {
            return Err(
                "지원 명령이 바뀌었거나 선택이 올바르지 않습니다. 다시 확인 후 선택하세요.".into(),
            );
        }
        Ok(names)
    }
}
