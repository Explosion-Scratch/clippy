//! On-disk layout of the data directory:
//!
//! ```text
//! objects/ab/cd/<hash>/metadata.json   one directory per clipboard item
//! index.log                            append-only search index (rebuildable)
//! cache/                               thumbnails (disposable)
//! ```

use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const METADATA_FILE: &str = "metadata.json";

/// Item ids become path components, so only plain identifiers are accepted.
pub fn validate_hash(hash: &str) -> Result<()> {
    ensure!(
        (8..=128).contains(&hash.len())
            && hash
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "Invalid item id"
    );
    Ok(())
}

pub fn objects_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("objects")
}

pub fn item_dir(data_dir: &Path, hash: &str) -> Result<PathBuf> {
    validate_hash(hash)?;
    Ok(data_dir.join(relative_path_for_hash(hash)))
}

pub fn metadata_path(item_dir: &Path) -> PathBuf {
    item_dir.join(METADATA_FILE)
}

/// `hash` must have passed [`validate_hash`].
pub fn relative_path_for_hash(hash: &str) -> String {
    let shard = |range| hash.get(range).unwrap_or("__");
    format!("objects/{}/{}/{hash}", shard(0..2), shard(2..4))
}

pub fn index_log_path(data_dir: &Path) -> PathBuf {
    data_dir.join("index.log")
}

pub fn thumbnail_path(data_dir: &Path, hash: &str) -> PathBuf {
    data_dir
        .join("cache/thumbnails")
        .join(format!("{hash}.png"))
}

/// Index files written by earlier versions; superseded by `index.log`.
pub const LEGACY_INDEX_FILES: [&str; 4] = [
    "index.json",
    "index_count.txt",
    "journal.jsonl",
    "journal.snapshot",
];

/// `YYYY/` directories written by versions that stored items by date.
pub fn legacy_year_dirs(data_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(data_dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.len() == 4 && name.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect()
}

pub fn ensure_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).with_context(|| format!("Failed to create {}", path.display()))
}

/// Write through a temporary file so readers and crashes never see a partial file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let temporary = path.with_file_name(format!(".{name}.{}-{unique}.tmp", std::process::id()));
    let result = std::fs::write(&temporary, bytes)
        .and_then(|()| std::fs::rename(&temporary, path))
        .with_context(|| format!("Failed to write {}", path.display()));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}
