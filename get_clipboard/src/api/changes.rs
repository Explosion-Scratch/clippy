//! Tells clients when the history changes, without making them poll.

use crate::data::index;
use axum::{Json, extract::Query};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

/// How long a request waits before it returns without a change.
const MAX_WAIT: Duration = Duration::from_secs(25);

/// Number of the latest change. It starts at the current time, so clients that
/// outlive a restart of the API notice that they may have missed something.
static REVISION: LazyLock<watch::Sender<u64>> = LazyLock::new(|| {
    let start = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() * 1_000);
    watch::Sender::new(start)
});

static WATCHER: Mutex<Option<RecommendedWatcher>> = Mutex::new(None);

pub fn start() {
    LazyLock::force(&REVISION);
    watch_data_dir();
}

/// Follow the index in the current data directory. Every process that changes
/// the history writes to it.
pub fn watch_data_dir() {
    let result = index::data_dir().and_then(|data_dir| {
        let mut watcher = notify::recommended_watcher(|event: notify::Result<notify::Event>| {
            let is_index = event.is_ok_and(|event| {
                event
                    .paths
                    .iter()
                    .any(|path| path.file_name().is_some_and(|name| name == "index.log"))
            });
            if is_index {
                REVISION.send_modify(|revision| *revision += 1);
            }
        })?;
        watcher.watch(&data_dir, RecursiveMode::NonRecursive)?;
        Ok(watcher)
    });
    match result {
        Ok(watcher) => *WATCHER.lock() = Some(watcher),
        Err(error) => eprintln!("Changes will not be noticed immediately: {error:#}"),
    }
    REVISION.send_modify(|revision| *revision += 1);
}

#[derive(Debug, Deserialize)]
pub struct ChangesQuery {
    since: Option<u64>,
}

/// Returns the current revision as soon as it differs from `since`.
pub async fn wait_for_change(Query(params): Query<ChangesQuery>) -> Json<Value> {
    let mut revision = REVISION.subscribe();
    if let Some(since) = params.since {
        let changed = revision.wait_for(|current| *current != since);
        let _ = tokio::time::timeout(MAX_WAIT, changed).await;
    }
    let current = *revision.borrow();
    Json(json!({ "revision": current }))
}
