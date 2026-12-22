//! Storing, loading and copying clipboard items.

use crate::clipboard::mac::ClipboardContent;
use crate::clipboard::plugins::PluginCapture;
use crate::clipboard::{ClipboardSnapshot, mac, plugins};
use crate::config::{ensure_data_dir, io::set_data_dir, load_config};
use crate::data::import::{self, MergeReport, Transfer, read_metadata, write_metadata};
use crate::data::index::{self, data_dir, ordered_records, record_from};
use crate::data::model::{EntryKind, EntryMetadata, SearchIndexRecord};
use crate::fs::layout;
use crate::search::{SearchOptions, SelectionFilter, search};
use crate::util::cancel::CancelFlag;
use crate::util::text::{collapse_whitespace, strip_html, strip_rtf};
use crate::util::time::{self, OffsetDateTime};
use anyhow::{Context, Result, ensure};
use image::ImageReader;
use serde_json::{self, Map, Value};
use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

enum CopyCountMode {
    Increment,
    Override(u64),
}

// --- Core storage operations ---

pub fn store_snapshot(snapshot: ClipboardSnapshot) -> Result<EntryMetadata> {
    let plugin_captures = plugins::capture_plugins(&snapshot);
    anyhow::ensure!(
        !plugin_captures.is_empty(),
        "No clipboard plugins matched snapshot"
    );

    let hash = snapshot.compute_hash();
    let timestamp = index::next_timestamp(time::now())?;
    let sources = snapshot.sources();
    let detected_formats = snapshot.detected_formats.clone();

    persist_entry(
        &hash,
        timestamp,
        &plugin_captures,
        None,
        detected_formats,
        sources,
        CopyCountMode::Increment,
        None,
    )
}

pub fn store_json_item(item: &plugins::ClipboardJsonFullItem) -> Result<EntryMetadata> {
    let import = plugins::prepare_import(item)?;
    let timestamp = match item.date.as_ref() {
        Some(raw) => crate::util::time::parse_date(raw).unwrap_or_else(|_| time::now()),
        None => time::now(),
    };
    let first_seen = match item.first_date.as_ref() {
        Some(raw) => crate::util::time::parse_date(raw).ok(),
        None => None,
    };
    let hash = if let Some(existing) = item
        .id
        .as_ref()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    {
        existing.to_string()
    } else {
        plugins::compute_json_item_hash(item)?
    };
    let detected_formats = if !item.detected_formats.is_empty() {
        item.detected_formats.clone()
    } else {
        inferred_detected_formats(&import)
    };
    let summary = item.summary.clone();
    let copy_count = item.copy_count.unwrap_or(1);
    let sources = item.sources.clone();

    persist_entry(
        &hash,
        timestamp,
        &import.captures,
        summary,
        detected_formats,
        sources,
        CopyCountMode::Override(copy_count),
        first_seen,
    )
}

/// Put contents on the clipboard that are not part of the history yet; the
/// watcher records them like any other copy.
pub fn copy_json_item(item: &plugins::ClipboardJsonFullItem) -> Result<()> {
    mac::write(&plugins::prepare_import(item)?.clipboard_contents, false)
}

fn inferred_detected_formats(import: &plugins::ClipboardJsonImport) -> Vec<String> {
    let mut formats = Vec::new();
    for capture in &import.captures {
        let label = match capture.plugin_id {
            "text" => "public.utf8-plain-text",
            "html" => "public.html",
            "rtf" => "public.rtf",
            "image" => "public.png",
            "files" => "public.file-url",
            _ => "public.data",
        };
        if !formats.iter().any(|existing| existing == label) {
            formats.push(label.to_string());
        }
    }
    formats
}

fn combine_sources(captures: &[PluginCapture], base_sources: Vec<String>) -> Vec<String> {
    let mut source_set = HashSet::new();
    let mut combined = Vec::new();
    for capture in captures {
        for source in &capture.sources {
            if source_set.insert(source.clone()) {
                combined.push(source.clone());
            }
        }
    }
    for source in base_sources {
        if source_set.insert(source.clone()) {
            combined.push(source);
        }
    }
    combined
}

