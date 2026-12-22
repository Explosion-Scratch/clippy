//! Follows changes to the clipboard history and tells the windows and the tray.

use crate::{api, tray};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// The API answers after 25 seconds at the latest.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(40);
const RETRY_DELAY: Duration = Duration::from_secs(1);
/// A restart takes a moment, so only longer interruptions are reported.
const REPORT_AFTER_FAILURES: u32 = 10;

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last_revision = None;
        let mut failures = 0;
        loop {
            let mut request = api::get("/changes").timeout(REQUEST_TIMEOUT);
            if let Some(revision) = last_revision {
                request = request.query(&[("since", revision)]);
            }
            let response = api::json(request).await.unwrap_or_default();
            let Some(revision) = response["revision"].as_u64() else {
                failures += 1;
                if failures == REPORT_AFTER_FAILURES {
                    tray::show_disconnected(&app);
                    emit(&app, "api-unavailable");
                }
                tokio::time::sleep(RETRY_DELAY).await;
                continue;
            };
            if last_revision != Some(revision) || failures > 0 {
                last_revision = Some(revision);
                failures = 0;
                emit(&app, "clipboard-changed");
                tray::refresh(&app).await;
            }
        }
    });
}

fn emit(app: &AppHandle, event: &str) {
    if let Err(e) = app.emit(event, ()) {
        eprintln!("Failed to emit {event}: {e}");
    }
}
