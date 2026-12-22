//! The search index: an in-memory map backed by an append-only log.
//!
//! The watcher, the API and the CLI are separate processes that share one data
//! directory. Each keeps its own copy of the index and catches up by reading
//! the part of the log it has not seen yet. Writers take a file lock, so
//! concurrent changes are never lost. The log can always be rebuilt from the
//! item directories, which remain the source of truth.

use crate::config::{ensure_data_dir, load_config};
use crate::data::import;
use crate::data::model::{EntryMetadata, IndexEvent, SearchIndex, SearchIndexRecord};
use crate::fs::layout;
use crate::util::text::{strip_html, strip_rtf};
use crate::util::time::{Duration, OffsetDateTime};
use anyhow::{Context, Result, bail};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const LOG_VERSION: u32 = 1;
/// Outdated lines tolerated in the log before it is rewritten.
const COMPACT_THRESHOLD: usize = 2_000;
/// Searchable characters kept per item. Only extremely large items exceed this.
const MAX_SEARCH_CHARS: usize = 512 * 1024;

pub type OrderedRecords = Arc<Vec<Arc<SearchIndexRecord>>>;

struct State {
    data_dir: PathBuf,
    /// Device and inode of the log that `offset` refers to.
    log_id: Option<(u64, u64)>,
    offset: u64,
    lines: usize,
    index: Arc<SearchIndex>,
    ordered: Option<OrderedRecords>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Exclusive, cross-process access to a data directory.
struct StoreLock {
    _file: File,
}

impl StoreLock {
    fn acquire(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join(".lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .with_context(|| format!("Failed to open {}", path.display()))?;
        file.lock()
            .context("Failed to lock the clipboard data directory")?;
        Ok(Self { _file: file })
    }
}

pub fn data_dir() -> Result<PathBuf> {
    ensure_data_dir(&load_config()?)
}

/// The index, including everything other processes have written so far.
pub fn load_index() -> Result<Arc<SearchIndex>> {
    with_state(|state| Ok(Arc::clone(&state.index)))
}

/// All records, most recently used first.
pub fn ordered_records() -> Result<OrderedRecords> {
    with_state(|state| {
        if let Some(ordered) = &state.ordered {
            return Ok(Arc::clone(ordered));
        }
        let mut records: Vec<_> = state.index.values().cloned().collect();
        records.sort_unstable_by(|a, b| {
            b.last_seen
                .cmp(&a.last_seen)
                .then_with(|| a.hash.cmp(&b.hash))
        });
        let ordered = Arc::new(records);
        state.ordered = Some(Arc::clone(&ordered));
        Ok(ordered)
    })
}

/// Timestamp for an item used right now.
///
/// Timestamps have a resolution of one second. Items used within the same
/// second would have an arbitrary order, so the newest one is always moved
/// ahead of the previous newest.
pub fn next_timestamp(now: OffsetDateTime) -> Result<OffsetDateTime> {
    let newest = ordered_records()?.first().map(|record| record.last_seen);
    Ok(match newest {
        // An import may carry dates from the future; do not chase those.
        Some(newest) if newest >= now.replace_nanosecond(0)? && newest - now < Duration::MINUTE => {
            newest + Duration::SECOND
        }
        _ => now,
    })
}

pub fn insert(record: SearchIndexRecord) -> Result<()> {
    commit(vec![IndexEvent::Add(Arc::new(record))])
}

pub fn remove(hash: &str) -> Result<()> {
    commit(vec![IndexEvent::Delete {
        hash: hash.to_string(),
    }])
}

fn commit(events: Vec<IndexEvent>) -> Result<()> {
    if events.is_empty() {
        return Ok(());
    }
    with_state(|state| {
        let _lock = StoreLock::acquire(&state.data_dir)?;
        state.catch_up()?;
        state.append(events)
    })
}

/// Bring the index in line with item directories that were added or removed by
/// hand, for example by copying them from a backup.
pub fn reconcile() -> Result<()> {
    let index = load_index()?;
    let data_dir = data_dir()?;
    let on_disk: HashMap<String, PathBuf> = item_dirs(&data_dir)
        .into_iter()
        .filter_map(|dir| Some((dir.file_name()?.to_str()?.to_string(), dir)))
        .collect();

    let mut events: Vec<IndexEvent> = on_disk
        .iter()
        .filter(|(hash, _)| !index.contains_key(*hash))
        .filter_map(|(_, dir)| read_record(dir))
        .map(|record| IndexEvent::Add(Arc::new(record)))
        .collect();
    events.extend(
        index
            .keys()
            .filter(|hash| !on_disk.contains_key(*hash))
            // Items stored since the listing was taken are not missing.
            .filter(|hash| !data_dir.join(layout::relative_path_for_hash(hash)).exists())
            .map(|hash| IndexEvent::Delete { hash: hash.clone() }),
    );
    if !events.is_empty() {
        eprintln!("Updating the index: {} items changed on disk", events.len());
    }
    commit(events)
}

/// Rebuild the index from the item directories.
pub fn rebuild() -> Result<()> {
    with_state(|state| {
        let _lock = StoreLock::acquire(&state.data_dir)?;
        state.rebuild()
    })
}

fn with_state<R>(action: impl FnOnce(&mut State) -> Result<R>) -> Result<R> {
    let data_dir = data_dir()?;
    let mut guard = STATE.lock();
    let state = match guard.take() {
        Some(state) if state.data_dir == data_dir => guard.insert(state),
        _ => guard.insert(State::new(data_dir)),
    };
    state.sync()?;
    action(state)
}

impl State {
    fn new(data_dir: PathBuf) -> Self {
        State {
            data_dir,
            log_id: None,
            offset: 0,
            lines: 0,
            index: Arc::default(),
            ordered: None,
        }
    }

