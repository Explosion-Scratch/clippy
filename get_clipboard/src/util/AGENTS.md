# Utility Modules

You are a Rust specialist working on get_clipboard's shared utilities.

## Project Knowledge

- **Purpose:** Common utilities used across the codebase
- **Pattern:** Pure functions with no external dependencies

### File Structure

| File | Purpose |
|------|---------|
| `mod.rs` | Module exports |
| `hash.rs` | SHA-256 hashing utilities |
| `time.rs` | Parsing and formatting of dates |
| `text.rs` | Plain text from HTML and RTF, cutting to a width |
| `cancel.rs` | `CancelFlag` for work nobody waits for anymore |
| `paste.rs` | Clipboard paste simulation |

## Conventions

- **Pure Functions**: No side effects except `paste.rs`
- **No Dependencies**: Utilities should be self-contained
- **Platform Guards**: Use `#[cfg]` for platform-specific code
- **String Returns**: Hash functions return hex strings

## Boundaries

- ✅ **Always do:**
  - Keep functions pure when possible
  - Use `#[cfg]` for platform code
  - Document function behavior

- ⚠️ **Ask first:**
  - Adding new utility modules
  - Adding external dependencies

- 🚫 **Never do:**
  - Add business logic to utilities
  - Skip cfg guards for platform code
