//! Shows and hides the clipboard window and the preview that belongs to it.

use crate::{shortcut, windows};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGMouseButton};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, WebviewWindow};

/// How long the pointer may be outside before the window hides.
const POINTER_GRACE: Duration = Duration::from_millis(300);
const POINTER_INTERVAL: Duration = Duration::from_millis(60);
/// The focus moves between the two windows in separate events.
const FOCUS_SETTLE: Duration = Duration::from_millis(60);
/// Covers the resize border and the gap between the windows.
const POINTER_MARGIN: f64 = 12.0;

#[derive(Default)]
pub struct Session {
    is_editing: AtomicBool,
    is_watching_pointer: AtomicBool,
}

pub fn show(app: &AppHandle) -> Result<(), String> {
    let main = windows::get_or_create(app, "main")?;
    windows::close_dialogs(app);
    let was_visible = main.is_visible().unwrap_or(false);
    if main.current_monitor().ok().flatten().is_none() {
        // The display it was on is no longer connected.
        let _ = main.center();
    }
    app.show()
        .map_err(|e| format!("Failed to show the app: {e}"))?;
    main.show()
        .and_then(|()| main.set_focus())
        .map_err(|e| format!("Failed to show the window: {e}"))?;
    if !was_visible {
        emit(app, "window-shown");
    }
    Ok(())
}

/// Hide the windows and give the focus back to the previous app.
pub fn hide(app: &AppHandle) -> Result<(), String> {
    hide_windows(app)?;
    if windows::is_dialog_open(app) {
        return Ok(());
    }
    app.hide()
        .map_err(|e| format!("Failed to hide the app: {e}"))
}

/// Hide the windows without changing which app is active.
pub fn hide_windows(app: &AppHandle) -> Result<(), String> {
    app.state::<Session>()
        .is_editing
        .store(false, Ordering::Relaxed);
    if let Some(preview) = app.get_webview_window("preview") {
        preview.hide().map_err(|e| e.to_string())?;
    }
    if let Some(main) = visible_main(app) {
        main.hide()
            .map_err(|e| format!("Failed to hide the window: {e}"))?;
        emit(app, "window-hidden");
    }
    Ok(())
}

pub fn visible_main(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
        .filter(|main| main.is_visible().unwrap_or(false))
}

/// While text is being edited, the window stays until it is closed on purpose.
pub fn set_editing(app: &AppHandle, is_editing: bool) {
    app.state::<Session>()
        .is_editing
        .store(is_editing, Ordering::Relaxed);
}

fn is_editing(app: &AppHandle) -> bool {
    app.state::<Session>().is_editing.load(Ordering::Relaxed)
}

fn emit(app: &AppHandle, event: &str) {
    if let Err(e) = app.emit(event, ()) {
        eprintln!("Failed to emit {event}: {e}");
    }
}

/// Hide when another app or window gets the focus.
pub fn on_focus_lost(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FOCUS_SETTLE).await;
        let has_focus = ["main", "preview"].iter().any(|label| {
            app.get_webview_window(label)
                .is_some_and(|window| window.is_focused().unwrap_or(false))
        });
        if has_focus || is_editing(&app) {
            return;
        }
        if let Err(e) = hide_windows(&app) {
            eprintln!("{e}");
        }
    });
}

/// Called when the pointer leaves the clipboard window. Follows the pointer
/// until it comes back or has been outside for long enough to hide.
#[tauri::command]
pub fn pointer_left(app: AppHandle) {
    let session = app.state::<Session>();
    if session.is_watching_pointer.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if !pointer_returns(&app).await {
            if let Err(e) = hide(&app) {
                eprintln!("{e}");
            }
        }
        app.state::<Session>()
            .is_watching_pointer
            .store(false, Ordering::Relaxed);
    });
}

/// False when the pointer stayed outside.
async fn pointer_returns(app: &AppHandle) -> bool {
    let mut outside_since: Option<Instant> = None;
    loop {
        tokio::time::sleep(POINTER_INTERVAL).await;
        let Some(main) = visible_main(app) else {
            return true;
        };
        let Some(pointer) = pointer_position(app) else {
            return true;
        };
        if contains(&main, pointer, 0.0) {
            return true;
        }
        let is_busy = is_editing(app)
            || shortcut::is_held(app)
            || CGEventSource::button_state(
                CGEventSourceStateID::CombinedSessionState,
                CGMouseButton::Left,
            );
        let is_near = contains(&main, pointer, POINTER_MARGIN)
            || app
                .get_webview_window("preview")
                .filter(|preview| preview.is_visible().unwrap_or(false))
                .is_some_and(|preview| contains(&preview, pointer, POINTER_MARGIN));
        if is_busy || is_near {
            outside_since = None;
        } else if outside_since.get_or_insert_with(Instant::now).elapsed() >= POINTER_GRACE {
            return false;
        }
    }
}

/// Logical coordinates, because displays can have different scale factors.
fn pointer_position(app: &AppHandle) -> Option<LogicalPosition<f64>> {
    let scale = app.primary_monitor().ok()??.scale_factor();
    Some(app.cursor_position().ok()?.to_logical(scale))
}

fn contains(window: &WebviewWindow, point: LogicalPosition<f64>, margin: f64) -> bool {
    let bounds = || -> tauri::Result<_> {
        let scale = window.scale_factor()?;
        Ok((
            window.outer_position()?.to_logical::<f64>(scale),
            window.outer_size()?.to_logical::<f64>(scale),
        ))
    };
    bounds().is_ok_and(|(position, size)| {
        point.x >= position.x - margin
            && point.x <= position.x + size.width + margin
            && point.y >= position.y - margin
            && point.y <= position.y + size.height + margin
    })
}

#[tauri::command]
pub fn hide_app(app: AppHandle) -> Result<(), String> {
    hide(&app)
}
