//! Windows self-update. UI requests can only approve a version from our repository.
//! The updater never receives a path or URL from HTTP and never opens the database.
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tokio::sync::watch;

#[cfg(any(windows, test))]
mod files;
#[cfg(any(windows, test))]
mod release;

const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
pub struct Updater {
    installing: AtomicBool,
    #[cfg(windows)]
    status: tokio::sync::Mutex<Option<Value>>,
}

impl Updater {
    pub fn start() -> Arc<Self> {
        let service = Arc::new(Self::default());
        #[cfg(windows)]
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let background = Arc::clone(&service);
            rt.spawn(async move {
                background.check(false).await;
            });
        }
        service
    }
    pub fn busy(&self) -> bool {
        self.installing.load(Ordering::Acquire)
    }

    #[cfg(not(windows))]
    pub async fn check(&self, _force: bool) -> Value {
        json!({"current":CURRENT,"supported":false,"available":false})
    }
    #[cfg(windows)]
    pub async fn check(&self, force: bool) -> Value {
        let mut cache = self.status.lock().await;
        if !force {
            if let Some(v) = cache.as_ref() {
                return v.clone();
            }
        }
        let result = match release::latest().await {
            Ok(candidate) => json!({"current":CURRENT,"supported":true,"checked":true,
                "available":candidate.is_some(),"version":candidate.map(|v|v.tag)}),
            Err(_) => json!({"current":CURRENT,"supported":true,"checked":false,"available":false}),
        };
        *cache = Some(result.clone());
        result
    }

    #[cfg(not(windows))]
    pub async fn install(
        self: &Arc<Self>,
        _tag: String,
        _stop: watch::Sender<bool>,
    ) -> Result<(), String> {
        Err("Windows에서만 자동 업데이트할 수 있습니다.".into())
    }
    #[cfg(windows)]
    pub async fn install(
        self: &Arc<Self>,
        tag: String,
        stop: watch::Sender<bool>,
    ) -> Result<(), String> {
        // Check the prompt's version again before installing. A newer release
        // published between the two requests must be shown to the user first.
        if self.check(false).await["version"].as_str() != Some(tag.as_str()) {
            return Err("업데이트를 다시 확인하세요.".into());
        }
        if self.installing.swap(true, Ordering::AcqRel) {
            return Err("이미 업데이트를 진행하고 있습니다.".into());
        }
        // Dropping the browser request must not interrupt the swap or strand
        // the child waiting for the single-instance lock.
        let service = self.clone();
        tokio::spawn(async move {
            let result = install_version(&tag).await;
            if result.is_ok() {
                let _ = stop.send(true);
            } else {
                service.installing.store(false, Ordering::Release);
            }
            result
        })
        .await
        .map_err(|_| "업데이트 작업이 중단되었습니다.".to_string())?
    }
}

#[cfg(windows)]
async fn install_version(tag: &str) -> Result<(), String> {
    let candidate = release::latest()
        .await?
        .filter(|r| r.tag == tag)
        .ok_or("새 릴리스가 변경되었습니다. 업데이트를 다시 확인하세요.")?;
    let (bytes, digest) = candidate.download().await?;
    tokio::task::spawn_blocking(move || {
        let exe = std::env::current_exe().map_err(|_| "실행 파일 주소를 찾지 못했습니다.")?;
        let args = std::env::args()
            .skip(1)
            .filter(|s| matches!(s.as_str(), "--portable" | "--no-browser"))
            .collect::<Vec<_>>();
        files::install(&exe, &bytes, &digest, &args)
    })
    .await
    .map_err(|_| "실행 파일 교체를 마치지 못했습니다.".to_string())?
}

pub fn cleanup_backup() {
    #[cfg(windows)]
    if let Ok(exe) = std::env::current_exe() {
        files::cleanup(&exe);
    }
}
