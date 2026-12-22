//! Presses Command-V in the app that has the focus.

use crate::accessibility;
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
};
use std::time::Duration;
use tauri::AppHandle;

const KEY_V: u16 = 0x09;
const KEY_COMMAND: u16 = 0x37;
/// Time for macOS to give the focus back to the previous app.
const FOCUS_DELAY: Duration = Duration::from_millis(75);
const KEY_DELAY: Duration = Duration::from_millis(5);

pub async fn paste_into_active_app(app: &AppHandle) -> Result<(), String> {
    if !accessibility::is_allowed() {
        // The item is on the clipboard, so it can still be pasted by hand.
        accessibility::request_if_needed(app);
        return Ok(());
    }
    tokio::time::sleep(FOCUS_DELAY).await;
    tauri::async_runtime::spawn_blocking(press_command_v)
        .await
        .map_err(|e| format!("Failed to paste: {e}"))?
}

fn press_command_v() -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .ok_or("Failed to create an event source")?;
    for (key, is_down) in [
        (KEY_COMMAND, true),
        (KEY_V, true),
        (KEY_V, false),
        (KEY_COMMAND, false),
    ] {
        let event = CGEvent::new_keyboard_event(Some(&source), key, is_down)
            .ok_or("Failed to create a key event")?;
        // Explicit flags, because keys of the shortcut may still be held down.
        CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        std::thread::sleep(KEY_DELAY);
    }
    Ok(())
}
