//! Accessibility access is needed to paste into other apps.

use objc2_foundation::{NSDictionary, NSNumber, NSString};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;

const SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    /// The options are a `CFDictionary`, which is the same as an `NSDictionary`.
    fn AXIsProcessTrustedWithOptions(options: *const NSDictionary<NSString, NSNumber>) -> bool;
}

pub fn is_allowed() -> bool {
    // SAFETY: takes no arguments and only reads the state of this process.
    unsafe { AXIsProcessTrusted() }
}

/// Explain why access is needed. macOS drops an earlier permission when an
/// update has a different signature, so the message covers that case, too.
pub fn request_if_needed(app: &AppHandle) {
    if is_allowed() {
        return;
    }
    let handle = app.clone();
    app.dialog()
        .message(
            "Clippy needs accessibility access to paste into other apps.\n\n\
             Turn on Clippy in the list that opens. If it is already on, \
             remove it from the list and add it again.",
        )
        .kind(MessageDialogKind::Info)
        .title("Allow Clippy to paste")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Open System Settings".into(),
            "Not Now".into(),
        ))
        .show(move |confirmed| {
            if confirmed {
                if let Err(e) = open_accessibility_settings(handle) {
                    eprintln!("{e}");
                }
            }
        });
}

#[tauri::command]
pub fn is_accessibility_allowed() -> Result<bool, String> {
    Ok(is_allowed())
}

#[tauri::command]
pub fn open_accessibility_settings(app: AppHandle) -> Result<(), String> {
    add_to_list();
    app.opener()
        .open_url(SETTINGS_URL, None::<&str>)
        .map_err(|e| format!("Failed to open System Settings: {e}"))
}

/// Apps only appear in the list in System Settings once they asked for access.
fn add_to_list() {
    let options = NSDictionary::from_slices(
        &[&*NSString::from_str("AXTrustedCheckOptionPrompt")],
        &[&*NSNumber::new_bool(true)],
    );
    // SAFETY: `options` is a valid dictionary that outlives the call.
    unsafe { AXIsProcessTrustedWithOptions(&*options) };
}
