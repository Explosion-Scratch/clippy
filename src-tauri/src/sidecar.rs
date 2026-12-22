//! Runs `get_clipboard`: the watcher as a launch agent, the API as a child.

use crate::api;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};
use tokio::process::Command;
use tokio::sync::Notify;

const FIRST_RETRY: Duration = Duration::from_millis(500);
const LAST_RETRY: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct ApiProcess {
    restart: Notify,
}

/// The command line tool, which is bundled next to the app's executable.
pub fn tool_path() -> Result<PathBuf, String> {
    let tool = std::env::current_exe()
        .map_err(|e| format!("Failed to locate the app: {e}"))?
        .with_file_name("get_clipboard");
    if tool.exists() {
        Ok(tool)
    } else {
        Err(format!("{} does not exist", tool.display()))
    }
}

pub fn start_api(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let restart = &app.state::<ApiProcess>().restart;
        let mut delay = FIRST_RETRY;
        loop {
            let started = Instant::now();
            match run_api(restart).await {
                Ok(()) => eprintln!("The API stopped"),
                Err(e) => eprintln!("Failed to run the API: {e}"),
            }
            if started.elapsed() > LAST_RETRY {
                delay = FIRST_RETRY;
            }
            tokio::select! {
                () = tokio::time::sleep(delay) => delay = (delay * 2).min(LAST_RETRY),
                () = restart.notified() => delay = FIRST_RETRY,
            }
        }
    });
}

/// Runs until the process ends or a restart is requested.
async fn run_api(restart: &Notify) -> Result<(), String> {
    let port = api::API_PORT.to_string();
    let mut child = Command::new(tool_path()?)
        .args(["api", "--port", &port, "--exit-with-parent"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    // The API exits when this closes, so it never outlives the app. It has to
    // be taken because `wait` closes it otherwise.
    let _stdin = child.stdin.take();
    tokio::select! {
        status = child.wait() => status.map(drop).map_err(|e| e.to_string()),
        () = restart.notified() => child
            .kill()
            .await
            .map_err(|e| format!("Failed to stop the API: {e}")),
    }
}

#[tauri::command]
pub fn restart_api(process: State<'_, ApiProcess>) -> Result<(), String> {
    process.restart.notify_one();
    Ok(())
}

/// Install and start the launch agent that records the clipboard.
pub async fn start_watcher() {
    for action in ["install", "start"] {
        if let Err(e) = run_service_command(action).await {
            eprintln!("Failed to {action} the clipboard watcher: {e}");
        }
    }
}

async fn run_service_command(action: &str) -> Result<(), String> {
    let output = Command::new(tool_path()?)
        .args(["service", action])
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}
