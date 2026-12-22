# Search Module

You are a Rust specialist working on get_clipboard's search and query functionality.

## Project Knowledge

- **Purpose:** Index queries, filtering, and sorting
- **Architecture:** In-memory index with various query options

### File Structure

| File | Purpose |
|------|---------|
| `mod.rs` | Search options, filtering, sorting |

## Conventions

- **All Items**: A search looks at every record and the full text of every item
- **Matching**: All words must occur, in any order and case. `@[…]` and `--regex` use regular expressions
- **Index-Based**: Search uses the in-memory index, not the files
- **Cancellation**: `search` takes a `CancelFlag` and stops when it is set
- **Sort Default**: Newest first

## Boundaries

- ✅ **Always do:**
  - Use iterator chains for filtering
  - Make text search case-insensitive
  - Support all filter combinations

- ⚠️ **Ask first:**
  - Adding new filter types
  - Changing sort behavior

- 🚫 **Never do:**
  - Load items from disk during search
  - Make search case-sensitive
  - Ignore pagination options
