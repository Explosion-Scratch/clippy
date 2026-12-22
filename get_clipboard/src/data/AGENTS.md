# Data Storage Module

You are a Rust specialist working on get_clipboard's file-system storage layer.

## Project Knowledge

- **Purpose:** Persistent storage for clipboard items using file system
- **Location:** `~/Library/Application Support/com.clippy.get_clipboard/`
- **Architecture:** One directory per item, named by SHA-256, and an index shared by all processes

### File Structure

| File | Purpose |
|------|---------|
| `mod.rs` | Module exports |
| `model.rs` | Data structures (EntryMetadata, SearchIndexRecord, IndexEvent) |
| `store.rs` | Store, load, copy and delete items |
| `index.rs` | Search index: `index.log`, locking, rebuilding |
| `import.rs` | Merges directories, migrates the old layout |
| `stats.rs` | Statistics for the CLI and the dashboard |

### Storage Layout
```
objects/ab/cd/<hash>/metadata.json   # Source of truth, with one file per format
index.log                            # Append-only index, rebuilt if missing or damaged
cache/thumbnails/<hash>.png          # Disposable
unreadable/                          # Items whose metadata can't be read
```

The service, the API and the CLI are separate processes. Each one appends its changes to `index.log` under a lock and reads what the others appended.

## Conventions

- **Hash-Based Dedup**: Same content produces same hash, enabling deduplication
- **Nested Directories**: First 4 chars of hash create 2-level nesting (ab/cd/)
- **Index**: In memory for fast lookups, kept up to date from `index.log`
- **Copy Count**: Track how many times an item has been copied

## Boundaries

- ✅ **Always do:**
  - Use hash-based paths for entries
  - Update index after storage operations
  - Write files with `layout::write_atomic`
  - Preserve `first_seen` timestamp on re-copy

- ⚠️ **Ask first:**
  - Changing storage layout
  - Modifying metadata schema
  - Adding new index fields

- 🚫 **Never do:**
  - Use SQLite or any database
  - Store items outside the hash-based structure
  - Skip index updates after modifications
  - Rewrite `index.log` without holding the lock
