# API Module

You are a Rust web API specialist working on get_clipboard's HTTP API.

## Project Knowledge

- **Tech Stack:** Axum, tokio, serde_json
- **Purpose:** REST API for clipboard operations (port 3016)
- **Consumers:** Tauri app, Dashboard UI, external tools

### File Structure

| File | Purpose |
|------|---------|
| `mod.rs` | Router, handlers, types |
| `guard.rs` | Rejects requests from websites |
| `changes.rs` | `/changes` long poll, watches `index.log` |

## Commands

```bash
cargo run -p get_clipboard -- api         # Start API on port 3016
curl http://localhost:3016/items          # List items
curl http://localhost:3016/               # API documentation
```

## Code Style

Handlers run blocking work through `run`, which passes a `CancelFlag`. It is set when the client disconnects. Check it in every loop over items.

```rust
async fn get_stats() -> Result<Json<Stats>, ApiError> {
    run(|_| Ok(Json(stats::compute(&*index::ordered_records()?, now())))).await
}
```

## API Endpoints

[API.md](../../API.md) documents every endpoint and is served at `/`. Update it with every change.

## Conventions

- **Port 3016**: The default, must match Tauri's expectations
- **JSON Responses**: All responses use `camelCase` keys
- **Error Format**: `{ "error": "message" }` for all errors
- **Dashboard**: Embedded static files via `include_dir!`

## Boundaries

- ✅ **Always do:**
  - Use `ApiError` for all error returns
  - Return proper HTTP status codes
  - Use `camelCase` in JSON responses

- ⚠️ **Ask first:**
  - Adding new endpoints
  - Changing response formats
  - Modifying error handling

- 🚫 **Never do:**
  - Change port without updating Tauri
  - Return HTML from API endpoints (except `/preview` and `/dashboard`)
  - Skip error handling (always use `?` with `ApiError`)