#[allow(clippy::too_many_arguments)]
fn persist_entry(
    hash: &str,
    timestamp: OffsetDateTime,
    plugin_captures: &[PluginCapture],
    summary_hint: Option<String>,
    detected_formats: Vec<String>,
    base_sources: Vec<String>,
    copy_mode: CopyCountMode,
    first_seen_override: Option<OffsetDateTime>,
) -> Result<EntryMetadata> {
    anyhow::ensure!(!plugin_captures.is_empty(), "No plugin captures available");

    let data_dir = data_dir()?;
    let item_dir = layout::item_dir(&data_dir, hash)?;
    layout::ensure_dir(&item_dir)?;

    let mut wrote_file = false;
    for capture in plugin_captures {
        for output in &capture.files {
            let dest = item_dir.join(&output.filename);
            layout::write_atomic(&dest, &output.bytes)?;
            wrote_file = true;
        }
    }
    anyhow::ensure!(wrote_file, "No plugin produced persisted files");

    let prioritized = plugins::prioritized_capture(plugin_captures).unwrap_or(&plugin_captures[0]);
    let primary = prioritized
        .files
        .first()
        .map(|file| file.filename.clone())
        .or_else(|| {
            plugin_captures
                .iter()
                .flat_map(|capture| capture.files.first())
                .map(|file| file.filename.clone())
                .next()
        })
        .unwrap_or_else(|| "item.bin".into());

    let summary = prioritized
        .summary
        .clone()
        .or(summary_hint)
        .or_else(|| {
            plugin_captures
                .iter()
                .find_map(|capture| capture.summary.clone())
        })
        .unwrap_or_else(|| prioritized.kind.to_string());

    let total_byte_size: u64 = plugin_captures
        .iter()
        .map(|capture| capture.byte_size)
        .sum();

    let combined_sources = combine_sources(plugin_captures, base_sources);

    let plugin_order = plugins::plugin_order(plugin_captures);
    let mut plugin_meta_map = Map::new();
    for capture in plugin_captures {
        plugin_meta_map.insert(capture.plugin_id.to_string(), capture.metadata.clone());
    }

    let mut extra_root = Map::new();
    extra_root.insert("plugins".into(), Value::Object(plugin_meta_map));
    extra_root.insert(
        "pluginOrder".into(),
        Value::Array(plugin_order.into_iter().map(Value::String).collect()),
    );
    let extra = Value::Object(extra_root);

    let entry_kind = prioritized.entry_kind.clone();
    let relative_path = layout::relative_path_for_hash(hash);

    let metadata = if let Ok(mut existing) = read_metadata(&item_dir) {
        // Importing an old export must not push an item back in time.
        let timestamp = timestamp.max(existing.last_seen);
        if let Some(first_seen) = first_seen_override {
            existing.first_seen = existing.first_seen.min(first_seen);
        }
        existing.last_seen = timestamp;
        existing.byte_size = total_byte_size;
        existing.summary = Some(summary.clone());
        existing.detected_formats = detected_formats.clone();
        existing.sources = combined_sources.clone();
        existing.files = combined_sources.clone();
        existing.content_filename = primary.clone();
        existing.extra = extra.clone();
        existing.kind = entry_kind.clone();
        existing.relative_path = relative_path;
        match copy_mode {
            CopyCountMode::Increment => {
                existing.copy_count = existing.copy_count.saturating_add(1);
            }
            CopyCountMode::Override(value) => {
                existing.copy_count = existing.copy_count.max(value);
            }
        }
        existing
    } else {
        let copy_count = match copy_mode {
            CopyCountMode::Increment => 1,
            CopyCountMode::Override(value) => value.max(1),
        };
        EntryMetadata {
            hash: hash.to_string(),
            kind: entry_kind.clone(),
            detected_formats: detected_formats.clone(),
            copy_count,
            first_seen: first_seen_override.unwrap_or(timestamp),
            last_seen: timestamp,
            byte_size: total_byte_size,
            sources: combined_sources.clone(),
            summary: Some(summary.clone()),
            search_text: None,
            version: env!("CARGO_PKG_VERSION").to_string(),
            relative_path,
            content_filename: primary.clone(),
            files: combined_sources.clone(),
            extra: extra.clone(),
        }
    };

    write_metadata(&item_dir, &metadata)?;
    index::insert(record_from(&metadata, |name| {
        plugin_captures
            .iter()
            .flat_map(|capture| &capture.files)
            .find(|file| file.filename == name)
            .map(|file| file.bytes.clone())
    }))?;

    Ok(metadata)
}

// --- Query operations ---

#[derive(Clone)]
pub struct HistoryItem {
    pub metadata: EntryMetadata,
    pub offset: usize,
    pub global_offset: usize,
}

