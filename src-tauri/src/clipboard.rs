use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;

/// Copy text that was selected inside a preview.
#[tauri::command]
pub fn write_to_clipboard(text: String) -> Result<(), String> {
    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    // SAFETY: the type is a constant that AppKit provides.
    let is_written = pasteboard.setString_forType(&NSString::from_str(&text), unsafe {
        NSPasteboardTypeString
    });
    if is_written {
        Ok(())
    } else {
        Err("macOS rejected the text".into())
    }
}
