#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use erin_notebook::{serve, storage_dir, Instance};
use std::{env, time::Duration};
use tokio::net::TcpListener;

#[cfg(windows)]
fn report(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let text: Vec<u16> = message.encode_utf16().chain([0]).collect();
    let title: Vec<u16> = "에린 수첩".encode_utf16().chain([0]).collect();
    // Both buffers live through the synchronous Windows call and are NUL-terminated.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
fn report(message: &str) {
    eprintln!("{message}");
}

fn open_page(address: String) {
    println!("{address}");
    if open::that_detached(&address).is_err() {
        report(&format!(
            "기본 브라우저를 열 수 없습니다. 주소창에 {address} 를 입력해 주세요."
        ));
    }
}

async fn run() -> Result<(), String> {
    let mut portable = false;
    let mut browser = true;
    let mut updating = false;
    for option in env::args().skip(1) {
        match option.as_str() {
            "--portable" => portable = true,
            "--no-browser" => browser = false,
            "--after-update" => updating = true,
            _ => return Err("실행 옵션은 --portable 또는 --no-browser 입니다.".into()),
        }
    }
    let folder = storage_dir(portable)?;
    let mut instance = Instance::acquire(&folder)?;
    if updating {
        // The parent first waits for the OS to accept the new process, then
        // drains its HTTP requests and releases the same storage lock.
        for _ in 0..600 {
            if instance.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            instance = Instance::acquire(&folder)?;
        }
    }
    let Some(instance) = instance else {
        // A second launch of the same profile reopens its existing server.
        for _ in 0..30 {
            if let Some(url) = Instance::existing_url(&folder) {
                if browser {
                    open_page(url);
                } else {
                    println!("{url}");
                }
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        return Err("다른 에린 수첩이 시작 중입니다. 잠시 후 다시 실행하세요.".into());
    };
    let listener: TcpListener = erin_notebook::listen(8000)
        .await
        .map_err(|e| format!("로컬 서버를 열 수 없습니다. {e}"))?;
    serve(listener, instance, move |address| {
        // Keep the backup if DB initialization or server startup fails.
        tokio::task::spawn_blocking(erin_notebook::cleanup_backup);
        if browser {
            open_page(address);
        } else {
            println!("{address}");
        }
    })
    .await
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            report(&e);
            std::process::ExitCode::FAILURE
        }
    }
}
