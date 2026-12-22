//! Moving and merging item directories between data directories and layouts.

use crate::data::index::parallel_map;
use crate::data::model::EntryMetadata;
use crate::fs::layout;
use anyhow::{Context, Result, ensure};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    Copy,
    Move,
}

#[derive(Debug, Default)]
pub struct MergeReport {
    pub added: usize,
    pub combined: usize,
    pub failed: usize,
}

/// Read `metadata.json`. Interrupted writes by earlier versions could leave
/// stray bytes after the document, which are ignored.
pub fn read_metadata(item_dir: &Path) -> Result<EntryMetadata> {
    let path = layout::metadata_path(item_dir);
    let bytes = fs::read(&path).with_context(|| format!("Failed to read {}", path.display()))?;
    let mut metadata: EntryMetadata = serde_json::Deserializer::from_slice(&bytes)
        .into_iter()
        .next()
        .transpose()
        .with_context(|| format!("Failed to parse {}", path.display()))?
        .with_context(|| format!("{} is empty", path.display()))?;
    layout::validate_hash(&metadata.hash)?;
    metadata.relative_path = layout::relative_path_for_hash(&metadata.hash);
    Ok(metadata)
}

pub fn write_metadata(item_dir: &Path, metadata: &EntryMetadata) -> Result<()> {
    layout::write_atomic(
        &layout::metadata_path(item_dir),
        &serde_json::to_vec_pretty(metadata)?,
    )
}

/// Merge every item found below `source`, in any layout, into `data_dir`.
/// Items present in both keep the earliest first use, latest use and highest
/// copy count, so repeating a merge changes nothing.
pub fn merge_items(source: &Path, data_dir: &Path, transfer: Transfer) -> Result<MergeReport> {
    ensure!(source.is_dir(), "{} is not a directory", source.display());
    let mut dirs = Vec::new();
    find_item_dirs(source, 0, &mut dirs);
    // Two directories may hold the same item, so sort them into groups that
    // are processed one after the other.
    let mut groups: Vec<Vec<PathBuf>> = Vec::new();
    dirs.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    for dir in dirs {
        match groups.last_mut() {
            Some(group) if group[0].file_name() == dir.file_name() => group.push(dir),
            _ => groups.push(vec![dir]),
        }
    }

    let mut report = MergeReport::default();
    let results = parallel_map(&groups, |group| {
        group
            .iter()
            .map(|dir| merge_item(dir, data_dir, transfer))
            .collect::<Vec<_>>()
    });
    for result in results.into_iter().flatten() {
        match result {
            Ok(true) => report.added += 1,
            Ok(false) => report.combined += 1,
            Err(error) => {
                eprintln!("Skipped an item: {error:#}");
                report.failed += 1;
            }
        }
    }
    Ok(report)
}

fn find_item_dirs(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    const MAX_DEPTH: usize = 8;
    if layout::metadata_path(dir).is_file() {
        found.push(dir.to_path_buf());
        return;
    }
    if depth == MAX_DEPTH {
        return;
    }
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            find_item_dirs(&entry.path(), depth + 1, found);
        }
    }
}

/// Returns whether the item was new.
fn merge_item(source: &Path, data_dir: &Path, transfer: Transfer) -> Result<bool> {
    let metadata = read_metadata(source)?;
    let target = layout::item_dir(data_dir, &metadata.hash)?;
    if target == source {
        return Ok(false);
    }

    let existing = read_metadata(&target).ok();
    if existing.is_none() && !target.exists() {
        if let Some(parent) = target.parent() {
            layout::ensure_dir(parent)?;
        }
        if transfer == Transfer::Move && fs::rename(source, &target).is_ok() {
            write_metadata(&target, &metadata)?;
            return Ok(true);
        }
    }

    // Copy content first and metadata last: an item only exists once its
    // metadata does.
    layout::ensure_dir(&target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let destination = target.join(entry.file_name());
        let is_content = entry.file_type()?.is_file() && entry.file_name() != "metadata.json";
        if is_content && !destination.exists() {
            copy_file(&entry.path(), &destination)?;
        }
    }
    let is_new = existing.is_none();
    let merged = match existing {
        Some(mut existing) => {
            existing.first_seen = existing.first_seen.min(metadata.first_seen);
            existing.last_seen = existing.last_seen.max(metadata.last_seen);
            existing.copy_count = existing.copy_count.max(metadata.copy_count);
            existing
        }
        None => metadata,
    };
    write_metadata(&target, &merged)?;
    if transfer == Transfer::Move {
        fs::remove_dir_all(source)
            .with_context(|| format!("Failed to remove {}", source.display()))?;
    }
    Ok(is_new)
}

fn copy_file(source: &Path, destination: &Path) -> Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let temporary = destination.with_extension(format!("{}-{unique}.tmp", std::process::id()));
    fs::copy(source, &temporary)
        .and_then(|_| fs::rename(&temporary, destination))
        .with_context(|| format!("Failed to copy {}", source.display()))
}

