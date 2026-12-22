# Clipboard Plugins

You are a Rust plugin specialist working on get_clipboard's format handlers.

## Project Knowledge

- **Tech Stack:** Handlebars (templates), serde_json
- **Purpose:** Format-specific capture, storage, preview, and editing
- **Architecture:** Trait-based plugin system

### File Structure

| File | Purpose |
|------|---------|
| `mod.rs` | Plugin trait, registry, shared types |
| `text.rs` | Plain text handling |
| `html.rs` | HTML content |
| `image.rs` | Images (PNG, JPEG, etc.) |
| `files.rs` | File references |
| `rtf.rs` | Rich Text Format |
| `README.md` | Plugin development guide |

### Plugin Registry
```rust
static REGISTRY: Lazy<Vec<&'static dyn ClipboardPlugin>> = Lazy::new(|| {
    vec![
        FILES_PLUGIN,
        IMAGE_PLUGIN,
        TEXT_PLUGIN,
        HTML_PLUGIN,
        RTF_PLUGIN,
    ]
});
```

## Code Style

See [README.md](README.md) for the trait and an example. `text.rs` is a complete plugin.

## Conventions

- **Plugin Priority**: Order in registry determines which plugin wins when multiple match
- **Files Over Memory**: Store content in files, not plugin metadata
- **Idempotent Capture**: Same clipboard content should produce same capture
- **Template Naming**: Use `{plugin_name}.hbs` in `templates/`
- **Regex Optimization**: Use `std::sync::OnceLock` for regex compilation to avoid overhead.

## Adding a New Plugin

1. Create `new_format.rs` in this directory
2. Implement `ClipboardPlugin` trait
3. Create `pub static NEW_FORMAT_PLUGIN: &NewFormatPlugin = &NewFormatPlugin;`
4. Add to registry in `mod.rs`
5. Create preview template in `templates/new_format.hbs`

## Boundaries

- ✅ **Always do:**
  - Implement all required trait methods
  - Store content as files, not in metadata
  - Create preview template

- ⚠️ **Ask first:**
  - Changing plugin priority/order
  - Modifying the trait interface
  - Adding dependencies for new formats

- 🚫 **Never do:**
  - Store large content in metadata JSON
  - Skip `is_editable()` for editable formats
  - Forget to register in REGISTRY
