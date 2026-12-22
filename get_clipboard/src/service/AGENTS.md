# Service Module

You are a Rust specialist working on get_clipboard's background monitoring service.

## Project Knowledge

- **Purpose:** Background clipboard monitoring on macOS
- **Architecture:** LaunchAgent that runs `get_clipboard watch`

### File Structure

| File | Purpose |
|------|---------|
| `mod.rs` | Public interface |
| `macos.rs` | Installs, starts and stops the LaunchAgent |
| `watch.rs` | Clipboard change detection |
| `permissions.rs` | Permission checks |

## Conventions

- **Polling**: The pasteboard has no change event, so its change count is read every 100 ms
- **LaunchAgent**: macOS runs as LaunchAgent for persistence
- **Single Watcher**: A lock keeps two watchers from recording the same copy
- **Change Detection**: Compare change count, not content

## Boundaries

- ✅ **Always do:**
  - Handle platform-specific errors gracefully
  - Check permissions before starting service

- ⚠️ **Ask first:**
  - Changing polling interval
  - Adding platform support
  - Modifying LaunchAgent behavior

- 🚫 **Never do:**
  - Compare full content for change detection
  - Skip permission checks on macOS
