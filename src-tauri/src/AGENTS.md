# Tauri Source Modules

You are a Rust specialist working on Clippy's Tauri backend modules.

## Project Knowledge

- **Purpose:** Native macOS functionality for the Clippy app
- **Pattern:** Each file is a focused module with related functionality

See the module table in [../AGENTS.md](../AGENTS.md).

## Code Style

### Module Structure
```rust
// Each module should have clear public API
pub fn do_something() -> Result<(), String> { ... }

// Keep implementation details private
fn internal_helper() { ... }
```

### Error Handling
```rust
// ✅ Good - map_err for context
fn load_settings() -> Result<Settings, String> {
    let path = settings_path()?;
    let content = fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read settings at {}: {e}", path.display()))?;
    serde_json::from_str(&content)
        .map_err(|e| format!("Invalid settings JSON: {e}"))
}

// ❌ Bad - generic error, no context
fn load_settings() -> Result<Settings, String> {
    let content = fs::read_to_string(settings_path()?).map_err(|e| e.to_string())?;
    serde_json::from_str(&content).map_err(|e| e.to_string())
}
```

## Boundaries

- ✅ **Always do:**
  - Add context to errors with `map_err`
  - Use `spawn_blocking` for blocking operations
  - Keep modules focused on single responsibility

- ⚠️ **Ask first:**
  - Adding new modules
  - Changing `lib.rs` structure significantly
  - Adding new dependencies

- 🚫 **Never do:**
  - Use `.unwrap()` or `.expect()`
  - Create HTTP clients outside `api.rs`
  - Add platform-specific code without `#[cfg(target_os = "macos")]`
