//! Process boundary for the official CLI. The caller serializes requests because
//! the CLI's optional response file is shared across all commands.

#[cfg(test)]
mod tests;

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::{
    borrow::Cow,
    env,
    ffi::OsStr,
    fs::{self, File, Metadata},
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};
use tokio::{io::AsyncReadExt, time::timeout};

const EXE: &str = "MabinogiMobile_CLI.exe";
const LIMIT: u64 = 32 * 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(12);
const BOM: &[u8] = b"\xef\xbb\xbf";

pub(super) struct Reply {
    pub code: i32,
    pub json: Option<Value>,
}

fn from_path(path: &OsStr) -> Option<PathBuf> {
    env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(EXE))
        .find(|file| file.is_file())
}

pub(super) fn discover() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let installed = Path::new(r"C:\Nexon\MabinogiMobile").join(EXE);
        if installed.is_file() {
            return Some(installed);
        }
    }
    from_path(&env::var_os("PATH")?)
}

fn argument(s: &str) -> Cow<'_, str> {
    if s.is_ascii() {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(format!("base64:{}", STANDARD.encode(s.as_bytes())))
    }
}

fn parse(bytes: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(bytes.strip_prefix(BOM).unwrap_or(bytes)).ok()?;
    serde_json::from_str(text).ok()
}

fn response_path() -> Option<PathBuf> {
    let base = PathBuf::from(env::var_os("LOCALAPPDATA")?);
    base.is_absolute()
        .then(|| base.join("MabinogiMobileCLI").join("last-response.json"))
}

#[derive(PartialEq)]
struct Stamp {
    modified: SystemTime,
    len: u64,
}

impl Stamp {
    fn new(meta: Metadata) -> Option<Self> {
        if !meta.is_file() {
            return None;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return None;
            }
        }
        Some(Self {
            modified: meta.modified().ok()?,
            len: meta.len(),
        })
    }
}

struct Fallback {
    path: PathBuf,
    previous: Option<Stamp>,
}

impl Fallback {
    // An inaccessible previous file is not proof that there was no old result.
    fn capture(path: PathBuf) -> Option<Self> {
        let previous = match fs::symlink_metadata(&path) {
            Ok(metadata) => Some(Stamp::new(metadata)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(_) => return None,
        };
        Some(Self { path, previous })
    }

    fn read(self, started: SystemTime, ended: SystemTime) -> Option<Value> {
        let stamp = Stamp::new(fs::symlink_metadata(&self.path).ok()?)?;
        if !(1..=LIMIT).contains(&stamp.len)
            || stamp.modified < started
            || stamp.modified > ended
            || self
                .previous
                .is_some_and(|old| stamp.modified <= old.modified)
        {
            return None;
        }
        let mut file = File::open(&self.path).ok()?;
        if Stamp::new(file.metadata().ok()?)? != stamp {
            return None;
        }
        let mut bytes = Vec::with_capacity(stamp.len as usize);
        Read::by_ref(&mut file)
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 != stamp.len
            || Stamp::new(file.metadata().ok()?)? != stamp
            || Stamp::new(fs::symlink_metadata(&self.path).ok()?)? != stamp
        {
            return None;
        }
        parse(&bytes)
    }
}

pub(super) async fn invoke(exe: &Path, args: &[String]) -> Result<Reply, String> {
    run(exe, args, response_path(), DEADLINE).await
}

async fn run(
    exe: &Path,
    args: &[String],
    path: Option<PathBuf>,
    deadline: Duration,
) -> Result<Reply, String> {
    if !exe.is_absolute() || exe.file_name() != Some(OsStr::new(EXE)) {
        return Err("공식 CLI 실행 파일을 확인하세요.".into());
    }
    let mut command = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    for arg in args {
        command.arg(argument(arg).as_ref());
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let fallback = path.and_then(Fallback::capture);
    let started = SystemTime::now();
    let mut child = tokio::process::Command::from(command)
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "공식 CLI를 시작할 수 없습니다. 설치와 실행 권한을 확인하세요.")?;
    let mut out = child
        .stdout
        .take()
        .ok_or("공식 CLI 출력에 연결하지 못했습니다.")?;
    let mut bytes = Vec::new();
    let result = timeout(deadline, async {
        AsyncReadExt::take(&mut out, LIMIT + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| "공식 CLI 출력을 읽지 못했습니다.")?;
        if bytes.len() as u64 > LIMIT {
            return Err("공식 CLI 응답이 32 MiB를 초과했습니다.");
        }
        child
            .wait()
            .await
            .map_err(|_| "공식 CLI 종료 상태를 확인할 수 없습니다.")
    })
    .await
    .unwrap_or(Err("공식 CLI가 제한 시간 안에 응답하지 않았습니다."));
    let ended = SystemTime::now();
    let code = match result {
        Ok(status) => status.code().ok_or("공식 CLI가 비정상 종료되었습니다.")?,
        Err(message) => {
            let _ = child.kill().await;
            return Err(message.into());
        }
    };
    // Exit status has meaning even with no JSON (including exit codes 4 and 5).
    // Keep process output, paths and OS diagnostics out of user-facing errors.
    let json = tokio::task::spawn_blocking(move || {
        parse(&bytes).or_else(|| fallback?.read(started, ended))
    })
    .await
    .unwrap_or(None);
    Ok(Reply { code, json })
}
