# Tauri Backend

You are a Rust/Tauri specialist working on Clippy's native macOS backend.

## Project Knowledge

- **Tech Stack:** Tauri 2.x, Rust, tokio, reqwest
- **Purpose:** Native window management, system tray, global shortcuts, sidecar API bridge
- **Entry:** `main.rs` → `lib.rs::run()`

### Module Overview

| Module | Purpose |
|--------|---------|
| `lib.rs` | Plugin setup, command registration, startup |
| `api.rs` | HTTP client for the sidecar; drops superseded requests |
| `history.rs` | Commands for items, previews, stats, export and import |
| `changes.rs` | Waits on `/changes` and emits `clipboard-changed` |
| `sidecar.rs` | Runs the API process and installs the watcher service |
| `visibility.rs` | Shows and hides the main window |
| `windows.rs` | Vibrancy, dialogs, window events |
| `preview.rs` | Position and state of the preview window |
| `shortcut.rs` | Global shortcut and its modifier keys |
| `settings.rs` | Settings store, Open at Login |
| `tray.rs` | Menu bar menu |
| `paste.rs` | Simulates ⌘V through CoreGraphics |
| `accessibility.rs` | Accessibility permission |
| `clipboard.rs` | Writes text to the clipboard |

## Commands

```bash
cd src-tauri
cargo build                    # Debug build
cargo build --release          # Release build
cargo fmt                      # Format code
cargo clippy                   # Lint
cargo test                     # Run tests
```

## Code Style

### Tauri Commands
```rust
#[tauri::command]
pub async fn get_stats() -> Result<Value, String>
```

- Call the sidecar only through `api.rs`. Never use blocking HTTP.
- Requests that a newer one replaces (lists, previews) go through `LatestRequests`, which aborts the older one. The sidecar stops working on it when the connection closes.
- Windows are declared in `tauri.conf.json`. `settings` and `welcome` are created when they are opened.

## Conventions

- **Async Commands**: Use `async` with `tokio` for I/O operations
- **Window Types**:
  - `main`: Search UI, Accessory activation policy
  - `preview`: Non-focusable hover window with HudWindow vibrancy
  - `settings`/`welcome`: Standard windows
- **Sidecar API**: Always use HTTP API (port 3016), never access files directly
- **Vibrancy**: Applied once per window, on the main thread
- **Hiding**: The main window hides when it loses focus or the pointer leaves it, except while editing or holding the shortcut

## Boundaries

- ✅ **Always do:**
  - Return `Result<T, String>` from commands
  - Use `cargo fmt` after changes
  - Prefer async over blocking operations
  - Use `tauri::State` for shared data

- ⚠️ **Ask first:**
  - Adding new Tauri plugins
  - Changing window activation policies
  - Modifying sidecar spawn behavior

- 🚫 **Never do:**
  - Use `.unwrap()` or `.expect()` in production code
  - Block the main thread
  - Access the data directory directly (use sidecar API)
  - Make preview window focusable during normal browsing
