//! Swap a running test executable, start the real binary, and check its portable
//! database. No HTTP handler, environment override or test key for unverified
//! downloads is compiled into the shipped binary.
#![cfg(windows)]

#[path = "../src/update/files.rs"]
mod files;

use erin_notebook::{inventory, Instance};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    net::TcpStream,
    path::Path,
    process::Command,
    thread,
    time::Duration,
};

#[test]
fn live_windows_swap() {
    let current = env::current_exe().unwrap();
    if current.file_name() == Some(std::ffi::OsStr::new("erin-notebook.exe"))
        && env::var_os("ERIN_SWAP_TEST_CHILD").is_some()
    {
        let dir = current.parent().unwrap();
        // This process plays the old server. The new app must wait for the
        // lock instead of treating the parent as an ordinary duplicate launch.
        let lock = Instance::acquire(&dir.join("data")).unwrap().unwrap();
        let bytes = fs::read(env!("CARGO_BIN_EXE_erin-notebook")).unwrap();
        let digest = format!("{:x}", Sha256::digest(&bytes));
        files::install(
            &current,
            &bytes,
            &digest,
            &["--portable".into(), "--no-browser".into()],
        )
        .unwrap();
        assert!(dir.join("erin-notebook.exe.old").exists());
        drop(lock);
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("에린 수첩");
    let data = dir.join("data");
    fs::create_dir_all(&data).unwrap();
    let db_path = data.join("erin.sqlite3");
    let payload = serde_json::from_str(include_str!("../../examples/sync.json")).unwrap();
    let before = {
        let mut db = rusqlite::Connection::open(&db_path).unwrap();
        inventory::initialize(&db).unwrap();
        inventory::sync(&mut db, &payload).unwrap();
        inventory::inventory(&db, 1, None).unwrap()
    };
    let copy = dir.join("erin-notebook.exe");
    fs::copy(current, &copy).unwrap();
    let status = Command::new(&copy)
        .args(["--exact", "live_windows_swap", "--nocapture"])
        .env("ERIN_SWAP_TEST_CHILD", "1")
        .env("PATH", &dir)
        .env("LOCALAPPDATA", &dir)
        .current_dir(&dir)
        .status()
        .unwrap();
    assert!(status.success());
    for _ in 0..200 {
        if data.join("endpoint.txt").is_file() && !dir.join("erin-notebook.exe.old").exists() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let url = Instance::existing_url(&data).expect("The new app did not publish its address");
    let addr = url.strip_prefix("http://").unwrap();
    let mut socket = TcpStream::connect(addr).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    write!(socket,"POST /api/shutdown HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}").unwrap();
    let mut reply = String::new();
    socket.read_to_string(&mut reply).unwrap();
    assert!(reply.starts_with("HTTP/1.1 200"));
    for _ in 0..100 {
        if !data.join("endpoint.txt").exists() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(!dir.join("erin-notebook.exe.old").exists());
    assert!(!dir.join("erin-notebook.exe.old.sha256").exists());
    assert!(!data.join("endpoint.txt").exists());
    assert_eq!(
        fs::read(&copy).unwrap(),
        fs::read(Path::new(env!("CARGO_BIN_EXE_erin-notebook"))).unwrap()
    );
    let db = rusqlite::Connection::open(&db_path).unwrap();
    assert_eq!(inventory::inventory(&db, 1, None).unwrap(), before);
}
