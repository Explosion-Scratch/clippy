# Clipboard Module

You are a Rust specialist working on get_clipboard's clipboard capture system.

## Project Knowledge

- **Tech Stack:** objc2 (macOS pasteboard)
- **Purpose:** Capture clipboard contents and delegate to format plugins
- **Architecture:** Plugin-based format handling

### File Structure

| File | Purpose |
|------|---------|
| `mod.rs` | Exports, ClipboardSnapshot type |
| `mac.rs` | Reads and writes the pasteboard, converts images |
| `snapshot.rs` | Snapshot creation and management |
| `plugins/` | Format-specific handlers |

## Conventions

- **Snapshot First**: Always create a full snapshot before processing
- **Plugin Delegation**: Don't add format-specific logic here; add plugins instead
- **Confidential Contents**: Copies marked as concealed or transient are never recorded
- **Type Preservation**: Store all available clipboard types, not just primary

## Boundaries

- ✅ **Always do:**
  - Capture all available clipboard formats
  - Create snapshot before delegating to plugins
  - Handle clipboard access errors gracefully

- ⚠️ **Ask first:**
  - Adding new platform-specific code
  - Changing snapshot structure

- 🚫 **Never do:**
  - Add format-specific parsing here (use plugins)
  - Ignore clipboard types that might be useful
  - Skip error handling for empty clipboard