/// Move items stored by date (`YYYY/MM/…`) to the current layout. Returns
/// whether anything was migrated. Requires the store lock.
pub fn migrate_year_layout(data_dir: &Path) -> Result<bool> {
    let years = layout::legacy_year_dirs(data_dir);
    if years.is_empty() {
        return Ok(false);
    }
    // Without an index an interrupted migration is followed by a full rebuild.
    let _ = fs::remove_file(layout::index_log_path(data_dir));
    eprintln!("Moving clipboard items to the new storage layout…");
    for year in years {
        let report = merge_items(&year, data_dir, Transfer::Move)?;
        eprintln!(
            "{}: {} moved, {} combined, {} unreadable",
            year.display(),
            report.added,
            report.combined,
            report.failed
        );
        if !remove_empty_dirs(&year) {
            set_aside(&year, data_dir)?;
        }
    }
    Ok(true)
}

/// Remove `dir` if it holds nothing but empty directories and Finder metadata.
pub fn remove_empty_dirs(dir: &Path) -> bool {
    let mut is_empty = true;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let removed = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            remove_empty_dirs(&path)
        } else {
            entry.file_name() == ".DS_Store" && fs::remove_file(&path).is_ok()
        };
        is_empty &= removed;
    }
    is_empty && fs::remove_dir(dir).is_ok()
}

/// Keep what could not be migrated instead of deleting it.
fn set_aside(year: &Path, data_dir: &Path) -> Result<()> {
    let unreadable = data_dir.join("unreadable");
    layout::ensure_dir(&unreadable)?;
    let name = year.file_name().unwrap_or_default().to_string_lossy();
    let mut target = unreadable.join(name.as_ref());
    let mut attempt = 1;
    while target.exists() {
        attempt += 1;
        target = unreadable.join(format!("{name}-{attempt}"));
    }
    fs::rename(year, &target).with_context(|| format!("Failed to move {} aside", year.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::model::EntryKind;
    use crate::util::time::OffsetDateTime;

    const HASH: &str = "abcdef0123456789";

    fn write_item(dir: &Path, first: i64, last: i64, copies: u64, trailing: &str) {
        let at = |seconds| {
            OffsetDateTime::from_unix_timestamp(seconds).unwrap_or(OffsetDateTime::UNIX_EPOCH)
        };
        let metadata = EntryMetadata {
            hash: HASH.into(),
            kind: EntryKind::Text,
            detected_formats: Vec::new(),
            copy_count: copies,
            first_seen: at(first),
            last_seen: at(last),
            byte_size: 5,
            sources: Vec::new(),
            summary: Some("hello".into()),
            search_text: None,
            version: "0".into(),
            relative_path: "old".into(),
            content_filename: "text__content.txt".into(),
            files: Vec::new(),
            extra: serde_json::Value::Null,
        };
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("text__content.txt"), "hello").unwrap();
        let json = serde_json::to_string_pretty(&metadata).unwrap();
        fs::write(dir.join("metadata.json"), json + trailing).unwrap();
    }

    #[test]
    fn migration_combines_duplicates_and_keeps_unreadable_items() {
        let root = tempfile::tempdir().unwrap();
        let data_dir = root.path();
        write_item(&data_dir.join("2025/11/a/bc").join(HASH), 10, 20, 3, "");
        write_item(
            &data_dir.join("2026/12/a/bc").join(HASH),
            15,
            40,
            2,
            "\n}garbage",
        );
        let broken = data_dir.join("2026/12/f/ff/ffffffffffff");
        fs::create_dir_all(&broken).unwrap();
        fs::write(broken.join("metadata.json"), "not json").unwrap();

        assert!(migrate_year_layout(data_dir).unwrap());

        let item = layout::item_dir(data_dir, HASH).unwrap();
        let metadata = read_metadata(&item).unwrap();
        assert_eq!(metadata.first_seen.unix_timestamp(), 10);
        assert_eq!(metadata.last_seen.unix_timestamp(), 40);
        assert_eq!(metadata.copy_count, 3);
        assert!(item.join("text__content.txt").exists());
        assert!(
            data_dir
                .join("unreadable/2026/12/f/ff/ffffffffffff/metadata.json")
                .exists()
        );
        assert!(layout::legacy_year_dirs(data_dir).is_empty());
        assert!(!migrate_year_layout(data_dir).unwrap());
    }

    #[test]
    fn copying_leaves_the_source_untouched() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let item = source.path().join("2025/11/a/bc").join(HASH);
        write_item(&item, 10, 20, 3, "");

        let first = merge_items(source.path(), target.path(), Transfer::Copy).unwrap();
        let second = merge_items(source.path(), target.path(), Transfer::Copy).unwrap();

        assert_eq!((first.added, first.combined), (1, 0));
        assert_eq!((second.added, second.combined), (0, 1));
        assert!(item.join("metadata.json").exists());
    }
}
