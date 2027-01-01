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

fn main() -> io::Result<ExitCode> {
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(env::current_exe()?.with_file_name("calls.log"))?;
    let mut args = env::args().skip(1);
    let reply = match (args.next().as_deref(), args.next()) {
        (Some("status"), None) => {
            log.write_all(b"status\n")?;
            r#"{"connected":true,"status":"connected","state":"connected"}"#
        }
        (Some("capabilities"), None) => {
            log.write_all(b"capabilities\n")?;
            CAPABILITIES
        }
        (Some("get_inventory"), None) => {
            log.write_all(b"get_inventory\n")?;
            INVENTORY
        }
        (Some("get_shop"), None) => {
            log.write_all(b"get_shop\n")?;
            SHOP
        }
        _ => {
            log.write_all(b"unexpected\n")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    println!("{reply}");
    Ok(ExitCode::SUCCESS)
}