impl HistoryItem {
    pub fn summary(&self) -> &str {
        self.metadata.summary.as_deref().unwrap_or("Clipboard item")
    }
}

#[derive(Debug, Clone)]
pub struct FileDescriptor {
    pub filename: String,
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct ItemPreview {
    pub content_path: Option<PathBuf>,
    pub text: Option<String>,
    pub files: Vec<FileDescriptor>,
    pub dimensions: Option<(u32, u32)>,
}

/// Returns the requested page and whether more items follow.
pub fn load_history_items(
    options: &SearchOptions,
    cancel: &CancelFlag,
) -> Result<(Vec<HistoryItem>, bool)> {
    let mut items = Vec::new();
    let has_more = stream_history_items(options, cancel, |item| {
        items.push(item);
        Ok(true)
    })?;
    Ok((items, has_more))
}

/// Pass matching items on one by one until `callback` returns false.
pub fn stream_history_items<F>(
    options: &SearchOptions,
    cancel: &CancelFlag,
    mut callback: F,
) -> Result<bool>
where
    F: FnMut(HistoryItem) -> Result<bool>,
{
    let result = search(&ordered_records()?, options, cancel)?;
    for hit in result.hits {
        cancel.check()?;
        match load_metadata(&hit.hash) {
            Ok(metadata) => {
                let item = HistoryItem {
                    metadata,
                    offset: hit.offset,
                    global_offset: hit.global_offset,
                };
                if !callback(item)? {
                    break;
                }
            }
            Err(error) => eprintln!("Skipped item {}: {error:#}", hit.hash),
        }
    }
    Ok(result.has_more)
}

pub fn load_metadata(hash: &str) -> Result<EntryMetadata> {
    read_metadata(&item_dir(hash)?)
}

pub fn item_dir(hash: &str) -> Result<PathBuf> {
    layout::item_dir(&data_dir()?, hash)
}

/// An item found by [`find_item`].
pub struct Located {
    pub hash: String,
    /// Position among the items that pass the filter.
    pub offset: usize,
    /// Position in the whole history.
    pub global_offset: usize,
}

/// Find an item by hash or by position (0 is the most recent item).
pub fn find_item(selector: &str, filter: &SelectionFilter) -> Result<Option<Located>> {
    let records = ordered_records()?;
    let position = if selector.len() < 8 {
        selector.parse::<usize>().ok()
    } else {
        None
    };
    let found = records
        .iter()
        .enumerate()
        .filter(|(_, record)| filter.matches(record))
        .enumerate()
        .find(|(offset, (_, record))| match position {
            Some(position) => *offset == position,
            None => record.hash == selector,
        });
    Ok(found.map(|(offset, (global_offset, record))| Located {
        hash: record.hash.clone(),
        offset,
        global_offset,
    }))
}

/// Put an item on the clipboard and move it to the top of the history.
pub fn copy_item(hash: &str) -> Result<EntryMetadata> {
    let metadata = load_metadata(hash)?;
    let contents = plugins::rebuild_clipboard_contents(&metadata, &item_dir(hash)?)?;
    mac::write(&contents, true)?;
    touch(metadata)
}

/// Like [`copy_item`], but without formatting.
pub fn copy_item_plain(hash: &str) -> Result<EntryMetadata> {
    let metadata = load_metadata(hash)?;
    let contents = plugins::rebuild_clipboard_contents(&metadata, &item_dir(hash)?)?;
    let plain = plain_text(&contents).map_or(contents, |text| vec![ClipboardContent::Text(text)]);
    mac::write(&plain, true)?;
    touch(metadata)
}

fn plain_text(contents: &[ClipboardContent]) -> Option<String> {
    let find = |extract: fn(&ClipboardContent) -> Option<String>| contents.iter().find_map(extract);
    find(|content| match content {
        ClipboardContent::Text(text) => Some(text.clone()),
        _ => None,
    })
    .or_else(|| {
        find(|content| match content {
            ClipboardContent::Html(html) => Some(strip_html(html)),
            _ => None,
        })
    })
    .or_else(|| {
        find(|content| match content {
            ClipboardContent::Rtf(rtf) => Some(strip_rtf(rtf)),
            _ => None,
        })
    })
    .or_else(|| {
        find(|content| match content {
            ClipboardContent::Files(paths) => Some(paths.join("\n")),
            _ => None,
        })
    })
}

/// Record that an item was used just now.
pub fn touch_item(hash: &str) -> Result<EntryMetadata> {
    touch(load_metadata(hash)?)
}

fn touch(mut metadata: EntryMetadata) -> Result<EntryMetadata> {
    metadata.copy_count = metadata.copy_count.saturating_add(1);
    metadata.last_seen = index::next_timestamp(time::now())?;
    write_metadata(&item_dir(&metadata.hash)?, &metadata)?;
    let index = index::load_index()?;
    let record = match index.get(&metadata.hash) {
        Some(record) => SearchIndexRecord {
            copy_count: metadata.copy_count,
            last_seen: metadata.last_seen,
            ..SearchIndexRecord::clone(record)
        },
        None => {
            let dir = item_dir(&metadata.hash)?;
            record_from(&metadata, |name| fs::read(dir.join(name)).ok())
        }
    };
    index::insert(record)?;
    Ok(metadata)
}

pub fn delete_entry(hash: &str) -> Result<()> {
    let data_dir = data_dir()?;
    let item_dir = layout::item_dir(&data_dir, hash)?;
    if item_dir.exists() {
        fs::remove_dir_all(&item_dir)
            .with_context(|| format!("Failed to delete {}", item_dir.display()))?;
    }
    let _ = fs::remove_file(layout::thumbnail_path(&data_dir, hash));
    index::remove(hash)
}

pub fn delete_all() -> Result<usize> {
    let records = ordered_records()?;
    for record in records.iter() {
        delete_entry(&record.hash)?;
    }
    Ok(records.len())
}

/// A small PNG version of an image item, generated once and then cached.
pub fn thumbnail(metadata: &EntryMetadata) -> Result<Vec<u8>> {
    const MAX_EDGE: u32 = 256;
    let data_dir = data_dir()?;
    let cached = layout::thumbnail_path(&data_dir, &metadata.hash);
    if let Ok(bytes) = fs::read(&cached) {
        return Ok(bytes);
    }
    let source = layout::item_dir(&data_dir, &metadata.hash)?.join("image__full.png");
    let image = ImageReader::open(&source)
        .and_then(ImageReader::with_guessed_format)
        .with_context(|| format!("Failed to open {}", source.display()))?
        .decode()
        .context("Failed to decode the image")?;
    let mut bytes = Cursor::new(Vec::new());
    image
        .thumbnail(MAX_EDGE, MAX_EDGE)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .context("Failed to encode the thumbnail")?;
    if let Some(parent) = cached.parent() {
        layout::ensure_dir(parent)?;
    }
    layout::write_atomic(&cached, bytes.get_ref())?;
    Ok(bytes.into_inner())
}

/// Merge the items of another data directory into this one, leaving the
/// source as it is.
pub fn import_dir(source: &Path) -> Result<MergeReport> {
    let data_dir = data_dir()?;
    ensure!(
        source.canonicalize()? != data_dir.canonicalize()?,
        "This is already the data directory"
    );
    let mut report = import_roots(source, &data_dir, Transfer::Copy)?;
    if report.added + report.combined + report.failed == 0 {
        // Not a data directory; it may still contain item folders.
        report = import::merge_items(source, &data_dir, Transfer::Copy)?;
    }
    index::rebuild()?;
    Ok(report)
}

/// Merge the places where a data directory keeps its items.
fn import_roots(source: &Path, data_dir: &Path, transfer: Transfer) -> Result<MergeReport> {
    let mut total = MergeReport::default();
    let mut roots = layout::legacy_year_dirs(source);
    roots.push(layout::objects_dir(source));
    for root in roots.iter().filter(|root| root.is_dir()) {
        let report = import::merge_items(root, data_dir, transfer)?;
        total.added += report.added;
        total.combined += report.combined;
        total.failed += report.failed;
        if transfer == Transfer::Move {
            import::remove_empty_dirs(root);
        }
    }
    Ok(total)
}

/// Move all items to `target`, merging them with any items already there.
pub fn move_data_dir(target: &Path) -> Result<PathBuf> {
    let current = data_dir()?;
    let target = std::path::absolute(target)?;
    ensure!(target != current, "Already stored in {}", current.display());
    layout::ensure_dir(&target)?;

    // Copy everything before switching over, and remove the originals only
    // once the new location is in use.
    let report = import_roots(&current, &target, Transfer::Copy)?;
    ensure!(
        report.failed == 0,
        "{} items could not be copied; nothing was changed",
        report.failed
    );
    set_data_dir(target.clone())?;
    // Picks up items copied in the meantime. Whatever cannot be confirmed in
    // the new location stays where it is.
    import_roots(&current, &target, Transfer::Move)?;
    index::rebuild()?;
    let _ = fs::remove_dir_all(current.join("cache"));
    let _ = fs::remove_file(layout::index_log_path(&current));
    Ok(target)
}

/// Use `target` for the history from now on, without moving any items.
pub fn use_data_dir(target: &Path) -> Result<PathBuf> {
    set_data_dir(target.to_path_buf())?;
    let data_dir = ensure_data_dir(&load_config()?)?;
    index::load_index()?;
    Ok(data_dir)
}

pub fn load_item_preview(metadata: &EntryMetadata) -> Result<ItemPreview> {
    let item_dir = item_dir(&metadata.hash)?;

    let mut files = Vec::new();
    if item_dir.exists() {
        for entry in fs::read_dir(&item_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                let filename = entry.file_name().to_string_lossy().to_string();
                if filename == "metadata.json" {
                    continue;
                }
                let size = entry.metadata()?.len();
                files.push(FileDescriptor {
                    filename,
                    path,
                    size,
                });
            }
        }
    }
    files.sort_by(|a, b| a.filename.cmp(&b.filename));

