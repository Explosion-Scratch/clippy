//! Creates windows from their definitions in `tauri.conf.json`.

use crate::{shortcut, visibility};
use tauri::webview::WebviewWindowBuilder;
use tauri::{ActivationPolicy, AppHandle, Manager, WebviewWindow, Window, WindowEvent};
use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial};

/// Windows that behave like those of a regular app.
const DIALOGS: [&str; 2] = ["settings", "welcome"];

/// Add the blurred background. Every call adds another layer to the window, so
/// this must happen only once for each window.
pub fn add_background(window: &WebviewWindow) {
    if let Err(e) = apply_vibrancy(window, NSVisualEffectMaterial::HudWindow, None, None) {
        eprintln!("Failed to add the background of {}: {e}", window.label());
    }
}

pub fn get_or_create(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(label) {
        return Ok(window);
    }
    let windows = &app.config().app.windows;
    let config = windows
        .iter()
        .find(|config| config.label == label)
        .ok_or_else(|| format!("There is no window named {label}"))?;
    let window = WebviewWindowBuilder::from_config(app, config)
        .and_then(WebviewWindowBuilder::build)
        .map_err(|e| format!("Failed to create the {label} window: {e}"))?;
    add_background(&window);
    Ok(window)
}

pub fn open_dialog(app: &AppHandle, label: &str) -> Result<(), String> {
    visibility::hide_windows(app)?;
    app.set_activation_policy(ActivationPolicy::Regular)
        .map_err(|e| e.to_string())?;
    let window = get_or_create(app, label)?;
    app.show()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus())
        .map_err(|e| format!("Failed to show the {label} window: {e}"))
}

pub fn is_dialog_open(app: &AppHandle) -> bool {
    DIALOGS
        .iter()
        .any(|label| app.get_webview_window(label).is_some())
}

pub fn close_dialogs(app: &AppHandle) {
    for label in DIALOGS {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.close();
        }
    }
}

pub fn on_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    let is_dialog = DIALOGS.contains(&window.label());
    match event {
        WindowEvent::Focused(false) if !is_dialog => visibility::on_focus_lost(app),
        WindowEvent::CloseRequested { api, .. } if !is_dialog => {
            api.prevent_close();
            if let Err(e) = visibility::hide(app) {
                eprintln!("{e}");
            }
        }
        WindowEvent::Destroyed if is_dialog => {
            // A shortcut may have been recorded when the window closed.
            if let Err(e) = shortcut::register(app) {
                eprintln!("{e}");
            }
            if !is_dialog_open(app) {
                let _ = app.set_activation_policy(ActivationPolicy::Accessory);
            }
        }
        _ => {}
    }
}

#[tauri::command]
pub fn open_settings(app: AppHandle) -> Result<(), String> {
    open_dialog(&app, "settings")
}
