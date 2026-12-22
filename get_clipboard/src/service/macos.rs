use super::ServiceStatus;
use crate::config::io::resolve_paths;
use crate::config::model::home_dir;
use anyhow::{Context, Result, bail, ensure};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const LABEL: &str = "com.tjs.get_clipboard";

/// Labels used by earlier versions. Their agents would run a second watcher.
const LEGACY_LABELS: [&str; 1] = ["com.clippy.get_clipboard"];

/// Install and start the agent. Nothing is restarted when the agent is
/// already running with the same configuration.
pub fn install_agent() -> Result<()> {
    remove_legacy_agents()?;
    let plist_path = agent_plist_path(LABEL)?;
    let content = build_plist()?;
    let is_current = fs::read_to_string(&plist_path).is_ok_and(|existing| existing == content);
    if is_current && is_loaded(LABEL) {
        // The binary may have been replaced by an update.
        let target = format!("gui/{}/{LABEL}", user_id()?);
        run_launchctl(&["kickstart", "-k", &target])?;
        println!("Launch agent {LABEL} is installed");
        return Ok(());
    }

    if let Some(dir) = plist_path.parent() {
        fs::create_dir_all(dir)?;
    }
    if is_loaded(LABEL) {
        let _ = run_launchctl(&["unload", &plist_path.to_string_lossy()]);
    }
    fs::write(&plist_path, content)
        .with_context(|| format!("Failed to write {}", plist_path.display()))?;
    run_launchctl(&["load", "-w", &plist_path.to_string_lossy()])?;
    println!("Installed launch agent {LABEL} at {}", plist_path.display());
    println!("Service logs: {}", log_file_path()?.display());
    Ok(())
}

fn remove_legacy_agents() -> Result<()> {
    for label in LEGACY_LABELS {
        let plist_path = agent_plist_path(label)?;
        if plist_path.exists() {
            let _ = run_launchctl(&["unload", "-w", &plist_path.to_string_lossy()]);
            fs::remove_file(&plist_path)
                .with_context(|| format!("Failed to remove {}", plist_path.display()))?;
        }
    }
    Ok(())
}

pub fn uninstall_agent() -> Result<()> {
    remove_legacy_agents()?;
    let plist_path = agent_plist_path(LABEL)?;
    if plist_path.exists() {
        let _ = run_launchctl(&["unload", "-w", &plist_path.to_string_lossy()]);
        fs::remove_file(&plist_path)
            .with_context(|| format!("Failed to remove {}", plist_path.display()))?;
        println!("Removed launch agent {}", plist_path.display());
    } else {
        println!("Launch agent not installed");
    }
    Ok(())
}

pub fn start_agent() -> Result<()> {
    let plist_path = installed_plist()?;
    if is_loaded(LABEL) {
        println!("Launch agent {LABEL} is already running");
        return Ok(());
    }
    println!("Starting launch agent {LABEL}");
    run_launchctl(&["load", "-w", &plist_path.to_string_lossy()])
}

pub fn stop_agent() -> Result<()> {
    let plist_path = installed_plist()?;
    println!("Stopping launch agent {LABEL}");
    run_launchctl(&["unload", &plist_path.to_string_lossy()])
}

pub fn service_status() -> Result<ServiceStatus> {
    let plist_path = agent_plist_path(LABEL)?;
    let installed = plist_path.exists();
    Ok(ServiceStatus {
        installed,
        running: installed && is_loaded(LABEL),
        details: vec![
            ("label".into(), LABEL.into()),
            ("plist".into(), plist_path.display().to_string()),
            ("log".into(), log_file_path()?.display().to_string()),
        ],
    })
}

fn installed_plist() -> Result<PathBuf> {
    let plist_path = agent_plist_path(LABEL)?;
    ensure!(
        plist_path.exists(),
        "Service is not installed. Run `get_clipboard service install` first."
    );
    Ok(plist_path)
}

fn is_loaded(label: &str) -> bool {
    Command::new("launchctl")
        .args(["list", label])
        .output()
        .is_ok_and(|output| output.status.success())
}

fn user_id() -> Result<u32> {
    use std::os::unix::fs::MetadataExt;
    Ok(fs::metadata(home_dir()?)?.uid())
}

pub fn print_logs(lines: usize, follow: bool) -> Result<()> {
    let log_path = log_file_path()?;
    if !log_path.exists() {
        bail!("Log file not found at {}", log_path.display());
    }
    println!("Streaming logs from {}", log_path.display());
    if follow {
        println!("Press Ctrl+C to stop following logs.");
    }
    let mut command = Command::new("tail");
    command.arg("-n").arg(lines.to_string());
    if follow {
        command.arg("-f");
    }
    command.arg(log_path.to_string_lossy().as_ref());
    let status = command.status()?;
    ensure!(status.success(), "tail exited with status {status}");
    Ok(())
}

fn agent_plist_path(label: &str) -> Result<PathBuf> {
    Ok(home_dir()?
        .join("Library/LaunchAgents")
        .join(format!("{label}.plist")))
}

fn build_plist() -> Result<String> {
    let exe = std::env::current_exe().context("Failed to locate the get_clipboard binary")?;
    let log_path = log_file_path()?;
    if let Some(dir) = log_path.parent() {
        fs::create_dir_all(dir)?;
    }
    let exe = html_escape::encode_text(&exe.to_string_lossy()).into_owned();
    let log = html_escape::encode_text(&log_path.to_string_lossy()).into_owned();
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe}</string>
        <string>watch</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>StandardErrorPath</key>
    <string>{log}</string>
    <key>StandardOutPath</key>
    <string>{log}</string>
</dict>
</plist>
"#
    ))
}

fn log_file_path() -> Result<PathBuf> {
    Ok(resolve_paths()?.config_dir.join("service.log"))
}

fn run_launchctl(args: &[&str]) -> Result<()> {
    let output = Command::new("launchctl").args(args).output()?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        bail!("launchctl {} failed: {}", args.join(" "), message.trim());
    }
    Ok(())
}