    let content_path = item_dir.join(&metadata.content_filename);
    let text = read_text_preview(&content_path);
    let dimensions = if metadata.kind == EntryKind::Image {
        image_dimensions(&content_path)
    } else {
        None
    };
    let content_path = if content_path.exists() {
        Some(content_path)
    } else {
        None
    };

    Ok(ItemPreview {
        content_path,
        text,
        files,
        dimensions,
    })
}

pub fn preview_snippet(preview: &ItemPreview, metadata: &EntryMetadata) -> String {
    const MAX_PREVIEW_CHARS: usize = 160;
    if let Some(text) = &preview.text {
        return truncate_for_preview(text, MAX_PREVIEW_CHARS);
    }

    if metadata.kind == EntryKind::File {
        let resolved_paths = resolved_file_paths(metadata);
        let count = if !resolved_paths.is_empty() {
            resolved_paths.len()
        } else {
            metadata.sources.len().max(preview.files.len())
        };
        let descriptor = if count == 1 { "file" } else { "files" };
        let location_hint = if !resolved_paths.is_empty() {
            narrowest_folder(resolved_paths.as_slice())
        } else if !metadata.sources.is_empty() {
            narrowest_folder(metadata.sources.as_slice())
        } else {
            None
        };
        let location = location_hint
            .or_else(|| Some(String::from("(multiple locations)")))
            .unwrap_or_else(|| String::from("(unknown location)"));
        return format!(
            "[{} {} in {} - total {}]",
            count,
            descriptor,
            location,
            human_size(metadata.byte_size)
        );
    }

    if metadata.kind == EntryKind::Image {
        let (width_text, height_text) = match preview.dimensions {
            Some((w, h)) if w > 0 && h > 0 => (w.to_string(), h.to_string()),
            _ => ("?".into(), "?".into()),
        };
        return format!(
            "(Image item [{} x {}] [{}])",
            width_text,
            height_text,
            human_size(metadata.byte_size)
        );
    }

    metadata
        .summary
        .clone()
        .unwrap_or_else(|| format!("{:?}", metadata.kind))
}

pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let value = bytes as f64;
    if value >= GB {
        format!("{:.2} GB", value / GB)
    } else if value >= MB {
        format!("{:.2} MB", value / MB)
    } else if value >= KB {
        format!("{:.2} KB", value / KB)
    } else {
        format!("{} B", bytes)
    }
}

fn truncate_for_preview(text: &str, max_len: usize) -> String {
    let clean = collapse_whitespace(text);
    let char_count = clean.chars().count();
    if char_count > max_len {
        let truncated: String = clean.chars().take(max_len.saturating_sub(3)).collect();
        format!("{}...", truncated)
    } else {
        clean
    }
}

fn read_text_preview(path: &Path) -> Option<String> {
    if !path.exists() {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    let mut buffer = Vec::new();
    Read::by_ref(&mut file)
        .take(64 * 1024)
        .read_to_end(&mut buffer)
        .ok()?;
    if buffer.is_empty() {
        return None;
    }
    // Reading a fixed amount can split the last character.
    match std::str::from_utf8(&buffer) {
        Ok(text) => Some(text.to_string()),
        Err(error) if error.error_len().is_none() => {
            buffer.truncate(error.valid_up_to());
            String::from_utf8(buffer).ok()
        }
        Err(_) => None,
    }
}

pub fn narrowest_folder(paths: &[String]) -> Option<String> {
    let mut iter = paths.iter().filter_map(|raw| {
        let path = Path::new(raw);
        path.parent().map(|parent| parent.to_path_buf())
    });
    let mut common = iter.next()?;
    for path in iter {
        while !path.starts_with(&common) {
            if !common.pop() {
                return Some(String::from("/"));
            }
        }
    }
    Some(common.to_string_lossy().to_string())
}

fn image_dimensions(path: &Path) -> Option<(u32, u32)> {
    if !path.exists() {
        return None;
    }
    let reader = ImageReader::open(path).ok()?;
    let reader = reader.with_guessed_format().ok()?;
    reader.into_dimensions().ok()
}

pub fn resolved_file_paths(metadata: &EntryMetadata) -> Vec<String> {
    let plugin_paths = file_plugin_paths(metadata);
    if !plugin_paths.is_empty() {
        return dedupe_preserve_order(plugin_paths);
    }
    if !metadata.files.is_empty() {
        return dedupe_preserve_order(metadata.files.clone());
    }
    if !metadata.sources.is_empty() {
        return dedupe_preserve_order(metadata.sources.clone());
    }
    Vec::new()
}

pub fn saved_format_labels(metadata: &EntryMetadata) -> Vec<String> {
    let mut labels = Vec::new();
    if let Some(root) = metadata.extra.as_object() {
        if let Some(plugins) = root.get("plugins").and_then(Value::as_object) {
            let mut ordered_ids: Vec<String> = root
                .get("pluginOrder")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect::<Vec<String>>()
                })
                .unwrap_or_else(|| plugins.keys().cloned().collect());
            if ordered_ids.is_empty() {
                ordered_ids = plugins.keys().cloned().collect();
            }
            for plugin_id in ordered_ids {
                if let Some(plugin) = plugins.get(plugin_id.as_str()).and_then(Value::as_object) {
                    let plugin_type = plugin
                        .get("pluginType")
                        .and_then(Value::as_str)
                        .unwrap_or(plugin_id.as_str());
                    let label = normalize_plugin_label(plugin_type);
                    if !label.is_empty() && !labels.contains(&label) {
                        labels.push(label);
                    }
                }
            }
        }
    }
    if labels.is_empty() {
        fallback_format_labels(metadata)
    } else {
        labels
    }
}

