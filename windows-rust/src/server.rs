use crate::{cli::Engine, http, inventory};
use rusqlite::Connection;
use std::{
    env,
    fs::{self, File},
    io,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{net::TcpListener, sync::watch};

pub fn storage_dir(portable: bool) -> Result<PathBuf, String> {
    if portable {
        let exe = env::current_exe().map_err(|_| "실행 파일 경로를 확인할 수 없습니다.")?;
        return Ok(exe
            .parent()
            .ok_or("실행 파일 경로를 찾지 못했습니다.")?
            .join("data"));
    }
    #[cfg(windows)]
    let home = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let home = env::var_os("HOME").map(|s| PathBuf::from(s).join("Library/Application Support"));
    Ok(home
        .ok_or("로컬 데이터 폴더를 찾지 못했습니다. --portable 로 다시 시작해 주세요.")?
        .join("ErinNotebook"))
}

/// Keep the same socket from the availability check through Axum startup.
pub async fn listen(preferred: u16) -> io::Result<TcpListener> {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, preferred)).await {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied
            ) =>
        {
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await
        }
        result => result,
    }
}

pub struct Instance {
    _lock: File,
    folder: PathBuf,
}

impl Instance {
    pub fn acquire(folder: &Path) -> Result<Option<Self>, String> {
        let io_error =
            |e: io::Error| format!("저장 폴더에 쓸 수 없습니다. {} ({e})", folder.display());
        fs::create_dir_all(folder).map_err(io_error)?;
        let file = File::options()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(folder.join("server.lock"))
            .map_err(io_error)?;
        match file.try_lock() {
            Ok(()) => {
                let instance = Self {
                    _lock: file,
                    folder: folder.to_owned(),
                };
                // A previous crashed process may have left a stale address.
                let _ = fs::remove_file(folder.join("endpoint.txt"));
                Ok(Some(instance))
            }
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(io_error(e)),
        }
    }

    pub fn existing_url(folder: &Path) -> Option<String> {
        let address = fs::read_to_string(folder.join("endpoint.txt")).ok()?;
        let port = address
            .trim()
            .strip_prefix("http://127.0.0.1:")?
            .parse::<u16>()
            .ok()?;
        (port != 0).then(|| format!("http://127.0.0.1:{port}"))
    }

    fn publish(&self, address: &str) -> io::Result<()> {
        let tmp = self.folder.join("endpoint.tmp");
        fs::write(&tmp, address)?;
        fs::rename(tmp, self.folder.join("endpoint.txt"))
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.folder.join("endpoint.txt"));
    }
}

pub(crate) fn connect(path: &Path) -> Result<Connection, String> {
    let db = Connection::open(path).map_err(|e| format!("재고 DB를 열 수 없습니다. {e}"))?;
    db.busy_timeout(Duration::from_secs(10))
        .map_err(|e| e.to_string())?;
    db.pragma_update(None, "foreign_keys", true)
        .map_err(|e| e.to_string())?;
    Ok(db)
}

/// Initialize only the active schemas on a private startup connection.
pub fn initialize_database(db: &Connection) -> Result<(), String> {
    inventory::initialize(db)?;
    crate::master::initialize(db)?;
    crate::cli::market::initialize(db)
}

pub async fn serve(
    listener: TcpListener,
    instance: Instance,
    ready: impl FnOnce(String),
) -> Result<(), String> {
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    if addr.ip() != Ipv4Addr::LOCALHOST {
        return Err("로컬 주소만 사용할 수 있습니다.".into());
    }
    let db_path = instance.folder.join("erin.sqlite3");
    {
        let db = connect(&db_path)?;
        initialize_database(&db)?;
    }
    let (stop, mut stopping) = watch::channel(false);
    let cli = Arc::new(Engine::new());
    let app = http::router_with_cli(db_path, addr.port(), stop, cli.clone());
    let url = format!("http://{addr}");
    instance
        .publish(&url)
        .map_err(|e| format!("로컬 주소를 저장할 수 없습니다. {e}"))?;
    ready(url);
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            tokio::select! {
                // Dropping the monitor also stops an in-flight status probe.
                _=cli.monitor()=>{},
                _=stopping.changed()=>{},
                _=async {
                    // The GUI release may have no console for Ctrl+C.
                    if tokio::signal::ctrl_c().await.is_err() {
                        std::future::pending::<()>().await
                    }
                }=>{},
            }
        })
        .await
        .map_err(|e| e.to_string())?;
    drop(instance);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_server_per_folder_and_cleanup_between_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("재고 테스트");
        let instance = Instance::acquire(&folder).unwrap().unwrap();
        let base = "http://127.0.0.1:53123";
        instance.publish(base).unwrap();
        assert!(Instance::acquire(&folder).unwrap().is_none());
        assert_eq!(Instance::existing_url(&folder).as_deref(), Some(base));
        drop(instance);
        assert!(!folder.join("endpoint.txt").exists());
        fs::write(folder.join("endpoint.txt"), base).unwrap();
        let _next = Instance::acquire(&folder).unwrap().unwrap();
        assert!(Instance::existing_url(&folder).is_none());
    }

    #[test]
    fn existing_server_must_be_a_loopback_address_with_a_port() {
        let dir = tempfile::tempdir().unwrap();
        for bad in [
            "http://example.invalid:8000",
            "http://127.0.0.1:8000/api/sync",
            "http://127.0.0.1:65536",
            "http://127.0.0.1:0",
        ] {
            fs::write(dir.path().join("endpoint.txt"), bad).unwrap();
            assert!(Instance::existing_url(dir.path()).is_none());
        }
    }
}
