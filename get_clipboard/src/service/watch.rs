use crate::clipboard::{ClipboardSnapshot, mac};
use crate::data::index;
use crate::data::store::store_snapshot;
use anyhow::{Context, Result};
use objc2::rc::autoreleasepool;
use std::fs::OpenOptions;
use std::thread;
use std::time::Duration;

/// macOS has no notification for pasteboard changes, only a counter that is
/// cheap to read. Copies that follow each other faster than this are missed.
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Record everything that is copied until the process is stopped.
pub fn run_watch() -> Result<()> {
    let lock_path = index::data_dir()?.join(".watcher.lock");
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .with_context(|| format!("Failed to open {}", lock_path.display()))?;
    // A second watcher would count every copy twice. Waiting instead of
    // exiting lets it take over when the first one stops.
    if lock.try_lock().is_err() {
        eprintln!("Another watcher is already running; waiting for it to stop");
        lock.lock().context("Failed to lock the watcher")?;
    }
    eprintln!("Watching the clipboard");

    // Opening the history up front keeps the first copy fast.
    if let Err(error) = index::load_index() {
        eprintln!("Failed to load the index: {error:#}");
    }

    let mut last_change = None;
    loop {
        let change = mac::change_count();
        if last_change != Some(change) {
            let is_first = last_change.is_none();
            last_change = Some(change);
            autoreleasepool(|_| {
                if let Err(error) = record_clipboard(is_first) {
                    eprintln!("Failed to store the clipboard: {error:#}");
                }
            });
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn record_clipboard(is_first: bool) -> Result<()> {
    if mac::should_ignore() {
        return Ok(());
    }
    let Some(snapshot) = ClipboardSnapshot::capture() else {
        return Ok(());
    };
    // Starting the watcher is not a copy: skip what is already on top.
    if is_first {
        let newest = index::ordered_records()?;
        if newest
            .first()
            .is_some_and(|record| record.hash == snapshot.compute_hash())
        {
            return Ok(());
        }
    }
    let metadata = store_snapshot(snapshot)?;
    // The log is a plain file, so it never contains what was copied.
    eprintln!(
        "Stored {} item {} ({} bytes, copied {} times)",
        metadata.kind.as_str(),
        metadata.hash.get(..8).unwrap_or(&metadata.hash),
        metadata.byte_size,
        metadata.copy_count
    );
    Ok(())
}
