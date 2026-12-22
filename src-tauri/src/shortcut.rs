//! The global shortcut. The first press shows the window, further presses step
//! through the items, and letting go of the modifier keys pastes the selection.

use crate::{settings, visibility};
use objc2_core_graphics::{CGEventFlags, CGEventSource, CGEventSourceStateID};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const RELEASE_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Default)]
pub struct ShortcutKeys {
    are_held: AtomicBool,
}

/// Whether the modifier keys are still down since the last press.
pub fn is_held(app: &AppHandle) -> bool {
    app.state::<ShortcutKeys>().are_held.load(Ordering::Relaxed)
}

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                on_pressed(app, shortcut.mods);
            }
        })
        .build()
}

fn on_pressed(app: &AppHandle, modifiers: Modifiers) {
    let result = if visibility::visible_main(app).is_some() {
        app.emit("shortcut-pressed", ()).map_err(|e| e.to_string())
    } else {
        visibility::show(app)
    };
    if let Err(e) = result {
        eprintln!("Failed to handle the shortcut: {e}");
        return;
    }
    watch_release(app, event_flags(modifiers));
}

/// The window may not have the keyboard focus yet when the keys are released,
/// so key events in the webview would miss a quick press. This only runs for
/// as long as the keys are held.
fn watch_release(app: &AppHandle, required: CGEventFlags) {
    let keys = app.state::<ShortcutKeys>();
    if required.is_empty() || keys.are_held.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState).contains(required) {
            tokio::time::sleep(RELEASE_INTERVAL).await;
        }
        app.state::<ShortcutKeys>()
            .are_held
            .store(false, Ordering::Relaxed);
        if let Err(e) = app.emit("shortcut-released", ()) {
            eprintln!("Failed to report the released shortcut: {e}");
        }
    });
}

fn event_flags(modifiers: Modifiers) -> CGEventFlags {
    [
        (Modifiers::CONTROL, CGEventFlags::MaskControl),
        (Modifiers::ALT, CGEventFlags::MaskAlternate),
        (Modifiers::SHIFT, CGEventFlags::MaskShift),
        (Modifiers::SUPER, CGEventFlags::MaskCommand),
    ]
    .into_iter()
    .filter(|(modifier, _)| modifiers.contains(*modifier))
    .fold(CGEventFlags::empty(), |flags, (_, flag)| flags | flag)
}

fn parse(shortcut: &str) -> Result<Shortcut, String> {
    // The settings store the names that browsers use.
    shortcut
        .replace("Meta", "Super")
        .parse()
        .map_err(|e| format!("Invalid shortcut {shortcut}: {e}"))
}

/// Register the configured shortcut.
pub fn register(app: &AppHandle) -> Result<(), String> {
    let configured = settings::load(app)?.shortcut;
    let shortcut = parse(&configured)?;
    let shortcuts = app.global_shortcut();
    if shortcuts.is_registered(shortcut) {
        return Ok(());
    }
    shortcuts
        .register(shortcut)
        .map_err(|e| format!("Failed to register {configured}: {e}"))
}

/// Pause the shortcut while a new one is recorded, so it can be pressed.
#[tauri::command]
pub fn set_shortcut_active(app: AppHandle, active: bool) -> Result<(), String> {
    if active {
        return register(&app);
    }
    app.global_shortcut()
        .unregister_all()
        .map_err(|e| format!("Failed to pause the shortcut: {e}"))
}

/// Switch to another shortcut. Keeps the current one if that is not possible.
#[tauri::command]
pub fn set_shortcut(app: AppHandle, shortcut: String) -> Result<(), String> {
    let parsed = parse(&shortcut)?;
    set_shortcut_active(app.clone(), false)?;
    if let Err(e) = app.global_shortcut().register(parsed) {
        register(&app)?;
        return Err(format!("{shortcut} is not available: {e}"));
    }
    settings::save(&app, "shortcut", shortcut)
}
