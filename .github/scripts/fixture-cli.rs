//! Tiny CI-only test double. No game files, network or child processes.
use std::{
    env,
    fs::OpenOptions,
    io::{self, Write},
    process::ExitCode,
};

const CAPABILITIES: &str = r#"{"commands":[
    {"name":"status"},
    {"name":"capabilities"},
    {"name":"get_inventory","readOnly":true,"inputSchema":{"type":"object"}},
    {"name":"get_shop","readOnly":true,"inputSchema":{"type":"object"}},
    {"name":"start_crafting","readOnly":false},
    {"name":"get_recipe","readOnly":true,"inputSchema":{"type":"object","required":["id"]}}
]}"#;

const INVENTORY: &str = r#"{"character":"가상 캐릭터","items":[
    {"name":"철광석","qty":27},
    {"name":"양털","qty":42},
    {"name":"붉은 통나무","qty":113,"details":{"grade":"고급","bound":false}}
]}"#;

const SHOP: &str = r#"{"shop":"가상 잡화점","offers":[{"name":"도토리","gold":70}]}"#;

// The Windows catalogue uses capitalized keys and examples encoded as strings.
// BodyExample is documentation only. Market reads require exactly one argument.
const WINDOWS_CAPABILITIES: &str = r#"{"commands":[
    {"Command":"status","Description":"Fixture status","OutputExample":"{}","BodyExample":"{}"},
    {"Command":"capabilities","Description":"Fixture catalogue","OutputExample":"{\"commands\":[]}","BodyExample":"{}"},
    {"Command":"get_items","Description":"List owned items in fixture storage",
     "OutputExample":"[{\"DisplayName\":\"예시\",\"Count\":1,\"Location\":\"inventory\"},{\"Location\":\"account_storage\"},{\"Location\":\"character_storage\"}]",
     "BodyExample":"{\"Location\":\"inventory\"}"},
    {"Command":"get_currencies","Description":"Query my main currency balances in a fixture",
     "OutputExample":"[{\"DisplayName\":\"골드\",\"Amount\":1}]","BodyExample":"{}"},
    {"Command":"get_alterable_items","Description":"List altering recipes in a fixture",
     "OutputExample":"{\"items\":[{\"DisplayName\":\"예시\",\"ProducedPerWork\":1,\"MissingIngredients\":[]}]}","BodyExample":"{}"},
    {"Command":"get_craftable_items","Description":"List crafting recipes in a fixture",
     "OutputExample":"{\"items\":[{\"DisplayName\":\"예시\",\"ProducedPerCraft\":1,\"Ingredients\":[]}]}","BodyExample":"{}"},
    {"Command":"get_altering_works","Description":"Query in-progress and completed altering works in a fixture",
     "OutputExample":"{\"completedCount\":0,\"works\":[{\"DisplayName\":\"예시\",\"FacilityName\":\"시설\",\"State\":\"InProgress\",\"IsCompleted\":false,\"RemainingSeconds\":8}]}","BodyExample":"{}"},
    {"Command":"get_my_info","Description":"Query my character in a fixture",
     "OutputExample":"{\"RealmName\":\"예시\",\"LivingSkills\":[]}","BodyExample":"{}"},
    {"Command":"get_inventory","Description":"Query current/max inventory weight in a fixture",
     "OutputExample":"{\"CurrentInventoryWeight\":100,\"CurrentInventoryWeightAsDecimal\":1,\"MaxInventoryWeight\":200,\"MaxInventoryWeightAsDecimal\":2}","BodyExample":"{}"},
    {"Command":"get_market_prices","Description":"Look up market entries and lowest unit prices in a fixture",
     "OutputExample":"{ Results: [{ Query, Matched, Rows: [{ DisplayName, InStock, MinUnitPrice }] }] }","BodyExample":"{\"names\":[\"예시\"]}"},
    {"Command":"get_market_price_detail","Description":"Look up the detailed price summary and price tiers in a fixture",
     "OutputExample":"{ DisplayName, MinAskUnitPrice, PriceTiers: [{ UnitPrice, Count }] }","BodyExample":"{\"displayName\":\"예시\"}"},
    {"Command":"complete_altering_work","Description":"Unsupported collection action","OutputExample":"{}","BodyExample":"{}"},
    {"Command":"execute_crafting","Description":"Unsupported action","OutputExample":"{}","BodyExample":"{\"amount\":1}"},
    {"Command":"get_unknown_items","Description":"List owned items in fixture storage",
     "OutputExample":"[{\"DisplayName\":\"예시\",\"Count\":1,\"Location\":\"inventory\"},{\"Location\":\"account_storage\"},{\"Location\":\"character_storage\"}]","BodyExample":"{}"}
]}"#;

const ITEMS: &str = r#"[
    {"DisplayName":"가상 원목","Location":"inventory","Count":11},
    {"DisplayName":"가상 원목","Location":"account_storage","Count":17},
    {"DisplayName":"가상 원목","Location":"inventory","Count":5},
    {"DisplayName":"가상 원목","Location":"character_storage","Count":23}
]"#;
const CURRENCIES: &str =
    r#"[{"DisplayName":"가상 토큰","Amount":12},{"DisplayName":"골드","Amount":76543}]"#;
