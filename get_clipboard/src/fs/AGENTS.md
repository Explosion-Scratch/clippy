# File System Utilities

You are a Rust specialist working on get_clipboard's file system helpers.

## Project Knowledge

- **Purpose:** File system utilities and path helpers
- **Consumers:** Data storage, configuration, templates

### File Structure

| File | Purpose |
|------|---------|
| `mod.rs` | Module exports |
| `layout.rs` | Directory layout and path helpers |

## Conventions

- **Paths**: All paths below the data directory come from `layout.rs`
- **Hashes**: `validate_hash` runs before a hash becomes part of a path
- **Writes**: `write_atomic` keeps readers and crashes from seeing partial files
- **Error Context**: Include the path, with `.display()`

## Boundaries

- ✅ **Always do:**
  - Add context to errors with path info

- ⚠️ **Ask first:**
  - Changing base directory locations
  - Adding new path helpers

- 🚫 **Never do:**
  - Hardcode absolute paths
  - Use `unwrap()` on path operations
  - Assume directories exist
