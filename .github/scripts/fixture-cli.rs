//! Tiny CI-only test double. No game files, network or child processes.
use std::{
    env,
    fs::OpenOptions,
    io::{self, Write},
    process::ExitCode,
};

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
            r#"{"commands":[{"name":"status"},{"name":"capabilities"}]}"#
        }
        _ => {
            log.write_all(b"unexpected\n")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    println!("{reply}");
    Ok(ExitCode::SUCCESS)
}