    fn log_path(&self) -> PathBuf {
        layout::index_log_path(&self.data_dir)
    }

    fn sync(&mut self) -> Result<()> {
        if let Some((id, len)) = log_state(&self.log_path())
            && self.log_id == Some(id)
            && self.offset == len
        {
            return Ok(());
        }
        let _lock = StoreLock::acquire(&self.data_dir)?;
        self.catch_up()
    }

    /// Requires the store lock.
    fn catch_up(&mut self) -> Result<()> {
        if self.log_id.is_none() && import::migrate_year_layout(&self.data_dir)? {
            return self.rebuild();
        }
        match log_state(&self.log_path()) {
            None => self.rebuild(),
            Some((id, len)) if self.log_id == Some(id) && len >= self.offset => {
                if len > self.offset {
                    self.read_log()?;
                }
                Ok(())
            }
            Some((id, _)) => {
                self.reset();
                self.log_id = Some(id);
                if self.read_log()? {
                    Ok(())
                } else {
                    self.rebuild()
                }
            }
        }
    }

    fn reset(&mut self) {
        self.log_id = None;
        self.offset = 0;
        self.lines = 0;
        self.index = Arc::default();
        self.ordered = None;
    }

    /// Apply the unread part of the log. Returns false when the log is not
    /// usable. Requires the store lock.
    fn read_log(&mut self) -> Result<bool> {
        let path = self.log_path();
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .with_context(|| format!("Failed to open {}", path.display()))?;
        let starts_at_beginning = self.offset == 0;
        file.seek(SeekFrom::Start(self.offset))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .context("Failed to read the index")?;

        // A writer that crashed can leave half a line. Nobody else is writing
        // while the lock is held, so it is safe to drop it.
        let complete = bytes
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |position| position + 1);
        if complete < bytes.len() {
            file.set_len(self.offset + complete as u64)?;
        }

        let mut lines = bytes[..complete]
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty());
        if starts_at_beginning {
            let header = lines
                .next()
                .and_then(|line| serde_json::from_slice(line).ok());
            if !matches!(header, Some(IndexEvent::Header { version }) if version == LOG_VERSION) {
                return Ok(false);
            }
        }
        for line in lines {
            match serde_json::from_slice(line) {
                Ok(event) => self.apply(event),
                Err(_) => return Ok(false),
            }
            self.lines += 1;
        }
        self.offset += complete as u64;
        Ok(true)
    }

    fn apply(&mut self, event: IndexEvent) {
        self.ordered = None;
        let index = Arc::make_mut(&mut self.index);
        match event {
            IndexEvent::Header { .. } => {}
            IndexEvent::Add(record) => {
                index.insert(record.hash.clone(), record);
            }
            IndexEvent::Delete { hash } => {
                index.remove(&hash);
            }
        }
    }

    /// Requires the store lock.
    fn append(&mut self, events: Vec<IndexEvent>) -> Result<()> {
        let mut bytes = Vec::new();
        for event in &events {
            serde_json::to_writer(&mut bytes, event)?;
            bytes.push(b'\n');
        }
        let mut file = OpenOptions::new()
            .append(true)
            .open(self.log_path())
            .context("Failed to open the index")?;
        file.write_all(&bytes)
            .context("Failed to update the index")?;
        self.offset += bytes.len() as u64;
        self.lines += events.len();
        for event in events {
            self.apply(event);
        }
        if self.lines > self.index.len() + COMPACT_THRESHOLD {
            self.write_log()?;
        }
        Ok(())
    }

