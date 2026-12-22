use crate::shortcut;
use crate::sidecar::tool_path;
use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use tauri::{AppHandle, Emitter};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_store::StoreExt;

const STORE_PATH: &str = "settings.json";
const DEFAULT_SHORTCUT: &str = "Control+P";
const DEFAULT_ACCENT_COLOR: &str = "#20b2aa";

#[derive(Debug, Serialize)]
pub struct Settings {
    pub shortcut: String,
    pub accent_color: String,
    pub welcome_shown: bool,
}

pub fn load(app: &AppHandle) -> Result<Settings, String> {
    let store = app.store(STORE_PATH).map_err(|e| e.to_string())?;
    let text = |key: &str, default: &str| match store.get(key) {
        Some(Value::String(value)) if !value.is_empty() => value,
        _ => default.to_string(),
    };
    Ok(Settings {
        shortcut: text("shortcut", DEFAULT_SHORTCUT),
        accent_color: text("accent_color", DEFAULT_ACCENT_COLOR),
        welcome_shown: store.get("welcome_shown") == Some(Value::Bool(true)),
    })
}

pub fn save(app: &AppHandle, key: &str, value: impl Into<Value>) -> Result<(), String> {
    let store = app.store(STORE_PATH).map_err(|e| e.to_string())?;
    store.set(key, value.into());
    store
        .save()
        .map_err(|e| format!("Failed to save the settings: {e}"))?;
    app.emit("settings-changed", ())
        .map_err(|e| format!("Failed to report the changed settings: {e}"))
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Result<Settings, String> {
    load(&app)
}

#[tauri::command]
pub fn set_accent_color(app: AppHandle, color: String) -> Result<(), String> {
    save(&app, "accent_color", color)
}

#[tauri::command]
pub fn complete_welcome(app: AppHandle, shortcut: String) -> Result<(), String> {
    shortcut::set_shortcut(app.clone(), shortcut)?;
    save(&app, "welcome_shown", true)
}

/// The launch agent itself is the setting, so it cannot get out of sync.
#[tauri::command]
pub fn is_open_at_login(app: AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

/// Returns the state after the change.
#[tauri::command]
pub fn set_open_at_login(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let autostart = app.autolaunch();
    if enabled {
        autostart.enable().map_err(|e| e.to_string())?;
    } else if is_open_at_login(app.clone())? {
        autostart.disable().map_err(|e| e.to_string())?;
    }
    is_open_at_login(app)
}

/// The launch agent contains the path of the app, which may have been moved.
pub fn refresh_open_at_login(app: &AppHandle) {
    if cfg!(debug_assertions) || !is_open_at_login(app.clone()).unwrap_or(false) {
        return;
    }
    if let Err(e) = app.autolaunch().enable() {
        eprintln!("Failed to update the login item: {e}");
    }
}

#[tauri::command]
pub async fn open_data_dir(app: AppHandle) -> Result<(), String> {
    let path = crate::history::get_data_dir().await?;
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| format!("Failed to open the directory: {e}"))
}

/// Link the bundled command line tool into `~/.local/bin`.
#[tauri::command]
pub fn add_cli_to_path() -> Result<String, String> {
    let tool = tool_path()?;
    let home = std::env::var("HOME").map_err(|_| "HOME is not set")?;
    let bin_dir = Path::new(&home).join(".local/bin");
    let link = bin_dir.join("get_clipboard");
    std::fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("Failed to create {}: {e}", bin_dir.display()))?;
    if link.is_symlink() {
        std::fs::remove_file(&link)
            .map_err(|e| format!("Failed to replace {}: {e}", link.display()))?;
    } else if link.exists() {
        return Err(format!("{} already exists", link.display()));
    }
    std::os::unix::fs::symlink(&tool, &link)
        .map_err(|e| format!("Failed to create {}: {e}", link.display()))?;
    Ok(format!(
        "Installed {}\n\nIf your shell does not find it, add this to ~/.zshrc:\nexport PATH=\"$HOME/.local/bin:$PATH\"",
        link.display()
    ))
}
