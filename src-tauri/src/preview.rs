//! The floating preview next to the main window.

use crate::{api, visibility};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

const GAP: i32 = 10;

fn window(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
    app.get_webview_window(label)
        .ok_or_else(|| format!("The {label} window does not exist"))
}

#[tauri::command]
pub fn preview_item(app: AppHandle, id: String) -> Result<(), String> {
    let main = window(&app, "main")?;
    let preview = window(&app, "preview")?;
    if !main.is_visible().unwrap_or(false) {
        return preview.hide().map_err(|e| e.to_string());
    }

    app.emit_to("preview", "preview-item", id)
        .map_err(|e| format!("Failed to send the item to the preview: {e}"))?;
    if !preview.is_visible().unwrap_or(false) {
        // It must not take the keyboard focus from the main window.
        preview.set_focusable(false).map_err(|e| e.to_string())?;
        preview
            .show()
            .map_err(|e| format!("Failed to show the preview: {e}"))?;
    }
    position_next_to(&main, &preview).map_err(|e| format!("Failed to move the preview: {e}"))
}

/// Right of the main window, or left of it if the screen ends there.
fn position_next_to(main: &WebviewWindow, preview: &WebviewWindow) -> tauri::Result<()> {
    let position = main.outer_position()?;
    let width = preview.outer_size()?.width as i32;
    let right = position.x + main.outer_size()?.width as i32 + GAP;
    let left = position.x - width - GAP;
    let x = match main.current_monitor()? {
        Some(monitor) => {
            let start = monitor.position().x;
            let end = start + monitor.size().width as i32;
            if right + width > end && left >= start {
                left
            } else {
                right
            }
        }
        None => right,
    };
    let target = PhysicalPosition::new(x, position.y);
    if preview.outer_position()? != target {
        preview.set_position(target)?;
    }
    Ok(())
}

#[tauri::command]
pub fn hide_preview(app: AppHandle) -> Result<(), String> {
    window(&app, "preview")?.hide().map_err(|e| e.to_string())
}

/// Called when the text of an item is being edited, or no longer is.
#[tauri::command]
pub fn set_editing(app: AppHandle, window: WebviewWindow, editing: bool) -> Result<(), String> {
    visibility::set_editing(&app, editing);
    if window.label() != "preview" {
        return Ok(());
    }
    window.set_focusable(editing).map_err(|e| e.to_string())?;
    let target = if editing {
        window
    } else {
        self::window(&app, "main")?
    };
    if target.is_visible().unwrap_or(false) {
        target.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn open_in_dashboard(app: AppHandle, id: String) -> Result<(), String> {
    visibility::hide(&app)?;
    app.opener()
        .open_url(api::dashboard_url(Some(&id)), None::<&str>)
        .map_err(|e| format!("Failed to open the dashboard: {e}"))
}
