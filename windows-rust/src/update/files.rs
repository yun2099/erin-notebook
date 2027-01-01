//! Same-directory replacement. Reserve the staging and receipt names exclusively;
//! keep a verified recovery copy until the new server actually starts.
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

fn suffix(path: &Path, ext: &str) -> PathBuf {
    let mut s = OsString::from(path);
    s.push(ext);
    s.into()
}
fn hash(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut sha = Sha256::new();
    io::copy(&mut file, &mut sha)?;
    Ok(format!("{:x}", sha.finalize()))
}
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    let written = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if written.is_err() {
        let _ = fs::remove_file(path);
    }
    written
}
#[cfg(windows)]
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (src, dest) = (wide(from), wide(to));
    // Use the same volume, without REPLACE_EXISTING or reboot-time changes.
    // Both NUL-terminated paths remain alive for this synchronous call.
    if unsafe { MoveFileExW(src.as_ptr(), dest.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
#[cfg(not(windows))]
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if to.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)
}

fn receipt(old_hash: &str, new_hash: &str) -> String {
    format!("erin-notebook-v1\n{old_hash}\n{new_hash}\n")
}
pub fn cleanup(exe: &Path) {
    let old = suffix(exe, ".old");
    let marker = suffix(exe, ".old.sha256");
    let Ok(info) = marker.symlink_metadata() else {
        return;
    };
    if !info.is_file() || info.len() > 180 {
        return;
    }
    let Ok(record) = fs::read_to_string(&marker) else {
        return;
    };
    if !old.symlink_metadata().is_ok_and(|info| info.is_file()) {
        return;
    }
    let (Ok(a), Ok(b)) = (hash(&old), hash(exe)) else {
        return;
    };
    if record != receipt(&a, &b) {
        return;
    }
    // The previous process can still be unwinding the event loop.
    for _ in 0..30 {
        if fs::remove_file(&old).is_ok() {
            let _ = fs::remove_file(marker);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

fn replace(
    exe: &Path,
    bytes: &[u8],
    expected: &str,
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), String> {
    const ACCESS:&str="실행 파일 옆에 쓰거나 파일 이름을 바꿀 수 없습니다. 폴더 권한과 기존 .old 파일을 확인하세요.";
    const RESTORE: &str = "자동 복원에 실패했습니다. .old 백업을 보존하고 수동으로 업데이트하세요.";
    const FAILED: &str = "새 실행 파일을 시작할 수 없어 원래 파일로 복원했습니다.";
    let old = suffix(exe, ".old");
    let marker = suffix(exe, ".old.sha256");
    let stage = suffix(exe, &format!(".{}.new", std::process::id()));
    if old.try_exists().unwrap_or(true)
        || marker.try_exists().unwrap_or(true)
        || !exe.symlink_metadata().is_ok_and(|m| m.is_file())
    {
        return Err(ACCESS.into());
    }
    let original = hash(exe).map_err(|_| ACCESS)?;
    write_new(&stage, bytes).map_err(|_| ACCESS)?;
    let result = (|| -> Result<(), String> {
        if hash(&stage).as_deref().ok() != Some(expected) {
            return Err("저장된 파일의 SHA-256이 일치하지 않습니다.".into());
        }
        write_new(&marker, receipt(&original, expected).as_bytes()).map_err(|_| ACCESS)?;
        if move_file(exe, &old).is_err() {
            let _ = fs::remove_file(&marker);
            return Err(ACCESS.into());
        }
        if move_file(&stage, exe).is_err() {
            move_file(&old, exe).map_err(|_| RESTORE)?;
            let _ = fs::remove_file(&marker);
            return Err(ACCESS.into());
        }
        if hash(exe).as_deref().ok() != Some(expected) || launch(exe).is_err() {
            move_file(exe, &stage).map_err(|_| RESTORE)?;
            move_file(&old, exe).map_err(|_| RESTORE)?;
            let _ = fs::remove_file(&marker);
            return Err(FAILED.into());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(stage);
    }
    result
}

#[cfg(windows)]
pub fn install(exe: &Path, bytes: &[u8], expected: &str, args: &[String]) -> Result<(), String> {
    replace(exe, bytes, expected, |new| {
        let mut proc = std::process::Command::new(new)
            .args(args)
            .arg("--after-update")
            .spawn()?;
        // The new process waits for the server lock. Detect immediate failures
        // (e.g. missing runtime, loader errors) before relinquishing the old app.
        std::thread::sleep(std::time::Duration::from_millis(450));
        if proc.try_wait()?.is_some() {
            return Err(io::Error::other("startup failed"));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verify_swap_rollback_and_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("에린 수첩.exe");
        let old = suffix(&exe, ".old");
        fs::write(&exe, b"v1").unwrap();
        let digest = format!("{:x}", Sha256::digest(b"v2"));
        assert!(replace(&exe, b"v3", &digest, |_| panic!()).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"v1");
        assert!(replace(&exe, b"v2", &digest, |_| Err(
            io::ErrorKind::PermissionDenied.into()
        ))
        .is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"v1");
        assert!(!old.exists());
        replace(&exe, b"v2", &digest, |p| {
            assert_eq!(fs::read(p)?, b"v2");
            assert_eq!(fs::read(&old)?, b"v1");
            Ok(())
        })
        .unwrap();
        cleanup(&exe);
        assert!(!old.exists());
        assert_eq!(fs::read(&exe).unwrap(), b"v2");
        fs::write(&old, b"user file").unwrap();
        cleanup(&exe);
        assert!(replace(&exe, b"v2", &digest, |_| panic!()).is_err());
        assert_eq!(fs::read(old).unwrap(), b"user file");
    }
}