    /// Replace the log with one line per item. Requires the store lock.
    fn write_log(&mut self) -> Result<()> {
        let mut bytes = serde_json::to_vec(&IndexEvent::Header {
            version: LOG_VERSION,
        })?;
        bytes.push(b'\n');
        for record in self.index.values() {
            serde_json::to_writer(&mut bytes, &IndexEvent::Add(Arc::clone(record)))?;
            bytes.push(b'\n');
        }
        let path = self.log_path();
        layout::write_atomic(&path, &bytes)?;
        let Some((id, len)) = log_state(&path) else {
            bail!("The index disappeared while it was being written");
        };
        self.log_id = Some(id);
        self.offset = len;
        self.lines = self.index.len();
        Ok(())
    }

    /// Requires the store lock.
    fn rebuild(&mut self) -> Result<()> {
        let dirs = item_dirs(&self.data_dir);
        if !dirs.is_empty() {
            eprintln!("Building the search index for {} items…", dirs.len());
        }
        let records = parallel_map(&dirs, |dir| read_record(dir));
        self.reset();
        self.index = Arc::new(
            records
                .into_iter()
                .flatten()
                .map(|record| (record.hash.clone(), Arc::new(record)))
                .collect(),
        );
        self.write_log()?;
        for name in layout::LEGACY_INDEX_FILES {
            let _ = fs::remove_file(self.data_dir.join(name));
        }
        Ok(())
    }
}

fn log_state(path: &Path) -> Option<((u64, u64), u64)> {
    let metadata = fs::metadata(path).ok()?;
    Some(((metadata.dev(), metadata.ino()), metadata.len()))
}

fn child_dirs(path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

fn item_dirs(data_dir: &Path) -> Vec<PathBuf> {
    let shards = child_dirs(&layout::objects_dir(data_dir));
    parallel_map(&shards, |shard| {
        child_dirs(shard)
            .iter()
            .flat_map(|inner| child_dirs(inner))
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect()
}

/// Reading thousands of small files is dominated by waiting for the disk.
pub(super) fn parallel_map<T: Sync, R: Send>(items: &[T], map: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism().map_or(4, |count| count.get().min(8));
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers.min(items.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut results = Vec::new();
                    while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                        results.push(map(item));
                    }
                    results
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    })
}

fn read_record(item_dir: &Path) -> Option<SearchIndexRecord> {
    let metadata = import::read_metadata(item_dir).ok()?;
    // The directory name is the id everything else refers to.
    if item_dir.file_name()?.to_str()? != metadata.hash {
        return None;
    }
    let content = |name: &str| fs::read(item_dir.join(name)).ok();
    Some(record_from(&metadata, content))
}

/// Build the index record of an item. `content` returns a stored file by name.
pub fn record_from(
    metadata: &EntryMetadata,
    content: impl Fn(&str) -> Option<Vec<u8>>,
) -> SearchIndexRecord {
    SearchIndexRecord {
        hash: metadata.hash.clone(),
        first_seen: metadata.first_seen,
        last_seen: metadata.last_seen,
        kind: metadata.kind.clone(),
        copy_count: metadata.copy_count,
        summary: metadata.summary.clone(),
        search_text: search_text(metadata, content),
        detected_formats: metadata.detected_formats.clone(),
        byte_size: metadata.byte_size,
    }
}

/// What a person would call the text of an item, without any markup.
fn search_text(
    metadata: &EntryMetadata,
    content: impl Fn(&str) -> Option<Vec<u8>>,
) -> Option<String> {
    let read = |name: &str| {
        content(name)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .filter(|text| !text.trim().is_empty())
    };
    let text = read("text__content.txt")
        .or_else(|| read("html__content.html").map(|html| strip_html(&html)))
        .or_else(|| read("rtf__content.rtf").map(|rtf| strip_rtf(&rtf)));
    let mut seen = HashSet::new();
    let combined = [text, read("files__paths.txt")]
        .into_iter()
        .flatten()
        .filter(|text| seen.insert(text.clone()))
        .collect::<Vec<_>>()
        .join("\n");
    let combined = if combined.trim().is_empty() {
        metadata.search_text.clone().unwrap_or_default()
    } else {
        combined
    };
    let combined = combined.trim();
    if combined.is_empty() {
        return None;
    }
    Some(match combined.char_indices().nth(MAX_SEARCH_CHARS) {
        Some((end, _)) => combined[..end].to_string(),
        None => combined.to_string(),
    })
}
