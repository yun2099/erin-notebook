//! No game process, user settings, or network are needed for these tests.
use super::*;
use serde_json::json;
use std::{fs, time::UNIX_EPOCH};

#[test]
fn discovery_only_uses_absolute_path_entries_with_the_exact_executable() {
    let dir = tempfile::tempdir().unwrap();
    let test_dir = dir.path().join("예시 폴더");
    fs::create_dir(&test_dir).unwrap();
    fs::write(test_dir.join("other.exe"), []).unwrap();
    let paths = env::join_paths([
        Path::new(""),
        Path::new("."),
        Path::new("relative"),
        &test_dir,
    ])
    .unwrap();
    assert!(from_path(&paths).is_none());
    fs::write(test_dir.join(EXE), []).unwrap();
    assert_eq!(from_path(&paths), Some(test_dir.join(EXE)));
}

#[test]
fn each_non_ascii_argument_is_encoded_independently() {
    for ascii in ["status", "--json", "a b", "base64:hello"] {
        assert_eq!(argument(ascii), ascii);
    }
    assert_eq!(argument("철광석"), "base64:7LKg6rSR7ISd");
    assert_eq!(argument("보유 재료"), "base64:67O07JygIOyerOujjA==");
    assert_eq!(argument("x=재고"), "base64:eD3snqzqs6A=");
}

#[test]
fn strict_utf8_json_with_optional_bom_and_trailing_newline() {
    assert_eq!(
        parse("\u{feff} {\"품목\":\"철\"}\r\n".as_bytes()),
        Some(json!({"품목":"철"}))
    );
    assert_eq!(parse(b"[1,2]"), Some(json!([1, 2])));
    for invalid in [
        b"".as_slice(),
        b"not JSON",
        b"{",
        b"{} {}",
        b"{} log",
        b"\"\xff\"",
        b"\xff\xfe{\x00}",
    ] {
        assert!(parse(invalid).is_none());
    }
}

#[test]
fn response_file_must_be_new_complete_and_bounded() {
    use std::io::Write;

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("last-response.json");
    let at = |n: u64| UNIX_EPOCH + Duration::from_secs(1_700_000_000 + n);
    let write = |when, data: &[u8]| {
        let mut f = File::create(&file).unwrap();
        f.write_all(data).unwrap();
        f.set_modified(at(when)).unwrap();
    };
    let before = || Fallback::capture(file.clone()).unwrap();
    let read = |f: Fallback| f.read(at(10), at(20));

    let absent = before();
    write(5, b"{\"count\":5}");
    assert!(read(absent).is_none()); // old result copied into place
    let old = before();
    write(12, b"{\"count\":7}");
    assert_eq!(read(old), Some(json!({"count":7})));
    assert!(read(before()).is_none()); // same mtime, even inside the time window
    let old = before();
    write(14, b"{\"count\":");
    assert!(read(old).is_none());
    let old = before();
    write(16, b"\"\xff\"");
    assert!(read(old).is_none());
    let old = before();
    write(17, b"\xef\xbb\xbf[]");
    assert_eq!(read(old), Some(json!([])));
    let old = before();
    {
        let f = File::create(&file).unwrap();
        f.set_len(LIMIT + 1).unwrap();
        f.set_modified(at(19)).unwrap();
    }
    assert!(read(old).is_none());
    let old = before();
    write(30, b"{}");
    assert!(read(old).is_none()); // a later process may already have written its own file
}

#[cfg(unix)]
#[test]
fn fallback_never_follows_a_response_file_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("last-response.json");
    let other = dir.path().join("unrelated.json");
    let absent = Fallback::capture(file.clone()).unwrap();
    fs::write(&other, b"{}").unwrap();
    std::os::unix::fs::symlink(&other, &file).unwrap();
    assert!(Fallback::capture(file).is_none());
    assert!(absent.read(UNIX_EPOCH, SystemTime::now()).is_none());
}

#[cfg(unix)]
fn fixture(dir: &Path, script: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let exe = dir.join(EXE);
    fs::write(&exe, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    exe
}

#[cfg(unix)]
#[tokio::test]
async fn fixture_keeps_exit_codes_and_prefers_stdout_over_changed_file() {
    let dir = tempfile::tempdir().unwrap();
    let fallback = dir.path().join("last-response.json");
    let exe = fixture(
        dir.path(),
        r#"
        printf 'private diagnostic' >&2
        printf '{"source":"file"}' > "${0%/*}/last-response.json"
        printf '{"argument":"%s"}' "$1"
        exit 4
    "#,
    );
    let result = run(
        &exe,
        &["보유 재료".into()],
        Some(fallback.clone()),
        DEADLINE,
    )
    .await
    .unwrap();
    assert_eq!(result.code, 4);
    assert_eq!(
        result.json,
        Some(json!({"argument":"base64:67O07JygIOyerOujjA=="}))
    );
    for code in [0, 4, 5] {
        let exe = fixture(
            dir.path(),
            &format!("printf 'private diagnostic' >&2; printf 'not json'; exit {code}"),
        );
        let result = run(&exe, &[], Some(fallback.clone()), DEADLINE)
            .await
            .unwrap();
        assert_eq!(result.code, code);
        assert!(result.json.is_none());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn fixture_fallback_is_used_only_for_a_fresh_file() {
    let dir = tempfile::tempdir().unwrap();
    let fallback = dir.path().join("last-response.json");
    let exe = fixture(
        dir.path(),
        r#"
        printf '{"count":4}' > "${0%/*}/last-response.json"
    "#,
    );
    let result = run(&exe, &[], Some(fallback.clone()), DEADLINE)
        .await
        .unwrap();
    assert_eq!(result.json, Some(json!({"count":4})));
    let exe = fixture(dir.path(), "exit 0");
    let result = run(&exe, &[], Some(fallback), DEADLINE).await.unwrap();
    assert_eq!(result.code, 0);
    assert!(result.json.is_none());
}

#[cfg(unix)]
#[tokio::test]
async fn timeout_and_spawn_errors_are_redacted() {
    let dir = tempfile::tempdir().unwrap();
    let unavailable = dir.path().join(EXE);
    let failed = run(&unavailable, &[], None, DEADLINE).await.err().unwrap();
    assert!(!failed.contains(&dir.path().display().to_string()));
    let exe = fixture(
        dir.path(),
        "printf 'private diagnostic' >&2; exec /bin/sleep 5",
    );
    let failure = run(&exe, &[], None, Duration::from_millis(75))
        .await
        .err()
        .unwrap();
    assert!(failure.contains("제한 시간"));
    assert!(!failure.contains("private"));
}