const ALTER: &str = r#"{"items":[{"DisplayName":"가상 목재","Alterable":true,"ProducedPerWork":2,"MissingIngredients":[]}]}"#;
const CRAFT: &str = r#"{"craftingUnlocked":true,"items":[{
    "DisplayName":"가상 탁자","Craftable":true,"ProducedPerCraft":1,"SuccessRate":90,
    "Ingredients":[{"DisplayName":"가상 목재","Required":2,"Owned":3}]
}]}"#;
const WORKS: &str = r#"{"completedCount":1,"works":[
    {"DisplayName":"가상 목재","FacilityName":"가상 작업대","State":"InProgress","IsCompleted":false,"RemainingSeconds":83},
    {"DisplayName":"가상 유리","FacilityName":"가상 화로","State":"Completed","IsCompleted":true,"RemainingSeconds":0}
]}"#;
const INFO: &str = r#"{"Title":"가상 칭호","RealmName":"가상 서버","LivingSkills":[]}"#;
const WEIGHT: &str = r#"{"CurrentInventoryWeight":325,"CurrentInventoryWeightAsDecimal":3.25,
    "MaxInventoryWeight":6000,"MaxInventoryWeightAsDecimal":60}"#;
const LOGS: &str = r#"{"Results":[{"Query":"가상 원목","Matched":true,
    "Rows":[{"DisplayName":"가상 원목","InStock":true,"MinUnitPrice":12}]}]}"#;
const LOG_DETAIL: &str = r#"{"DisplayName":"가상 원목","MinAskUnitPrice":12,"MaxAskUnitPrice":15,
    "PriceTiers":[{"UnitPrice":12,"Count":2},{"UnitPrice":15,"Count":4}]}"#;

fn main() -> io::Result<ExitCode> {
    let windows = match env::var("ERIN_CI_FIXTURE").as_deref() {
        Ok("legacy") => false,
        Ok("windows") => true,
        _ => return Ok(ExitCode::FAILURE),
    };
    let log_name = if windows {
        "windows-calls.log"
    } else {
        "calls.log"
    };
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(env::current_exe()?.with_file_name(log_name))?;
    let mut args = env::args().skip(1);
    let name = args.next().unwrap_or_default();
    let body = args.next();
    if args.next().is_some() {
        log.write_all(b"unexpected\n")?;
        return Ok(ExitCode::FAILURE);
    }
    let reply = match (windows, name.as_str(), body.as_deref()) {
        (_, "status", None) => r#"{"connected":true,"status":"connected","state":"connected"}"#,
        (false, "capabilities", None) => CAPABILITIES,
        (false, "get_inventory", None) => INVENTORY,
        (false, "get_shop", None) => SHOP,
        (true, "capabilities", None) => WINDOWS_CAPABILITIES,
        (true, "get_items", None) => ITEMS,
        (true, "get_currencies", None) => CURRENCIES,
        (true, "get_alterable_items", None) => ALTER,
        (true, "get_craftable_items", None) => CRAFT,
        (true, "get_altering_works", None) => WORKS,
        (true, "get_my_info", None) => INFO,
        (true, "get_inventory", None) => WEIGHT,
        // Match precise UTF-8 Base64 JSON, not the descriptor's sample body.
        (
            true,
            "get_market_prices",
            Some(
                "base64:eyJuYW1lcyI6WyJcIuqwgOyDgSDsm5DrqqlcIiJdfQ=="
                | "base64:eyJuYW1lcyI6WyLqsIDsg4Eg7JuQ66qpIl19",
            ),
        ) => LOGS,
        (true, "get_market_prices", Some("base64:eyJuYW1lcyI6WyLsm5DrqqkiXX0=")) => {
            r#"{"Results":[{"Query":"원목","Matched":true,"Rows":[{"DisplayName":"가상 원목","InStock":true,"MinUnitPrice":12}]}]}"#
        }
        // Exact-match shortage requests for iron ore, or logs and iron ore.
        (true, "get_market_prices", Some("base64:eyJuYW1lcyI6WyJcIuyyoOq0keyEnVwiIl19")) => {
            r#"{"Results":[{"Query":"철광석","Matched":true,"Rows":[{"DisplayName":"철광석","InStock":false}]}]}"#
        }
        (
            true,
            "get_market_prices",
            Some(
                "base64:eyJuYW1lcyI6WyJcIuqwgOyDgSDsm5DrqqlcIiIsIlwi7LKg6rSR7ISdXCIiXX0="
                | "base64:eyJuYW1lcyI6WyJcIuyyoOq0keyEnVwiIiwiXCLqsIDsg4Eg7JuQ66qpXCIiXX0=",
            ),
        ) => {
            r#"{"Results":[{"Query":"가상 원목","Matched":true,"Rows":[{"DisplayName":"가상 원목","InStock":true,"MinUnitPrice":12}]},{"Query":"철광석","Matched":true,"Rows":[{"DisplayName":"철광석","InStock":false}]}]}"#
        }
        (
            true,
            "get_market_price_detail",
            Some("base64:eyJkaXNwbGF5TmFtZSI6IuqwgOyDgSDsm5DrqqkifQ=="),
        ) => LOG_DETAIL,
        _ => {
            log.write_all(b"unexpected\n")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    writeln!(log, "{name}")?;
    println!("{reply}");
    Ok(ExitCode::SUCCESS)
}
