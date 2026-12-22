# Configuration Module

You are a Rust specialist working on get_clipboard's configuration management.

## Project Knowledge

- **Purpose:** Load, save, and manage user configuration
- **Location:** `~/Library/Application Support/com.clippy.get_clipboard/config.json`

### File Structure

| File | Purpose |
|------|---------|
| `mod.rs` | Module exports |
| `io.rs` | File reading/writing |
| `model.rs` | Config struct definitions |

## Conventions

- **Default Values**: Use `#[serde(default)]` and `Default` impl
- **Field Names**: `snake_case`, as in existing files
- **Unknown Fields**: Kept when the file is saved
- **Optional Overrides**: Allow users to override defaults
- **Create on Access**: Create directories when first accessed

## Boundaries

- ✅ **Always do:**
  - Provide sensible defaults
  - Handle missing config gracefully

- ⚠️ **Ask first:**
  - Adding new config fields
  - Changing default values
  - Changing config file location

- 🚫 **Never do:**
  - Require config file to exist
  - Store sensitive data without encryption