fn file_plugin_paths(metadata: &EntryMetadata) -> Vec<String> {
    metadata
        .extra
        .as_object()
        .and_then(|root| root.get("plugins"))
        .and_then(Value::as_object)
        .and_then(|plugins| plugins.get("files"))
        .and_then(Value::as_object)
        .and_then(|file_plugin| file_plugin.get("entries"))
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| {
                    entry
                        .get("source_path")
                        .or_else(|| entry.get("path"))
                        .and_then(Value::as_str)
                        .map(String::from)
                })
                .collect::<Vec<String>>()
        })
        .unwrap_or_default()
}

fn dedupe_preserve_order(items: Vec<String>) -> Vec<String> {
    let mut seen = Vec::new();
    for item in items {
        if !seen.contains(&item) {
            seen.push(item);
        }
    }
    seen
}

fn normalize_plugin_label(plugin_type: &str) -> String {
    match plugin_type {
        "file" | "files" => String::from("Files"),
        "text" => String::from("Text"),
        "html" => String::from("HTML"),
        "rtf" => String::from("RTF"),
        "image" => String::from("Image"),
        other => capitalize_label(other),
    }
}

fn capitalize_label(value: &str) -> String {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut label = String::new();
    for upper in first.to_uppercase() {
        label.push(upper);
    }
    label.push_str(chars.as_str());
    label
}

fn fallback_format_labels(metadata: &EntryMetadata) -> Vec<String> {
    let mut labels = Vec::new();
    for format in &metadata.detected_formats {
        let lower = format.to_ascii_lowercase();
        let label = if lower.contains("html") {
            "HTML"
        } else if lower.contains("rtf") {
            "RTF"
        } else if lower.contains("text") || lower.contains("utf8") {
            "Text"
        } else if lower.contains("image") || lower.contains("png") || lower.contains("jpeg") {
            "Image"
        } else if lower.contains("file") {
            "Files"
        } else {
            continue;
        };
        let label_string = String::from(label);
        if !labels.contains(&label_string) {
            labels.push(label_string);
        }
    }
    labels
}
