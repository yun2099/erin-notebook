//! The game-specific command names have not been confirmed. A command can
//! opt in unambiguously by declaring our complete snapshot schema, no required
//! arguments and explicit read-only semantics. Never match translated labels,
//! guessed command names, descriptions or keywords.
use crate::inventory;
use serde_json::Value;

#[derive(Clone)]
pub(super) struct Plan {
    pub args: Vec<String>,
}

impl Plan {
    pub fn select(catalog: &Value) -> Option<Self> {
        let commands = catalog.get("commands")?.as_array()?;
        let mut eligible = commands.iter().filter(|command| {
            let input = &command["inputSchema"];
            let output = &command["outputSchema"];
            let properties = &output["properties"];
            let places = &properties["locations"]["properties"];
            command["readOnly"] == true
                && command["destructive"] != true
                && command["annotations"]["destructiveHint"] != true
                && command["annotations"]["readOnlyHint"] != false
                && input["type"] == "object"
                && input
                    .get("required")
                    .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty))
                && output["type"] == "object"
                && ["account", "server", "character"]
                    .iter()
                    .all(|key| properties[key]["type"] == "string")
                && properties["locations"]["type"] == "object"
                && ["bag", "personal", "shared"].iter().any(|key| {
                    let location = &places[key]["properties"];
                    location["complete"]["type"] == "boolean"
                        && location["items"]["type"] == "array"
                        && location["items"]["items"]["properties"]["name"]["type"] == "string"
                        && location["items"]["items"]["properties"]["qty"]["type"] == "integer"
                })
        });
        let name = eligible.next()?.get("name")?.as_str()?;
        if eligible.next().is_some()
            || commands.iter().filter(|v| v["name"] == name).count() != 1
            || name.is_empty()
            || name.len() > 160
            || !name.starts_with(|c: char| c.is_ascii_alphanumeric())
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            || matches!(name, "status" | "capabilities")
        {
            return None;
        }
        Some(Self {
            args: vec![name.to_owned()],
        })
    }

    pub fn normalize(&self, mut data: Value, at: &str) -> Result<Value, String> {
        let Some(places) = data.get("locations").and_then(Value::as_object) else {
            return Err("재고 위치가 포함된 응답이 필요합니다.".into());
        };
        if places.is_empty()
            || places
                .values()
                .any(|p| p["complete"] != true || !p["items"].is_array())
        {
            return Err("일부 재고의 조회가 끝나지 않아 저장하지 않았습니다.".into());
        }
        data["source"] = "cli".into();
        data["captured_at"] = at.into();
        // Each local button click requests a new independent observation.
        data.as_object_mut().unwrap().remove("request_id");
        inventory::validate(&data)?;
        Ok(data)
    }
}
